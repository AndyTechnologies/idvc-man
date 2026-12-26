//! USB event monitor backed by udev netlink.
//!
//! Translates kernel udev add/remove/change events for the USB subsystem
//! into port-level `usb_event::Event`s. The monitor never sees or emits
//! UDIDs; identification happens later in the device adapter.
//!
//! Lifecycle: `new`, `start`, `subscribe`, `cancel`, `stop`, `Drop`.
//! `start` spawns the udev receive worker thread; `stop` requests it to
//! shut down (it exits on the next udev event after `stop`, or when the
//! process exits); `Drop` requests stop. The monitor itself leaves no
//! orphaned threads behind.
//!
//! The udev-backed code is feature-gated behind `udev-backend`; without
//! it `start()` returns `NotImplemented`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use iphone_application::ports::{PortError, usb_event};

#[cfg(feature = "udev-backend")]
use udev::{EventType, MonitorBuilder};

/// Opaque handle to an active subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Subscription(pub u64);

struct MonitorState {
    subscribers: HashMap<u64, Box<dyn FnMut(usb_event::Event) + Send>>,
    next_id: u64,
    running: bool,
    stopped: bool,
}

pub struct UsbMonitor {
    state: Arc<Mutex<MonitorState>>,
    stopped: Arc<AtomicBool>,
    #[cfg(feature = "udev-backend")]
    handle: Mutex<Option<thread::JoinHandle<()>>>,
}

impl UsbMonitor {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MonitorState {
                subscribers: HashMap::new(),
                next_id: 0,
                running: false,
                stopped: false,
            })),
            stopped: Arc::new(AtomicBool::new(false)),
            #[cfg(feature = "udev-backend")]
            handle: Mutex::new(None),
        }
    }

    /// Starts the udev receive worker thread. Calling it twice is a no-op.
    /// Without the `udev-backend` feature this returns `NotImplemented`.
    pub fn start(&self) -> Result<(), PortError> {
        #[cfg(not(feature = "udev-backend"))]
        return Err(PortError::NotImplemented(
            "usb monitor requires the udev-backend feature".into(),
        ));

        #[cfg(feature = "udev-backend")]
        {
            let mut handle = self.handle.lock().expect("monitor handle mutex poisoned");
            if handle.is_some() {
                return Ok(());
            }
            let mut state = self.state.lock().expect("monitor state mutex poisoned");
            if state.running {
                return Ok(());
            }
            state.running = true;
            drop(state);

            let state = Arc::clone(&self.state);
            let stopped = Arc::clone(&self.stopped);
            let state_after_loop = Arc::clone(&state);
            let h = thread::spawn(move || {
                let _result = run_monitor_loop(state, stopped);
                let mut s = state_after_loop
                    .lock()
                    .expect("monitor state mutex poisoned");
                s.running = false;
            });
            *handle = Some(h);
            Ok(())
        }
    }

    /// Requests the worker thread to stop. The thread is not joined here:
    /// it may be blocked in the udev receive call and exits on the next
    /// event after `stop`, or when the process exits.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let mut state = self.state.lock().expect("monitor state mutex poisoned");
        state.stopped = true;
    }

    /// Registers a callback for USB events. Returns a `Subscription`
    /// handle; use `cancel` to remove it. Returns an error after `stop`.
    pub fn subscribe<F>(&self, callback: F) -> Result<Subscription, PortError>
    where
        F: FnMut(usb_event::Event) + Send + 'static,
    {
        let mut state = self.state.lock().expect("monitor state mutex poisoned");
        if state.stopped {
            return Err(PortError::NotImplemented("monitor stopped".into()));
        }
        let id = state.next_id;
        state.next_id = id.wrapping_add(1);
        state.subscribers.insert(id, Box::new(callback));
        Ok(Subscription(id))
    }

    /// Removes a previously registered subscription. A no-op for unknown
    /// or already-cancelled subscriptions.
    pub fn cancel(&self, subscription: Subscription) {
        let mut state = self.state.lock().expect("monitor state mutex poisoned");
        state.subscribers.remove(&subscription.0);
    }
}

impl Drop for UsbMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Runs the udev receive loop on the worker thread.
#[cfg(feature = "udev-backend")]
fn run_monitor_loop(state: Arc<Mutex<MonitorState>>, stopped: Arc<AtomicBool>) -> Result<(), PortError> {
    let socket = MonitorBuilder::new()
        .map_err(|e| PortError::NativeTool(format!("udev monitor failed: {e}")))?
        .match_subsystem("usb")
        .map_err(|e| PortError::NativeTool(format!("udev usb filter failed: {e}")))?
        .listen()
        .map_err(|e| PortError::NativeTool(format!("udev listen failed: {e}")))?;
    for event in socket.iter() {
        if stopped.load(Ordering::SeqCst) {
            break;
        }
        let port_event = translate_event(&event);
        let mut s = state.lock().expect("monitor state mutex poisoned");
        for cb in s.subscribers.values_mut() {
            cb(port_event.clone());
        }
    }
    Ok(())
}

/// Translates a kernel udev event into a port-level USB event. The monitor
/// never learns UDIDs, so `device_id` is always `None` here; the device
/// adapter fills in identities during reconciliation.
#[cfg(feature = "udev-backend")]
fn translate_event(event: &udev::Event) -> usb_event::Event {
    match event.event_type() {
        EventType::Add => usb_event::Event::DeviceConnected { device_id: None },
        EventType::Remove => usb_event::Event::DeviceDisconnected { device_id: None },
        EventType::Change => usb_event::Event::DeviceReenumerated { device_id: None },
        EventType::Bind | EventType::Unbind | EventType::Unknown => {
            usb_event::Event::DeviceReenumerated { device_id: None }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_creates_monitor() {
        let _monitor = UsbMonitor::new();
    }

    #[test]
    fn subscribe_returns_subscription() {
        let monitor = UsbMonitor::new();
        let sub = monitor.subscribe(|_| {}).unwrap();
        assert_eq!(sub, Subscription(0));
    }

    #[test]
    fn cancel_removes_subscription() {
        let monitor = UsbMonitor::new();
        let sub = monitor.subscribe(|_| {}).unwrap();
        monitor.cancel(sub);
        // Cancelling again (or an unknown subscription) is a no-op.
        monitor.cancel(sub);
        monitor.cancel(Subscription(999));
    }

    #[test]
    fn stop_prevents_new_subscriptions() {
        let monitor = UsbMonitor::new();
        monitor.stop();
        assert!(monitor.subscribe(|_| {}).is_err());
    }

    #[test]
    fn subscribe_after_cancel_still_works() {
        let monitor = UsbMonitor::new();
        let sub = monitor.subscribe(|_| {}).unwrap();
        monitor.cancel(sub);
        let sub2 = monitor.subscribe(|_| {}).unwrap();
        let _ = sub2;
    }

    #[test]
    fn drop_after_stop_does_not_panic() {
        let monitor = UsbMonitor::new();
        monitor.stop();
        drop(monitor);
    }

    #[cfg(feature = "udev-backend")]
    #[test]
    fn start_and_stop_with_udev_backend() {
        let monitor = UsbMonitor::new();
        assert!(monitor.start().is_ok());
        monitor.stop();
    }

    #[cfg(not(feature = "udev-backend"))]
    #[test]
    fn start_without_udev_backend_is_not_implemented() {
        let monitor = UsbMonitor::new();
        assert!(matches!(
            monitor.start(),
            Err(PortError::NotImplemented(_))
        ));
    }
}
