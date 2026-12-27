//! Device adapter: udev hotplug + libimobiledevice CLI reconciliation.
//!
//! Discovers iPhones by correlating udev USB enumeration with
//! libimobiledevice (`idevice_id`, `ideviceinfo`, `idevicepair`).
//!
//! Design notes:
//! - `DeviceAdapter` holds a `ProcessRunnerPort` injected by the composition
//!   root. It never creates its own runner, so the production path can
//!   execute `idevice_id`/`ideviceinfo`/`idevicepair` through the trusted
//!   registry configured at startup.
//! - udev is a reconciliation signal only: discovery never trusts udev
//!   alone and never fails because of it; libimobiledevice is authoritative
//!   for identity.
//! - `idevice_id -l` lists the USB UDIDs visible to the host-managed
//!   usbmuxd. idvc-man never launches usbmuxd.
//! - `ideviceinfo -u <UDID> --simple` reads ProductType/ProductVersion/
//!   BuildVersion (read-only). `idevicepair -u <UDID> validate` reports the
//!   pairing status (read-only).
//! - UDIDs are mapped to client-side `DeviceId`s privately inside this
//!   adapter instance. UDIDs never leak into the domain, the application
//!   layer, logs, or error messages.
//! - The udev-backed code is feature-gated behind `udev-backend` so the
//!   workspace compiles without libudev.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::Mutex;

use crate::process_runner::ProcessRunner;
use iphone_application::ports::{
    DeviceDiscoveryPort, DeviceInfoPort, PortError, ProcessRunnerPort,
};
use iphone_domain::{
    Device, DeviceId, DeviceState, FirmwareBuild, NativeTool, PairingStatus, ProductType,
};

/// UDID -> DeviceId registry, scoped to one `DeviceAdapter` instance.
///
/// Not static: the adapter's lifetime bounds the registry, so entries can
/// be cleaned up on disconnect/shutdown. UDIDs never leave this adapter.
struct UdidDeviceIdRegistry {
    map: Mutex<HashMap<String, DeviceId>>,
    reverse: Mutex<HashMap<DeviceId, String>>,
    order: Mutex<Vec<String>>, // insertion order, for FIFO expiry
}

impl UdidDeviceIdRegistry {
    fn new() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
            reverse: Mutex::new(HashMap::new()),
            order: Mutex::new(Vec::new()),
        }
    }

    /// Returns the stable `DeviceId` for `udid`, assigning a new one on
    /// first sight. Same UDID always yields the same `DeviceId` while the
    /// adapter instance lives.
    fn device_id_for(&self, udid: &str) -> DeviceId {
        let mut map = self.map.lock().expect("UDID registry mutex poisoned");
        let mut reverse = self.reverse.lock().expect("UDID reverse mutex poisoned");
        let mut order = self.order.lock().expect("UDID order mutex poisoned");
        if let Some(&id) = map.get(udid) {
            return id;
        }
        let id = DeviceId::new();
        map.insert(udid.to_string(), id);
        reverse.insert(id, udid.to_string());
        order.push(udid.to_string());
        id
    }

    /// Returns the UDID for a `device_id`, if known.
    fn udid_for(&self, device_id: &DeviceId) -> Option<String> {
        self.reverse
            .lock()
            .expect("UDID reverse mutex poisoned")
            .get(device_id)
            .cloned()
    }

    /// Removes a UDID from the registry (device disconnected/shutdown).
    fn remove(&self, udid: &str) {
        let mut map = self.map.lock().expect("UDID registry mutex poisoned");
        let mut reverse = self.reverse.lock().expect("UDID reverse mutex poisoned");
        let mut order = self.order.lock().expect("UDID order mutex poisoned");
        if let Some(id) = map.get(udid) {
            reverse.remove(id);
        }
        map.remove(udid);
        order.retain(|u| u != udid);
    }

    /// Number of tracked UDIDs (for tests / observability).
    fn len(&self) -> usize {
        self.map.lock().expect("UDID registry mutex poisoned").len()
    }
}

/// Information reported by `ideviceinfo -u <UDID> --simple`.
#[derive(Default)]
pub(crate) struct IdeviceInfo {
    product_type: Option<String>,
    product_version: Option<String>,
    build_version: Option<String>,
}

