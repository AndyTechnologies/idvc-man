//! Presentation views (production implementation).
//!
//! Owns presentation, view state, user interaction, explicit confirmation UX,
//! and operation progress.
//!
//! Dependency rule: depends on `iphone-application` + `iphone-domain` only.
//! Never place authoritative safety logic exclusively in the UI.

use gpui_kit::{Context, IntoElement, Render, Window, WindowOptions, div, prelude::*};
use iphone_domain::{DeviceState, PairingStatus};

/// Main dashboard view.
///
/// Renders device status and native integration diagnostics using only
/// application-layer state (fakes in tests, real adapters in production).
pub struct DashboardView {
    device_state: DeviceState,
    pairing: PairingStatus,
    native_usbmuxd: String,
    native_libimobiledevice: String,
    native_idevicerestore: String,
    status_message: String,
}

impl DashboardView {
    pub fn new() -> Self {
        Self {
            device_state: DeviceState::Disconnected,
            pairing: PairingStatus::Unknown,
            native_usbmuxd: "Checking…".into(),
            native_libimobiledevice: "Checking…".into(),
            native_idevicerestore: "Checking…".into(),
            status_message: "Ready".into(),
        }
    }

    pub fn with_device_state(mut self, state: DeviceState) -> Self {
        self.device_state = state;
        self
    }

    pub fn with_pairing(mut self, pairing: PairingStatus) -> Self {
        self.pairing = pairing;
        self
    }

    pub fn with_native_status(
        mut self,
        usbmuxd: &str,
        libimobiledevice: &str,
        idevicerestore: &str,
    ) -> Self {
        self.native_usbmuxd = usbmuxd.into();
        self.native_libimobiledevice = libimobiledevice.into();
        self.native_idevicerestore = idevicerestore.into();
        self
    }

    pub fn with_status_message(mut self, message: &str) -> Self {
        self.status_message = message.into();
        self
    }
}

impl Render for DashboardView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let device_label = if self.pairing == PairingStatus::Paired {
            "Paired".to_string()
        } else {
            match self.device_state {
                DeviceState::Connected => "Connected".to_string(),
                DeviceState::Disconnected => "No device connected.".to_string(),
                DeviceState::Locked => "Locked / not paired".to_string(),
                DeviceState::Recovery => "Recovery mode".to_string(),
                DeviceState::Dfu => "DFU mode".to_string(),
                DeviceState::Unknown => "Unknown".to_string(),
            }
        };

        div()
            .id("dashboard")
            .child(div().child("idvc-man"))
            .child(div().child("Device status"))
            .child(div().child(div().child(device_label)))
            .child(div().child("Native integration"))
            .child(
                div()
                    .child(
                        div()
                            .child(div().child("usbmuxd:"))
                            .child(div().child(self.native_usbmuxd.clone())),
                    )
                    .child(
                        div()
                            .child(div().child("libimobiledevice:"))
                            .child(div().child(self.native_libimobiledevice.clone())),
                    )
                    .child(
                        div()
                            .child(div().child("idevicerestore:"))
                            .child(div().child(self.native_idevicerestore.clone())),
                    ),
            )
            .child(div().child(div().child("Refresh diagnostics")))
            .child(div().child(div().child(self.status_message.clone())))
    }
}

impl Default for DashboardView {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_view_renders_disconnected_state() {
        let view = DashboardView::new().with_status_message("Ready");
        assert_eq!(view.device_state, DeviceState::Disconnected);
        assert_eq!(view.status_message, "Ready");
    }

    #[test]
    fn dashboard_view_accepts_device_states() {
        let connected = DashboardView::new().with_device_state(DeviceState::Connected);
        assert_eq!(connected.device_state, DeviceState::Connected);

        let paired = DashboardView::new()
            .with_device_state(DeviceState::Connected)
            .with_pairing(PairingStatus::Paired);
        assert_eq!(paired.device_state, DeviceState::Connected);
        assert_eq!(paired.pairing, PairingStatus::Paired);

        let locked = DashboardView::new().with_device_state(DeviceState::Locked);
        assert_eq!(locked.device_state, DeviceState::Locked);
    }
}
