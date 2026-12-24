//! Device adapter: udev hotplug + libimobiledevice CLI reconciliation.

use iphone_application::ports::{DeviceDiscoveryPort, PortError};
use iphone_domain::Device;

pub struct DeviceAdapter;

impl DeviceAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl DeviceDiscoveryPort for DeviceAdapter {
    fn discover_devices(&self) -> Result<Vec<Device>, PortError> {
        Err(PortError::NotImplemented(
            "udev/libimobiledevice discovery requires the udev spike".into(),
        ))
    }
}
