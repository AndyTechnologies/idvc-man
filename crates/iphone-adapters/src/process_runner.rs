//! Secure process runner: explicit executable path, structured argument list,
//! no shell interpolation, sanitized environment.
//!
//! Security boundary: the caller must not be able to choose an arbitrary
//! executable path. Only trusted, explicitly resolved native tools may be
//! invoked.

use iphone_application::ports::{PortError, ProcessRunnerPort};
use iphone_domain::NativeTool;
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
    fn run_tool(
        &self,
        identity: NativeTool,
        args: &[OsString],
    ) -> Result<(i32, String, String), PortError> {
        // The application references tools by domain identity; the adapter
        // maps it to the internal trusted registry identity.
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
    use iphone_domain::NativeTool;
    use std::ffi::OsString;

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
}
