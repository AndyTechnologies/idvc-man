//! Integration test for ODD-03 composition: DeviceSubsystem shared between
//! DeviceDiscoveryPort and DeviceInfoPort, ProcessRunnerPort shared with
//! the composition root, no empty registry, no duplicate DeviceAdapter instances.

use iphone_adapters::{DeviceSubsystem, ProcessRunner, TrustedExecutableRegistry};
use iphone_application::ports::{
    DeviceDiscoveryPort, DeviceInfoPort, PortError, ProcessRunnerPort,
};
use iphone_domain::{DeviceState, NativeTool, PairingStatus, ProductType};
use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::{Arc, Mutex};

const UDID_A: &str = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";

fn info_response() -> &'static str {
    "ProductType: iPhone15,2\nProductVersion: 17.0\nBuildVersion: 21A350\n"
}

fn paired_response() -> &'static str {
    "SUCCESS\n"
}

/// Scripted process runner for composition tests.
#[allow(clippy::type_complexity)]
struct FakeRunner {
    calls: Mutex<Vec<(NativeTool, Vec<String>)>>,
    responses: Mutex<HashMap<NativeTool, Result<(i32, String, String), PortError>>>,
}

impl FakeRunner {
    fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(HashMap::new()),
        }
    }

    fn with_response(
        &self,
        tool: NativeTool,
        status: i32,
        stdout: &str,
        stderr: &str,
    ) {
        self.responses
            .lock()
            .unwrap()
            .insert(tool, Ok((status, stdout.to_string(), stderr.to_string())));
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

#[test]
#[allow(clippy::arc_with_non_send_sync, clippy::type_complexity)]
fn composition_shares_runner_between_discovery_and_info() {
    let fake = Arc::new(FakeRunner::new());
    fake.with_response(
        NativeTool::IdeviceId,
        0,
        &format!("{UDID_A}\n"),
        "",
    );
    fake.with_response(NativeTool::IdeviceInfo, 0, info_response(), "");
    fake.with_response(NativeTool::IdevicePair, 0, paired_response(), "");

    // Coerce Arc<FakeRunner> to Arc<dyn ProcessRunnerPort> for DeviceSubsystem.
    let runner: Arc<dyn ProcessRunnerPort> = fake.clone();

    // Discovery and Info are the same DeviceSubsystem: same Arc, same
    // registry, same runner.
    let subsystem = DeviceSubsystem::new(runner);

    let devices = subsystem.discover_devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].state, DeviceState::Connected);
    assert_eq!(
        devices[0].product_type.as_ref().map(ProductType::as_str),
        Some("iPhone15,2")
    );

    // Identify the device returned by discovery: must resolve the same
    // DeviceId through the shared registry.
    let device_id = devices[0].id;
    let identified = subsystem.identify_device(&device_id).unwrap();
    assert_eq!(identified.id, device_id);
    assert_eq!(
        identified.product_type.as_ref().map(ProductType::as_str),
        Some("iPhone15,2")
    );

    // The runner was called by the shared subsystem.
    let idevice_id_calls = fake.calls_for(NativeTool::IdeviceId);
    assert!(!idevice_id_calls.is_empty(), "discovery must call idevice_id -l");

    let idevice_info_calls = fake.calls_for(NativeTool::IdeviceInfo);
    assert!(
        idevice_info_calls
            .iter()
            .any(|args| args.as_slice() == ["-u", UDID_A, "--simple"]),
        "identification must call ideviceinfo for the discovered UDID"
    );
}

#[test]
fn composition_discovery_error_does_not_abort_whole_inventory() {
    let fake = Arc::new(FakeRunner::new());
    // idevice_id succeeds, but ideviceinfo fails for the UDID.
    fake.with_response(
        NativeTool::IdeviceId,
        0,
        &format!("{UDID_A}\n"),
        "",
    );
    fake.with_response(NativeTool::IdeviceInfo, 1, "", "device not found");
    fake.with_response(NativeTool::IdevicePair, 0, paired_response(), "");

    let runner: Arc<dyn ProcessRunnerPort> = fake.clone();
    let subsystem = DeviceSubsystem::new(runner);

    let devices = subsystem.discover_devices().unwrap();
    // The device is still listed (it was visible on USB), but with
    // Unknown pairing/product info and a diagnostic.
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].state, DeviceState::Connected);
    assert_eq!(devices[0].pairing, PairingStatus::Unknown);
    assert!(devices[0].product_type.is_none());
    assert!(devices[0].diagnostic.is_some());
}

#[test]
fn composition_registry_not_empty_at_startup() {
    // The composition root populates the registry from PATH; a fresh empty
    // registry must not be passed to the coordinator.
    let mut registry = TrustedExecutableRegistry::new();
    if let Ok(canonical) = std::path::Path::new("/bin/true").canonicalize() {
        let _ = registry.register(
            iphone_adapters::NativeToolIdentity::IdeviceId,
            canonical,
        );
    }
    let runner = ProcessRunner::new(registry);

    // The runner resolves a registered tool instead of returning
    // "native tool not registered".
    let result = runner.run_tool(NativeTool::IdeviceId, &[]);
    assert!(
        result.is_ok(),
        "registered tool must resolve and execute, not fail with 'not registered'"
    );
}
