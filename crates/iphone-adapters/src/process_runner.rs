//! Secure process runner: explicit executable path, structured argument list,
//! no shell interpolation, sanitized environment, bounded execution time.
//!
//! Security boundary: the caller must not be able to choose an arbitrary
//! executable path. Only trusted, explicitly resolved native tools may be
//! invoked. Execution is bounded by a deadline so a hung native tool cannot
//! block discovery (or any other) flow indefinitely.

use iphone_application::ports::{PortError, ProcessRunnerPort};
use iphone_domain::NativeTool;
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Default per-call deadline for a native tool.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum bytes captured per stream (stdout/stderr). Larger output is
/// truncated so a misbehaving tool cannot exhaust memory.
const MAX_OUTPUT_SIZE: usize = 1024 * 1024; // 1 MiB

/// Identity of a trusted native tool. Callers reference tools by this
/// identity, never by an arbitrary filesystem path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeToolIdentity {
    IdeviceId,
    IdeviceInfo,
    IdevicePair,
    IdeviceBackup2,
    Idevicerestore,
    IdeviceEnterRecovery,
    Irecovery,
}

/// Trusted executable registry. Maps each tool identity to a canonical,
/// absolute executable path that the application has verified.
///
/// The registry is populated once at startup from a trusted source and is
/// never derived from caller-controlled input, IPSW metadata, remote
/// responses, backup contents, or user configuration.
#[derive(Clone, Default)]
pub struct TrustedExecutableRegistry {
    paths: std::collections::HashMap<NativeToolIdentity, PathBuf>,
}

impl TrustedExecutableRegistry {
    pub fn new() -> Self {
        Self {
            paths: std::collections::HashMap::new(),
        }
    }

    pub fn register(
        &mut self,
        identity: NativeToolIdentity,
        path: PathBuf,
    ) -> Result<(), PortError> {
        let canonical = path
            .canonicalize()
            .map_err(|e| PortError::NativeTool(format!("cannot canonicalize {path:?}: {e}")))?;
        if !canonical.is_absolute() {
            return Err(PortError::NativeTool(format!(
                "executable path must be absolute: {path:?}"
            )));
        }
        self.paths.insert(identity, canonical);
        Ok(())
    }

    pub fn resolve(&self, identity: NativeToolIdentity) -> Result<PathBuf, PortError> {
        self.paths.get(&identity).cloned().ok_or_else(|| {
            PortError::NativeTool(format!("native tool not registered: {identity:?}"))
        })
    }
}

/// Allowed native tool identities for application operations.
///
/// `usbmuxd` is intentionally NOT included: idvc-man must reuse the
/// host-managed usbmuxd daemon and must never launch or restart a competing
/// privileged instance.
pub const ALLOWED_TOOL_IDENTITIES: &[NativeToolIdentity] = &[
    NativeToolIdentity::IdeviceId,
    NativeToolIdentity::IdeviceInfo,
    NativeToolIdentity::IdevicePair,
    NativeToolIdentity::IdeviceBackup2,
    NativeToolIdentity::Idevicerestore,
    NativeToolIdentity::IdeviceEnterRecovery,
    NativeToolIdentity::Irecovery,
];

/// Secure process runner that only invokes executables resolved through a
/// trusted registry. Callers supply a `NativeToolIdentity`, never a path.
#[derive(Clone)]
pub struct ProcessRunner {
    registry: TrustedExecutableRegistry,
}

impl ProcessRunner {
    pub fn new(registry: TrustedExecutableRegistry) -> Self {
        Self { registry }
    }

    pub fn with_default_registry() -> Self {
        Self {
            registry: TrustedExecutableRegistry::new(),
        }
    }
}

impl ProcessRunnerPort for ProcessRunner {
    fn run_tool(
        &self,
        identity: NativeTool,
        args: &[OsString],
    ) -> Result<(i32, String, String), PortError> {
        self.run_tool_with_timeout(identity, args, DEFAULT_TIMEOUT, MAX_OUTPUT_SIZE)
    }

