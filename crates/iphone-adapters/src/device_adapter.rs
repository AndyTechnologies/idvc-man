//! Device adapter: udev hotplug + libimobiledevice CLI reconciliation.
//!
//! Discovers iPhones by correlating udev USB enumeration with
//! libimobiledevice (`idevice_id`, `ideviceinfo`, `idevicepair`).
//!
//! Design notes:
//! - udev is a reconciliation signal only: discovery never trusts udev
//!   alone and never fails because of it; libimobiledevice is authoritative
//!   for identity.
//! - `idevice_id -l` lists the USB UDIDs visible to the host-managed
//!   usbmuxd. idvc-man never launches usbmuxd.
//! - `ideviceinfo -u <UDID> --simple` reads ProductType/ProductVersion/
//!   BuildVersion (read-only). `idevicepair -u <UDID> validate` reports the
//!   pairing status (read-only).
//! - UDIDs are mapped to client-side `DeviceId`s privately inside this
//!   adapter. UDIDs never leak into the domain, the application layer,
//!   logs, or error messages.
//! - The udev-backed code is feature-gated behind `udev-backend` so the
//!   workspace compiles without libudev.

use std::collections::HashSet;
use std::ffi::OsString;

use iphone_application::ports::{DeviceDiscoveryPort, PortError, ProcessRunnerPort};
use iphone_domain::{Device, DeviceId, DeviceState, FirmwareBuild, NativeTool, ProductType};

/// UDID -> DeviceId mapping kept privately by the adapter. Entries are
/// monotonic: a device keeps its `DeviceId` across reconnects while it is
/// tracked here. UDIDs never leave this adapter.
struct UdidDeviceIdRegistry {
    map: std::sync::Mutex<std::collections::HashMap<String, DeviceId>>,
}

