//! Host integration: native dependency detection (usbmuxd, libimobiledevice,
//! idevicerestore) and diagnostics. Read-only — never mutates the host.

use std::path::Path;

pub struct HostIntegration;

impl HostIntegration {
    pub fn new() -> Self {
        Self
    }

    /// Checks whether an executable exists on the current PATH.
    pub fn which<P: AsRef<Path>>(&self, executable: P) -> bool {
        if let Ok(path) = std::env::var("PATH") {
            for dir in path.split(':') {
                let full = std::path::Path::new(dir).join(executable.as_ref());
                if full.is_file() {
                    return true;
                }
            }
        }
        false
    }
}

pub fn diagnostic_summary() -> String {
    "host integration diagnostic stub".into()
}