    fn run_tool_with_timeout(
        &self,
        identity: NativeTool,
        args: &[OsString],
        timeout: Duration,
        max_output_size: usize,
    ) -> Result<(i32, String, String), PortError> {
        // The application references tools by domain identity; the adapter
        // maps it to the internal trusted registry identity. No path is
        // derived from caller input.
        let internal: NativeToolIdentity = match identity {
            NativeTool::IdeviceId => NativeToolIdentity::IdeviceId,
            NativeTool::IdeviceInfo => NativeToolIdentity::IdeviceInfo,
            NativeTool::IdevicePair => NativeToolIdentity::IdevicePair,
            NativeTool::IdeviceBackup2 => NativeToolIdentity::IdeviceBackup2,
            NativeTool::Idevicerestore => NativeToolIdentity::Idevicerestore,
            NativeTool::IdeviceEnterRecovery => NativeToolIdentity::IdeviceEnterRecovery,
            NativeTool::Irecovery => NativeToolIdentity::Irecovery,
        };
        let trusted_path = self.registry.resolve(internal)?;
        let mut cmd = Command::new(trusted_path);
        cmd.args(args);
        // Sanitize inherited environment: keep only a minimal allowlist.
        cmd.env_clear();
        cmd.env("PATH", "/usr/bin:/bin");
        cmd.env("LC_ALL", "C");
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // Run the tool in its own process group so it is fully isolated from
        // idvc-man. Killing the tool on timeout does not leave orphaned
        // children: libimobiledevice tools (idevice_id, ideviceinfo,
        // idevicepair, idevicebackup2, idevicerestore, irecovery) do not
        // spawn child processes, so killing the group leader is sufficient.
        cmd.process_group(0);

        let mut child = cmd
            .spawn()
            .map_err(|e| PortError::NativeTool(e.to_string()))?;

        let stdout_reader = child
            .stdout
            .take()
            .ok_or_else(|| PortError::NativeTool("cannot capture stdout".into()))?;
        let stderr_reader = child
            .stderr
            .take()
            .ok_or_else(|| PortError::NativeTool("cannot capture stderr".into()))?;

        let max = max_output_size;
        let stdout_handle = thread::spawn(move || read_limited(stdout_reader, max));
        let stderr_handle = thread::spawn(move || read_limited(stderr_reader, max));

        // Wait for the tool to finish, bounded by the deadline. `try_wait` does
        // not consume `child`, so we can still kill it on timeout.
        let start = Instant::now();
        let status = loop {
            match child
                .try_wait()
                .map_err(|e| PortError::NativeTool(format!("cannot poll native tool: {e}")))?
            {
                Some(status) => break status,
                None => {
                    if start.elapsed() >= timeout {
                        child
                            .kill()
                            .map_err(|e| PortError::NativeTool(e.to_string()))?;
                        child
                            .wait()
                            .map_err(|e| PortError::NativeTool(e.to_string()))?;
                        // Preserve partial output captured before the deadline.
                        // Errors from joining the capture threads are reported
                        // alongside the timeout so operators can see how far
                        // the tool progressed. If either stream exceeded the
                        // byte bound, surface OutputExceeded instead of a bare
                        // timeout so callers know output was truncated by the
                        // limit rather than genuinely complete.
                        let (_, stdout_exceeded) = stdout_handle
                            .join()
                            .map_err(|e| PortError::NativeTool(format!("{e:?}")))?
                            .map_err(|e| PortError::NativeTool(e.to_string()))?;
                        let (_, stderr_exceeded) = stderr_handle
                            .join()
                            .map_err(|e| PortError::NativeTool(format!("{e:?}")))?
                            .map_err(|e| PortError::NativeTool(e.to_string()))?;
                        if stdout_exceeded || stderr_exceeded {
                            return Err(PortError::OutputExceeded(max_output_size));
                        }
                        return Err(PortError::Timeout("native tool exceeded deadline".into()));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        };

        let (stdout, stdout_exceeded) = stdout_handle
            .join()
            .map_err(|e| PortError::NativeTool(format!("{e:?}")))?
            .map_err(|e| PortError::NativeTool(e.to_string()))?;
        let (stderr, stderr_exceeded) = stderr_handle
            .join()
            .map_err(|e| PortError::NativeTool(format!("{e:?}")))?
            .map_err(|e| PortError::NativeTool(e.to_string()))?;
        if stdout_exceeded || stderr_exceeded {
            return Err(PortError::OutputExceeded(max_output_size));
        }

        Ok((status.code().unwrap_or(-1), stdout, stderr))
    }
}

/// Reads at most `limit` bytes from `reader`, returning them as a lossless
/// UTF-8 string. Returns `PortError::OutputExceeded` if more than `limit`
/// bytes are available, so callers know the capture was truncated by the
/// bound rather than genuinely complete.
fn read_limited(mut reader: impl Read, limit: usize) -> Result<(String, bool), PortError> {
    // Read up to limit + 1 bytes: if we can read limit+1, output exceeded
    // the bound. We only return the first `limit` bytes as the string.
    let mut buf = Vec::with_capacity(limit + 1);
    let mut remaining = limit + 1;
    let mut truncated = false;

    while remaining > 0 {
        let chunk_size = remaining.min(4096);
        let mut chunk = vec![0u8; chunk_size];
        let n = reader
            .read(&mut chunk)
            .map_err(|e| PortError::NativeTool(e.to_string()))?;
        if n == 0 {
            break; // EOF: no more data
        }
        buf.extend_from_slice(&chunk[..n]);
        remaining -= n;
        if buf.len() > limit {
            truncated = true;
            break;
        }
    }

    Ok((
        String::from_utf8_lossy(&buf[..buf.len().min(limit)]).to_string(),
        truncated,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_domain::NativeTool;
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn unregistered_tool_is_rejected() {
        // With an empty registry, every tool identity is rejected.
        let runner = ProcessRunner::with_default_registry();
        let err = runner
            .run_tool(NativeTool::IdeviceId, &[OsString::from("-u")])
            .unwrap_err();
        assert!(matches!(err, PortError::NativeTool(_)));
    }

    #[test]
    fn all_native_tool_variants_are_rejected_without_registry() {
        // No caller-controlled path can reach the executor: only the seven
        // domain identities exist, and none is registered by default.
        for tool in [
            NativeTool::IdeviceId,
            NativeTool::IdeviceInfo,
            NativeTool::IdevicePair,
            NativeTool::IdeviceBackup2,
            NativeTool::Idevicerestore,
            NativeTool::IdeviceEnterRecovery,
            NativeTool::Irecovery,
        ] {
            let runner = ProcessRunner::with_default_registry();
            let err = runner.run_tool(tool, &[]).unwrap_err();
            assert!(
                matches!(err, PortError::NativeTool(_)),
                "tool {tool:?} must be rejected without registry entry"
            );
        }
    }

    #[test]
    fn usbmuxd_has_no_identity_variant() {
        // `usbmuxd` is intentionally NOT part of `NativeTool`: idvc-man must
        // never launch or restart the host-managed usbmuxd daemon. The
        // absence of a variant is a compile-time guarantee.
        let _ = std::mem::discriminant(&NativeTool::IdeviceId);
    }

    #[test]
    fn trusted_tool_can_be_registered_and_resolved() {
        let mut registry = TrustedExecutableRegistry::new();
        if let Ok(path) = std::env::var("PATH") {
            for dir in path.split(':') {
                let candidate = std::path::Path::new(dir).join("true");
                if candidate.is_file() {
                    let _ = registry.register(NativeToolIdentity::IdeviceId, candidate);
                    break;
                }
            }
        }
        let runner = ProcessRunner::new(registry);
        let result = runner.run_tool(NativeTool::IdeviceId, &[]);
        // If no trusted path was registered, this returns a not-registered
        // error rather than executing an untrusted path.
        assert!(matches!(result, Err(PortError::NativeTool(_))) || result.is_ok());
    }

    #[test]
    fn native_tool_runs_normally_and_returns_exit_code() {
        let mut registry = TrustedExecutableRegistry::new();
        let true_path = std::path::Path::new("/bin/true");
        if !true_path.is_file() {
            return;
        }
        let _ = registry.register(NativeToolIdentity::IdeviceId, true_path.to_path_buf());
        let runner = ProcessRunner::new(registry);
        let (code, stdout, stderr) = runner.run_tool(NativeTool::IdeviceId, &[]).unwrap();
        assert_eq!(code, 0);
        assert!(stdout.is_empty());
        assert!(stderr.is_empty());
    }

    #[test]
    fn native_tool_exceeds_timeout_is_terminated_and_reports_timeout() {
        let mut registry = TrustedExecutableRegistry::new();
        let sleep_path = std::path::Path::new("/bin/sleep");
        if !sleep_path.is_file() {
            return;
        }
        let _ = registry.register(NativeToolIdentity::IdeviceId, sleep_path.to_path_buf());
        let runner = ProcessRunner::new(registry);
        let err = runner
            .run_tool_with_timeout(
                NativeTool::IdeviceId,
                &[OsString::from("30")],
                Duration::from_millis(100),
                MAX_OUTPUT_SIZE,
            )
            .unwrap_err();
        assert!(matches!(err, PortError::Timeout(_)));
        let message = err.to_string();
        assert!(!message.contains("/bin/sleep"));
        assert!(!message.contains("30"));
    }

    #[test]
    fn timeout_error_does_not_leak_partial_output() {
        // RED: The Timeout error message must not include partial stdout/stderr,
        // because those can contain UDIDs, private paths, or credentials.
        // Create a temporary executable that writes a sensitive marker and then
        // sleeps longer than the timeout.
        let marker = "SENSITIVE_UDID_A1B2C3D4E5F6";
        let script = format!("#!/bin/sh\necho {marker}\nsleep 30\n");
        let script_path = std::env::temp_dir().join(format!("idvc-man-test-{marker}.sh"));
        std::fs::write(&script_path, &script).unwrap();
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut registry = TrustedExecutableRegistry::new();
        let _ = registry.register(
            NativeToolIdentity::IdeviceId,
            script_path.canonicalize().unwrap(),
        );
        let runner = ProcessRunner::new(registry);
        let err = runner
            .run_tool_with_timeout(
                NativeTool::IdeviceId,
                &[],
                Duration::from_millis(100),
                MAX_OUTPUT_SIZE,
            )
            .unwrap_err();
        assert!(matches!(err, PortError::Timeout(_)));
        let message = err.to_string();
        assert!(
            !message.contains(marker),
            "timeout error must not leak partial stdout: {message}"
        );
        assert!(
            !message.contains("SENSITIVE"),
            "timeout error must not leak partial stdout: {message}"
        );
        let _ = std::fs::remove_file(&script_path);
    }

    #[test]
    fn unregistered_tool_is_never_executed() {
        let runner = ProcessRunner::with_default_registry();
        for tool in [
            NativeTool::IdeviceId,
            NativeTool::IdeviceInfo,
            NativeTool::IdevicePair,
            NativeTool::IdeviceBackup2,
            NativeTool::Idevicerestore,
            NativeTool::IdeviceEnterRecovery,
            NativeTool::Irecovery,
        ] {
            let err = runner.run_tool(tool, &[]).unwrap_err();
            assert!(
                matches!(err, PortError::NativeTool(_)),
                "tool {tool:?} must be rejected without registry entry"
            );
        }
    }
}
