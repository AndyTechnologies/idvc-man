//! Headless integration tests for the production dashboard view.
//!
//! Runs without a physical iPhone and without a real X11/Wayland display,
//! using GPUI Kit's headless test support.

use crate::views::DashboardView;
use gpui_kit::prelude::*;
use gpui_kit::{Window, WindowOptions};
use iphone_domain::DeviceState;

#[gpui_kit::test]
async fn dashboard_renders_disconnected_state(cx: &mut gpui_kit::App) {
    gpui_kit::open_window(
        WindowOptions::default(),
        cx,
        |_, cx| cx.new(|cx| DashboardView::new()),
    )
    .detach_and_log_err(cx);

    cx.run();

    let window = cx
        .focused_window()
        .expect("a window should be focused after opening");
    let _label = window.find_by_label("Device status");
}

#[gpui_kit::test]
async fn dashboard_shows_native_integration_labels(cx: &mut gpui_kit::App) {
    gpui_kit::open_window(
        WindowOptions::default(),
        cx,
        |_, cx| {
            cx.new(|cx| {
                DashboardView::new().with_native_status(
                    "Available",
                    "Available",
                    "Available",
                )
            })
        },
    )
    .detach_and_log_err(cx);

    cx.run();

    let window = cx
        .focused_window()
        .expect("a window should be focused after opening");
    let _usbmuxd = window.find_by_label("usbmuxd:");
    let _libimobiledevice = window.find_by_label("libimobiledevice:");
    let _idevicerestore = window.find_by_label("idevicerestore:");
}

#[gpui_kit::test]
async fn dashboard_shows_connected_state(cx: &mut gpui_kit::App) {
    gpui_kit::open_window(
        WindowOptions::default(),
        cx,
        |_, cx| {
            cx.new(|cx| {
                DashboardView::new()
                    .with_device_state(DeviceState::Connected)
                    .with_status_message("Device ready")
            })
        },
    )
    .detach_and_log_err(cx);

    cx.run();

    let window = cx
        .focused_window()
        .expect("a window should be focused after opening");
    let _connected = window.find_by_label("Connected");
}

#[gpui_kit::test]
async fn dashboard_refresh_button_is_present(cx: &mut gpui_kit::App) {
    gpui_kit::open_window(
        WindowOptions::default(),
        cx,
        |_, cx| cx.new(|cx| DashboardView::new()),
    )
    .detach_and_log_err(cx);

    cx.run();

    let window = cx
        .focused_window()
        .expect("a window should be focused after opening");
    let _refresh = window.find_by_label("Refresh diagnostics");
}
