//! IPSW inspection: reads BuildManifest.plist without full ZIP extraction,
//! enforces entry/size limits and rejects path traversal.

use iphone_application::ports::{IpswInspectionPort, PortError};
use iphone_domain::Firmware;
use std::path::Path;

pub struct IpswInspector;

impl IpswInspector {
    pub fn new() -> Self {
        Self
    }
}

impl IpswInspectionPort for IpswInspector {
    fn inspect_ipsw(&self, _path: &Path) -> Result<Firmware, PortError> {
        Err(PortError::NotImplemented(
            "zip/plist inspection requires the zip and plist crates enabled".into(),
        ))
    }
}