/// Device adapter: composed by the composition root with an injected
/// `ProcessRunnerPort`.
pub struct DeviceAdapter {
    runner: Box<dyn ProcessRunnerPort>,
    registry: UdidDeviceIdRegistry,
}

impl DeviceAdapter {
    pub fn new(runner: Box<dyn ProcessRunnerPort>) -> Self {
        Self {
            runner,
            registry: UdidDeviceIdRegistry::new(),
        }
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

        let udids = Self::list_usb_udids(self.runner.as_ref())?;
        let mut devices = Vec::with_capacity(udids.len());
        for udid in udids {
            devices.push(Self::identify_device_by_udid(
                self.runner.as_ref(),
                &self.registry,
                &udid,
            )?);
        }
        Ok(devices)
    }
}

impl DeviceInfoPort for DeviceAdapter {
    fn identify_device(&self, device_id: &DeviceId) -> Result<Device, PortError> {
        let udid = self.registry.udid_for(device_id).ok_or_else(|| {
            PortError::DeviceNotAvailable(format!("device {device_id:?} not known"))
        })?;
        Self::identify_device_by_udid(self.runner.as_ref(), &self.registry, &udid)
    }
}

impl DeviceAdapter {
    /// Counts Apple USB devices currently observed by udev (signal only).
    #[cfg(feature = "udev-backend")]
    fn count_connected_apple_devices() -> Result<usize, PortError> {
        let mut enumerator = udev::Enumerator::new()
            .map_err(|e| PortError::NativeTool(format!("udev enumeration failed: {e}")))?;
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
    fn identify_device_by_udid(
        runner: &dyn ProcessRunnerPort,
        registry: &UdidDeviceIdRegistry,
        udid: &str,
    ) -> Result<Device, PortError> {
        let info = Self::read_device_info(runner, udid)?;
        let pairing = Self::pairing_status(runner, udid)?;
        let device_id = registry.device_id_for(udid);
        let product_type = info
            .product_type
            .map(ProductType::new)
            .transpose()
            .map_err(|e| {
                PortError::NativeTool(format!("ideviceinfo returned invalid ProductType: {e}"))
            })?;
        let mut device = Device::new(
            product_type,
            info.product_version,
            info.build_version.map(FirmwareBuild),
            DeviceState::Connected,
            pairing,
        );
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
    ///
    /// Exit code 0 means `Paired`; any other exit code means `NotPaired`.
    /// Tool/transport errors propagate as `PortError` (they are not
    /// collapsed into `NotPaired`).
    fn pairing_status(
        runner: &dyn ProcessRunnerPort,
        udid: &str,
    ) -> Result<PairingStatus, PortError> {
        let (status, _stdout, _stderr) = runner.run_tool(
            NativeTool::IdevicePair,
            &[
                OsString::from("-u"),
                OsString::from(udid),
                OsString::from("validate"),
            ],
        )?;
        Ok(if status == 0 {
            PairingStatus::Paired
        } else {
            PairingStatus::NotPaired
        })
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
    properties
        .iter()
        .any(|(key, value)| key == "ID_VENDOR_ID" && value == "05ac")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_application::ports::ProcessRunnerPort;
    use std::collections::HashMap;

    /// Scripted process runner: canned responses per native tool, records
    /// every invocation (tool + args) for assertions.
    struct FakeRunner {
        calls: Mutex<Vec<(NativeTool, Vec<String>)>>,
        responses: RunnerResponses,
    }

    /// Canned responses keyed by native tool identity.
    type RunnerResponses = Mutex<HashMap<NativeTool, Result<(i32, String, String), PortError>>>;

    impl FakeRunner {
        fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                responses: Mutex::new(HashMap::new()),
            }
        }

        fn with_response(self, tool: NativeTool, status: i32, stdout: &str, stderr: &str) -> Self {
            self.responses
                .lock()
                .unwrap()
                .insert(tool, Ok((status, stdout.to_string(), stderr.to_string())));
            self
        }

        fn with_error(self, tool: NativeTool, error: PortError) -> Self {
            self.responses.lock().unwrap().insert(tool, Err(error));
            self
        }

        fn calls_for(&self, tool: NativeTool) -> Vec<Vec<String>> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(t, _)| *t == tool)
                .map(|(_, args)| args.clone())
                .collect()
        }
    }

    impl ProcessRunnerPort for FakeRunner {
        fn run_tool(
            &self,
            identity: NativeTool,
            args: &[OsString],
        ) -> Result<(i32, String, String), PortError> {
            self.calls.lock().unwrap().push((
                identity,
                args.iter()
                    .map(|a| a.to_string_lossy().to_string())
                    .collect(),
            ));
            self.responses
                .lock()
                .unwrap()
                .get(&identity)
                .cloned()
                .unwrap_or_else(|| Err(PortError::NativeTool("no scripted response".into())))
        }
    }

    /// Shares a scripted runner between the adapter under test and the
    /// assertions (the runner is interior-mutable).
    #[derive(Clone)]
    struct RunnerHandle(std::sync::Arc<FakeRunner>);

    impl RunnerHandle {
        fn calls_for(&self, tool: NativeTool) -> Vec<Vec<String>> {
            self.0.calls_for(tool)
        }
    }

    impl ProcessRunnerPort for RunnerHandle {
        fn run_tool(
            &self,
            identity: NativeTool,
            args: &[OsString],
        ) -> Result<(i32, String, String), PortError> {
            (*self.0).run_tool(identity, args)
        }
    }

    const UDID_A: &str = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";
    const UDID_B: &str = "b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3";

    fn info_response() -> &'static str {
        "ProductType: iPhone15,2\nProductVersion: 17.0\nBuildVersion: 21A350\n"
    }

    fn paired_response() -> &'static str {
        "SUCCESS\n"
    }

    fn discovery_runner() -> RunnerHandle {
        RunnerHandle(std::sync::Arc::new(
            FakeRunner::new()
                .with_response(
                    NativeTool::IdeviceId,
                    0,
                    &format!("{UDID_A}\n{UDID_B}\n"),
                    "",
                )
                .with_response(NativeTool::IdeviceInfo, 0, info_response(), "")
                .with_response(NativeTool::IdevicePair, 0, paired_response(), ""),
        ))
    }

    #[test]
    fn identify_device_identifies_usb_device() {
        let runner = discovery_runner();
        let registry = UdidDeviceIdRegistry::new();
        let device = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap();
        assert_eq!(device.state, DeviceState::Connected);
        assert_eq!(device.pairing, PairingStatus::Paired);
        assert_eq!(
            device.product_type.as_ref().map(ProductType::as_str),
            Some("iPhone15,2")
        );
        assert_eq!(device.product_version.as_deref(), Some("17.0"));
        assert_eq!(device.build_version, Some(FirmwareBuild("21A350".into())));

        let info_calls = runner.calls_for(NativeTool::IdeviceInfo);
        assert!(
            info_calls
                .iter()
                .any(|args| { args.as_slice() == ["-u", UDID_A, "--simple"] })
        );
        let pair_calls = runner.calls_for(NativeTool::IdevicePair);
        assert!(
            pair_calls
                .iter()
                .any(|args| { args.as_slice() == ["-u", UDID_A, "validate"] })
        );
    }

    #[test]
    fn device_id_stable_across_reconnection() {
        let runner = discovery_runner();
        let registry = UdidDeviceIdRegistry::new();
        let first = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap();
        let second = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap();
        assert_eq!(first.id, second.id);
        let other = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_B).unwrap();
        assert_ne!(first.id, other.id);
    }

    #[test]
    fn list_usb_udids_normal() {
        let runner = RunnerHandle(std::sync::Arc::new(FakeRunner::new().with_response(
            NativeTool::IdeviceId,
            0,
            &format!("{UDID_A}\n{UDID_B}\n"),
            "",
        )));
        let udids = DeviceAdapter::list_usb_udids(&runner).unwrap();
        assert_eq!(udids, vec![UDID_A.to_string(), UDID_B.to_string()]);
    }

    #[test]
    fn list_usb_udids_empty() {
        let runner = RunnerHandle(std::sync::Arc::new(FakeRunner::new().with_response(
            NativeTool::IdeviceId,
            0,
            "",
            "",
        )));
        assert!(DeviceAdapter::list_usb_udids(&runner).unwrap().is_empty());
    }

    #[test]
    fn list_usb_udids_duplicates_and_invalid() {
        let runner = RunnerHandle(std::sync::Arc::new(FakeRunner::new().with_response(
            NativeTool::IdeviceId,
            0,
            &format!("garbage\n{UDID_A}\n{UDID_A}\ntoo-short\n"),
            "",
        )));
        let udids = DeviceAdapter::list_usb_udids(&runner).unwrap();
        assert_eq!(udids, vec![UDID_A.to_string()]);
    }

    #[test]
    fn list_usb_udids_nonzero_exit_errors() {
        let runner = RunnerHandle(std::sync::Arc::new(FakeRunner::new().with_response(
            NativeTool::IdeviceId,
            1,
            "",
            "usb error",
        )));
        let err = DeviceAdapter::list_usb_udids(&runner).unwrap_err();
        let message = err.to_string();
        assert!(matches!(err, PortError::NativeTool(_)));
        assert!(!message.contains("udid") && !message.contains("UDID"));
    }

    #[test]
    fn pairing_not_paired_when_validate_fails() {
        let runner = RunnerHandle(std::sync::Arc::new(
            FakeRunner::new()
                .with_response(NativeTool::IdeviceId, 0, &format!("{UDID_A}\n"), "")
                .with_response(NativeTool::IdeviceInfo, 0, info_response(), "")
                .with_response(NativeTool::IdevicePair, 1, "NOT ready to pair\n", ""),
        ));
        let registry = UdidDeviceIdRegistry::new();
        let device = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap();
        assert_eq!(device.pairing, PairingStatus::NotPaired);
    }

    #[test]
    fn missing_product_info_fields_are_none() {
        let runner = RunnerHandle(std::sync::Arc::new(
            FakeRunner::new()
                .with_response(NativeTool::IdeviceId, 0, &format!("{UDID_A}\n"), "")
                .with_response(
                    NativeTool::IdeviceInfo,
                    0,
                    "ProductType: iPhone15,2\n", // Recovery/DFU-like: no version/build
                    "",
                )
                .with_response(NativeTool::IdevicePair, 0, paired_response(), ""),
        ));
        let registry = UdidDeviceIdRegistry::new();
        let device = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap();
        assert_eq!(
            device.product_type.as_ref().map(ProductType::as_str),
            Some("iPhone15,2")
        );
        assert!(device.product_version.is_none());
        assert!(device.build_version.is_none());
        assert_eq!(device.state, DeviceState::Connected);
    }

    #[test]
    fn ideviceinfo_failure_propagates_without_udid() {
        let runner = RunnerHandle(std::sync::Arc::new(
            FakeRunner::new()
                .with_response(NativeTool::IdeviceId, 0, &format!("{UDID_A}\n"), "")
                .with_response(
                    NativeTool::IdeviceInfo,
                    1,
                    "",
                    &format!("device {UDID_A} not found"),
                ),
        ));
        let registry = UdidDeviceIdRegistry::new();
        let err = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap_err();
        let message = err.to_string();
        assert!(
            !message.contains(UDID_A),
            "error message must not leak UDID: {message}"
        );
    }

    #[test]
    fn runner_timeout_propagates() {
        let runner = RunnerHandle(std::sync::Arc::new(
            FakeRunner::new()
                .with_response(NativeTool::IdeviceId, 0, &format!("{UDID_A}\n"), "")
                .with_error(
                    NativeTool::IdeviceInfo,
                    PortError::Timeout("ideviceinfo timed out".into()),
                ),
        ));
        let registry = UdidDeviceIdRegistry::new();
        let err = DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).unwrap_err();
        assert!(matches!(err, PortError::Timeout(_)));
    }

    #[test]
    fn invalid_product_type_is_rejected() {
        let runner = RunnerHandle(std::sync::Arc::new(
            FakeRunner::new()
                .with_response(NativeTool::IdeviceId, 0, &format!("{UDID_A}\n"), "")
                .with_response(NativeTool::IdeviceInfo, 0, "ProductType: !!invalid!!\n", "")
                .with_response(NativeTool::IdevicePair, 0, paired_response(), ""),
        ));
        let registry = UdidDeviceIdRegistry::new();
        assert!(DeviceAdapter::identify_device_by_udid(&runner, &registry, UDID_A).is_err());
    }

    #[test]
    fn adapter_uses_injected_runner() {
        // The adapter must use the runner injected at construction, not
        // create its own. Verify by counting calls to the injected fake.
        let runner = discovery_runner();
        let adapter = DeviceAdapter::new(Box::new(runner.clone()));
        let _ = adapter.discover_devices();
        let calls = runner.calls_for(NativeTool::IdeviceId);
        assert!(!calls.is_empty(), "adapter must call the injected runner");
    }

    #[test]
    fn parse_idevice_id_list_normal() {
        let udids = parse_idevice_id_list(&format!("{UDID_A}\n{UDID_B}\n"));
        assert_eq!(udids, vec![UDID_A.to_string(), UDID_B.to_string()]);
    }

    #[test]
    fn parse_idevice_id_list_empty() {
        assert!(parse_idevice_id_list("").is_empty());
        assert!(parse_idevice_id_list("\n\n").is_empty());
    }

    #[test]
    fn parse_idevice_id_list_duplicates_and_invalid() {
        let udids = parse_idevice_id_list(&format!("garbage\n{UDID_A}\n{UDID_A}\ntoo-short\n"));
        assert_eq!(udids, vec![UDID_A.to_string()]);
    }

    #[test]
    fn parse_ideviceinfo_simple_correct() {
        let info = parse_ideviceinfo_simple(info_response());
        assert_eq!(info.product_type.as_deref(), Some("iPhone15,2"));
        assert_eq!(info.product_version.as_deref(), Some("17.0"));
        assert_eq!(info.build_version.as_deref(), Some("21A350"));
    }

    #[test]
    fn parse_ideviceinfo_simple_missing_fields() {
        let info = parse_ideviceinfo_simple("ProductType: iPhone15,2\n");
        assert_eq!(info.product_type.as_deref(), Some("iPhone15,2"));
        assert!(info.product_version.is_none());
        assert!(info.build_version.is_none());
    }

    #[test]
    fn parse_ideviceinfo_simple_ignores_unknown_and_malformed_lines() {
        let info = parse_ideviceinfo_simple(
            "ProductType: iPhone15,2\nrandom junk\nBuildVersion: 21A350\n",
        );
        assert_eq!(info.product_type.as_deref(), Some("iPhone15,2"));
        assert_eq!(info.build_version.as_deref(), Some("21A350"));
    }

    #[test]
    fn parse_ideviceinfo_simple_strips_quotes() {
        let info = parse_ideviceinfo_simple("ProductType: \"iPhone15,2\"\n");
        assert_eq!(info.product_type.as_deref(), Some("iPhone15,2"));
    }

    #[test]
    fn is_valid_udid_checks_length_and_hex() {
        assert!(is_valid_udid(UDID_A));
        assert!(!is_valid_udid("too-short"));
        assert!(!is_valid_udid("garbage-garbage-garbage-garbage-garba"));
        assert!(!is_valid_udid(&format!("{UDID_A}G"))); // 41 chars
    }

    #[test]
    fn udev_apple_vendor_is_recognized() {
        assert!(is_apple_usb_device(&[(
            "ID_VENDOR_ID".to_string(),
            "05ac".to_string()
        )]));
        assert!(!is_apple_usb_device(&[(
            "ID_VENDOR_ID".to_string(),
            "1234".to_string()
        )]));
        assert!(!is_apple_usb_device(&[]));
    }

    #[test]
    fn registry_removes_udid_on_disconnect() {
        let registry = UdidDeviceIdRegistry::new();
        let id_a = registry.device_id_for(UDID_A);
        assert_eq!(registry.len(), 1);
        registry.remove(UDID_A);
        assert_eq!(registry.len(), 0);
        // A new lookup after removal assigns a fresh DeviceId.
        let id_a2 = registry.device_id_for(UDID_A);
        assert_ne!(id_a, id_a2);
    }
}
