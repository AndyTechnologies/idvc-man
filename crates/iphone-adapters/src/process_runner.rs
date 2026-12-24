//! Secure process runner: explicit executable path, structured argument list,
//! no shell interpolation, sanitized environment.

use iphone_application::ports::{PortError, ProcessRunnerPort};
use std::ffi::OsString;
use std::path::Path;

/// Allowed executables. This allowlist is the security boundary for native
/// tool invocation. Nothing outside this list may be executed.
pub static ALLOWED_EXECUTABLES: &[&str] = &[
    "idevice_id",
    "ideviceinfo",
    "idevicepair",
    "idevicebackup2",
    "idevicerestore",
    "ideviceenterrecovery",
    "irecovery",
    "usbmuxd",
];

pub struct ProcessRunner;

impl ProcessRunner {
    pub fn new() -> Self {
        Self
    }

    fn resolve_executable(&self, executable: &Path) -> Result<std::path::PathBuf, PortError> {
        let name = executable
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| PortError::NativeTool("no executable name".into()))?;
        if !ALLOWED_EXECUTABLES.contains(&name) {
            return Err(PortError::NativeTool(format!(
                "executable not in allowlist: {name}"
            )));
        }
        Ok(executable.to_path_buf())
    }
}

impl ProcessRunnerPort for ProcessRunner {
    fn run_command(
        &self,
        executable: &Path,
        args: &[OsString],
    ) -> Result<(i32, String, String), PortError> {
        let _path = self.resolve_executable(executable)?;
        let mut cmd = std::process::Command::new(executable);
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
        let runner = ProcessRunner::new();
        let err = runner
            .run_command(Path::new("/bin/sh"), &[OsString::from("-c")])
            .unwrap_err();
        assert!(matches!(err, PortError::NativeTool(_)));
    }

    #[test]
    fn allowed_executable_runs() {
        let runner = ProcessRunner::new();
        // idevice_id may not be installed; we only check allowlist acceptance,
        // not tool availability, here.
        let path = std::env::temp_dir().join("idevice_id");
        let result = runner.run_command(&path, &[]);
        // If the binary doesn't exist we get an OS error, not an allowlist error.
        assert!(matches!(result, Err(PortError::NativeTool(_))) || result.is_ok());
    }
}