impl UdidDeviceIdRegistry {
    fn new() -> Self {
        Self {
            map: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Returns the stable `DeviceId` for `udid`, assigning a new one on
    /// first sight. Same UDID always yields the same `DeviceId`.
    fn device_id_for(&self, udid: &str) -> DeviceId {
        let mut map = self.map.lock().expect("UDID registry mutex poisoned");
        if let Some(&id) = map.get(udid) {
            return id;
        }
        let id = DeviceId::new();
        map.insert(udid.to_string(), id);
        id
    }
}

/// Information reported by `ideviceinfo -u <UDID> --simple`.
#[derive(Default)]
pub(crate) struct IdeviceInfo {
    product_type: Option<String>,
    product_version: Option<String>,
    build_version: Option<String>,
}

pub struct DeviceAdapter {
    process_runner: Box<dyn ProcessRunnerPort>,
    registry: UdidDeviceIdRegistry,
}

impl DeviceAdapter {
    pub fn new() -> Self {
        Self {
            process_runner: Box::new(
                crate::process_runner::ProcessRunner::with_default_registry(),
            ),
            registry: UdidDeviceIdRegistry::new(),
        }
    }

    /// Injects a process runner. Used by tests; production wiring passes a
    /// runner whose `TrustedExecutableRegistry` knows the native tools.
    pub fn with_process_runner(mut self, runner: Box<dyn ProcessRunnerPort>) -> Self {
        self.process_runner = runner;
        self
    }
}

impl DeviceDiscoveryPort for DeviceAdapter {
    fn discover_devices(&self) -> Result<Vec<Device>, PortError> {
        // Udev is a reconciliation signal only: its result never gates
        // discovery and never fails it.
        #[cfg(feature = "udev-backend")]
        let _udev_signal = Self::count_connected_apple_devices().ok();
        #[cfg(not(feature = "udev-backend"))]
        let _udev_signal: Option<usize> = None;

        let runner = &*self.process_runner;
        let udids = Self::list_usb_udids(runner)?;
        let mut devices = Vec::with_capacity(udids.len());
        for udid in udids {
            devices.push(Self::identify_device(runner, &self.registry, &udid)?);
        }
        Ok(devices)
    }
}

impl DeviceAdapter {
    /// Counts Apple USB devices currently observed by udev (signal only).
    #[cfg(feature = "udev-backend")]
    fn count_connected_apple_devices() -> Result<usize, PortError> {
        let mut enumerator = udev::Enumerator::new().map_err(|e| {
            PortError::NativeTool(format!("udev enumeration failed: {e}"))
        })?;
        enumerator
            .match_subsystem("usb")
            .map_err(|e| PortError::NativeTool(format!("udev usb filter failed: {e}")))?;
        let mut count = 0;
        for device in enumerator
            .scan_devices()
            .map_err(|e| PortError::NativeTool(format!("udev scan failed: {e}")))?
        {
            let vendor = device
                .property_value("ID_VENDOR_ID")
                .and_then(|v| v.to_str().map(String::from));
            let properties = [("ID_VENDOR_ID".to_string(), vendor.unwrap_or_default())];
            if is_apple_usb_device(&properties) {
                count += 1;
            }
        }
        Ok(count)
    }

    #[cfg(not(feature = "udev-backend"))]
    fn count_connected_apple_devices() -> Result<usize, PortError> {
        // libudev not compiled in: no kernel signal, discovery relies on
        // libimobiledevice alone.
        Ok(0)
    }

    /// Runs `idevice_id -l` and returns the unique, format-valid UDIDs.
    /// The raw UDIDs never leave this adapter.
    fn list_usb_udids(runner: &dyn ProcessRunnerPort) -> Result<Vec<String>, PortError> {
        let (status, stdout, _stderr) =
            runner.run_tool(NativeTool::IdeviceId, &[OsString::from("-l")])?;
        if status != 0 {
            return Err(PortError::NativeTool(format!(
                "idevice_id -l exited with status {status}"
            )));
        }
        let mut udids = Vec::new();
        let mut seen = HashSet::new();
        for line in stdout.lines() {
            let udid = line.trim();
            if udid.is_empty() || !is_valid_udid(udid) {
                continue;
            }
            if seen.insert(udid.to_string()) {
                udids.push(udid.to_string());
            }
        }
        Ok(udids)
    }

    /// Identifies one USB device by UDID: product info via ideviceinfo,
    /// pairing status via idevicepair (read-only validate).
    fn identify_device(
        runner: &dyn ProcessRunnerPort,
        registry: &UdidDeviceIdRegistry,
        udid: &str,
    ) -> Result<Device, PortError> {
        let info = Self::read_device_info(runner, udid)?;
        let paired = Self::pairing_status(runner, udid)?;
        let device_id = registry.device_id_for(udid);
        let product_type = info
            .product_type
            .map(ProductType::new)
            .transpose()
            .map_err(|e| PortError::NativeTool(format!("ideviceinfo returned invalid ProductType: {e}")))?;
        let mut device = Device::new(
            product_type,
            info.product_version,
            info.build_version.map(FirmwareBuild),
            DeviceState::Connected,
            paired,
        );
        // The registry assigns the stable client-side id for this UDID.
        device.id = device_id;
        Ok(device)
    }

    /// Runs `ideviceinfo -u <UDID> --simple` and parses the `key: value`
    /// output. Never includes the UDID in error messages.
    fn read_device_info(
        runner: &dyn ProcessRunnerPort,
        udid: &str,
    ) -> Result<IdeviceInfo, PortError> {
        let (status, stdout, _stderr) = runner.run_tool(
            NativeTool::IdeviceInfo,
            &[
                OsString::from("-u"),
                OsString::from(udid),
                OsString::from("--simple"),
            ],
        )?;
        if status != 0 {
            return Err(PortError::NativeTool(format!(
                "ideviceinfo exited with status {status}"
            )));
        }
        Ok(parse_ideviceinfo_simple(&stdout))
    }

    /// Read-only pairing status via `idevicepair -u <UDID> validate`.
    /// Exit code 0 means paired/trusted; any other code means pairing is
    /// required. Tool errors propagate (for example an unregistered tool).
    fn pairing_status(runner: &dyn ProcessRunnerPort, udid: &str) -> Result<bool, PortError> {
        let (status, _stdout, _stderr) = runner.run_tool(
            NativeTool::IdevicePair,
            &[
                OsString::from("-u"),
                OsString::from(udid),
                OsString::from("validate"),
            ],
        )?;
        Ok(status == 0)
    }
}

/// `idevice_id -l` prints 40-hex UDIDs; anything else is not a UDID.
pub(crate) fn is_valid_udid(candidate: &str) -> bool {
    candidate.len() == 40 && candidate.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `idevice_id -l` parser: one trimmed UDID per line, blanks and invalid
/// entries skipped, duplicates removed (first occurrence wins).
pub(crate) fn parse_idevice_id_list(output: &str) -> Vec<String> {
    let mut udids = Vec::new();
    let mut seen = HashSet::new();
    for line in output.lines() {
        let udid = line.trim();
        if udid.is_empty() || !is_valid_udid(udid) || !seen.insert(udid.to_string()) {
            continue;
        }
        udids.push(udid.to_string());
    }
    udids
}

/// `ideviceinfo --simple` parser: `key: value` lines; surrounding quotes
/// stripped. Unknown keys are ignored. Missing keys yield `None`.
pub(crate) fn parse_ideviceinfo_simple(output: &str) -> IdeviceInfo {
    let mut info = IdeviceInfo::default();
    for line in output.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"');
        match key {
            "ProductType" => info.product_type = Some(value.to_string()),
            "ProductVersion" => info.product_version = Some(value.to_string()),
            "BuildVersion" => info.build_version = Some(value.to_string()),
            _ => {}
        }
    }
    info
}

/// True when udev properties describe an Apple USB device.
pub(crate) fn is_apple_usb_device(properties: &[(String, String)]) -> bool {
    properties.iter().any(|(key, value)| key == "ID_VENDOR_ID" && value == "05ac")
}
