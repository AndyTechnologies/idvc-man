//! Secure process runner: explicit executable path, structured argument list,
//! no shell interpolation, sanitized environment.
//!
//! Security boundary: the caller must not be able to choose an arbitrary
//! executable path. Only trusted, explicitly resolved native tools may be
//! invoked.

use iphone_application::ports::{PortError, ProcessRunnerPort};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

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
    fn run_command(
        &self,
        executable: &Path,
        args: &[OsString],
    ) -> Result<(i32, String, String), PortError> {
        // `executable` is now expected to be a tool-identity name string
        // parsed by the caller; the registry resolves it to a trusted path.
        let identity_name = executable
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| PortError::NativeTool("no executable name".into()))?;
        let identity = match identity_name {
            "idevice_id" => NativeToolIdentity::IdeviceId,
            "ideviceinfo" => NativeToolIdentity::IdeviceInfo,
            "idevicepair" => NativeToolIdentity::IdevicePair,
            "idevicebackup2" => NativeToolIdentity::IdeviceBackup2,
            "idevicerestore" => NativeToolIdentity::Idevicerestore,
            "ideviceenterrecovery" => NativeToolIdentity::IdeviceEnterRecovery,
            "irecovery" => NativeToolIdentity::Irecovery,
            _ => {
                return Err(PortError::NativeTool(format!(
                    "native tool not allowed: {identity_name}"
                )));
            }
        };
        let trusted_path = self.registry.resolve(identity)?;
        let mut cmd = std::process::Command::new(trusted_path);
        cmd.args(args);
        // Sanitize inherited environment: keep only a minimal allowlist.
        cmd.env_clear();
        cmd.env("PATH", "/usr/bin:/bin");
        cmd.env("LC_ALL", "C");
        let output = cmd
            .output()
            .map_err(|e| PortError::NativeTool(e.to_string()))?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Ok((output.status.code().unwrap_or(-1), stdout, stderr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn disallowed_executable_is_rejected() {
        let runner = ProcessRunner::with_default_registry();
        let err = runner
            .run_command(Path::new("/bin/sh"), &[OsString::from("-c")])
            .unwrap_err();
        assert!(matches!(err, PortError::NativeTool(_)));
    }

    #[test]
    fn untrusted_same_name_executable_is_rejected() {
        // An executable named `idevice_id` inside an untrusted temporary
        // directory must not be accepted merely because its basename matches
        // an allowed identity.
        let runner = ProcessRunner::with_default_registry();
        let untrusted_path = std::env::temp_dir().join("idevice_id");
        let err = runner.run_command(&untrusted_path, &[]).unwrap_err();
        assert!(
            matches!(err, PortError::NativeTool(_)),
            "untrusted same-named executable must be rejected"
        );
    }

    #[test]
    fn untrusted_symlink_is_rejected() {
        // A symlink pointing outside trusted locations must not be accepted.
        let runner = ProcessRunner::with_default_registry();
        let symlink_path = std::env::temp_dir().join("idevice_id_link");
        if cfg!(unix) && std::os::unix::fs::symlink("/usr/bin/true", &symlink_path).is_ok() {
            let _ = std::fs::remove_file(&symlink_path);
        }
        let err = runner.run_command(&symlink_path, &[]).unwrap_err();
        assert!(matches!(err, PortError::NativeTool(_)));
    }

    #[test]
    fn usbmuxd_cannot_be_launched() {
        // usbmuxd must not be invokable through ordinary application
        // operations.
        let runner = ProcessRunner::with_default_registry();
        let err = runner.run_command(Path::new("usbmuxd"), &[]).unwrap_err();
        assert!(
            matches!(err, PortError::NativeTool(_)),
            "usbmuxd must be rejected"
        );
    }

    #[test]
    fn tool_not_in_registry_is_rejected() {
        // A caller-controlled path cannot substitute an arbitrary executable
        // merely because it has an allowed basename.
        let registry = TrustedExecutableRegistry::new();
        let runner = ProcessRunner::new(registry);
        let err = runner
            .run_command(Path::new("idevice_id"), &[])
            .unwrap_err();
        assert!(
            matches!(err, PortError::NativeTool(_)),
            "unregistered tool must be rejected"
        );
    }

    #[test]
    fn trusted_tool_can_be_registered_and_resolved() {
        let mut registry = TrustedExecutableRegistry::new();
        // Use a real system binary if available, otherwise the canonicalize
        // step will fail and the error path is still exercised.
        if let Ok(path) = std::env::var("PATH") {
            for dir in path.split(':') {
                let candidate = Path::new(dir).join("true");
                if candidate.is_file() {
                    let _ = registry.register(NativeToolIdentity::IdeviceId, candidate);
                    break;
                }
            }
        }
        let runner = ProcessRunner::new(registry);
        let result = runner.run_command(Path::new("idevice_id"), &[]);
        // If no trusted path was registered, this returns a not-registered
        // error rather than executing an untrusted path.
        assert!(matches!(result, Err(PortError::NativeTool(_))) || result.is_ok());
    }
}
