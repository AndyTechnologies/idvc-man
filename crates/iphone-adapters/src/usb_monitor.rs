//! USB event monitor backed by udev netlink.
//!
//! Translates kernel udev add/remove/change events for the USB subsystem
//! into port-level `usb_event::Event`s. The monitor never sees or emits
//! UDIDs; identification happens later in the device adapter.
//!
//! Lifecycle contract:
//!
//!   new → start → subscribe → receive events → cancel → stop → Drop
//!
//! `start` spawns the udev receive worker thread. `stop` requests shutdown
//! and waits for the worker to finish (join), never leaving an orphaned
//! thread behind. `Drop` requests stop and joins.
//!
//! The receive worker polls the udev socket fd plus a self-pipe wake-up fd,
//! so `stop` can interrupt a blocking wait without waiting for another USB
//! event. Callbacks are invoked outside the subscribers mutex (they are
//! snapshotted under the lock, then the lock is released before invoking).
//!
//! The udev-backed code is feature-gated behind `udev-backend`; without
//! it `start()` returns `NotImplemented`.

#[cfg(feature = "udev-backend")]
use libc::{
    POLLERR, POLLHUP, POLLIN, POLLNVAL, close as libc_close, pipe as libc_pipe, poll, pollfd,
};
use std::collections::HashMap;
#[cfg(feature = "udev-backend")]
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use iphone_application::ports::{PortError, UsbEventPort, usb_event};

/// Tipo de callback de suscriptor de eventos USB.
type UsbEventCallback = Arc<Mutex<Box<dyn FnMut(usb_event::Event) + Send>>>;

/// Opaque handle to an active subscription. Use `monitor.cancel(sub)` to
/// remove it; dropping the monitor cancels all subscriptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Subscription(pub u64);

/// A self-pipe used to interrupt the udev poll() from `stop()`.
#[cfg(feature = "udev-backend")]
struct WakePipe {
    read_fd: std::os::fd::RawFd,
    write_fd: std::os::fd::RawFd,
}

#[cfg(feature = "udev-backend")]
impl WakePipe {
    fn new() -> Result<Self, PortError> {
        let mut fds = [-1i32, -1i32];
        unsafe {
            if libc_pipe(fds.as_mut_ptr()) != 0 {
                return Err(PortError::NativeTool("cannot create wake-up pipe".into()));
            }
        }
        // Close-on-exec: file descriptors must not leak into child processes.
        let set_cloexec = |fd: i32| -> Result<(), PortError> {
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFD, 0) };
            if flags < 0 {
                return Err(PortError::NativeTool(format!("fcntl F_GETFD failed: {fd}")));
            }
            if unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
                return Err(PortError::NativeTool(format!("fcntl F_SETFD failed: {fd}")));
            }
            Ok(())
        };
        set_cloexec(fds[0])?;
        set_cloexec(fds[1])?;
        Ok(Self {
            read_fd: fds[0],
            write_fd: fds[1],
        })
    }

    /// Best-effort wake-up: ignores write errors (pipe may be closed).
    fn wake(&self) {
        let _ =
            unsafe { libc::write(self.write_fd, &[0u8] as *const u8 as *const libc::c_void, 1) };
    }
}

#[cfg(feature = "udev-backend")]
impl Drop for WakePipe {
    fn drop(&mut self) {
        if self.read_fd >= 0 {
            let _ = unsafe { libc_close(self.read_fd) };
        }
        if self.write_fd >= 0 {
            let _ = unsafe { libc_close(self.write_fd) };
        }
    }
}

/// Shared monitor internals, referenced by both the public handle and the
/// worker thread.
#[cfg(feature = "udev-backend")]
struct UsbMonitorInner {
    state: Arc<Mutex<MonitorState>>,
    stopped: Arc<AtomicBool>,
    handle: Mutex<Option<thread::JoinHandle<()>>>,
    wake: WakePipe,
}

/// A subscriber callback, boxed and wrapped for interior mutability and
/// sharing across the monitor's subscribers map.
type Subscriber = Arc<Mutex<Box<dyn FnMut(usb_event::Event) + Send>>>;

struct MonitorState {
    subscribers: HashMap<u64, Subscriber>,
    next_id: u64,
    running: bool,
    stopped: bool,
}

pub struct UsbMonitor {
    #[cfg(feature = "udev-backend")]
    inner: Option<Arc<UsbMonitorInner>>,
    #[cfg(not(feature = "udev-backend"))]
    _private: (),
}

impl UsbMonitor {
    pub fn new() -> Self {
        #[cfg(feature = "udev-backend")]
        {
            let inner = Arc::new(UsbMonitorInner {
                state: Arc::new(Mutex::new(MonitorState {
                    subscribers: HashMap::new(),
                    next_id: 0,
                    running: false,
                    stopped: false,
                })),
                stopped: Arc::new(AtomicBool::new(false)),
                handle: Mutex::new(None),
                wake: WakePipe::new().expect("wake-up pipe creation failed"),
            });
            Self { inner: Some(inner) }
        }
        #[cfg(not(feature = "udev-backend"))]
        {
            Self { _private: () }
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
            let inner = self.inner.as_ref().expect("monitor inner missing");
            let handle = inner.handle.lock().expect("monitor handle mutex poisoned");
            if handle.is_some() {
                return Ok(());
            }
            let mut state = inner.state.lock().expect("monitor state mutex poisoned");
            if state.running {
                return Ok(());
            }
            state.running = true;
            state.stopped = false;
            drop(state);
            drop(handle);

            let inner_clone = Arc::clone(inner);
            let h = thread::spawn(move || {
                let _result = run_monitor_loop(
                    Arc::clone(&inner_clone.state),
                    Arc::clone(&inner_clone.stopped),
                    inner_clone.wake.read_fd,
                );
                let mut s = inner_clone
                    .state
                    .lock()
                    .expect("monitor state mutex poisoned");
                s.running = false;
            });
            let mut handle = inner.handle.lock().expect("monitor handle mutex poisoned");
            *handle = Some(h);
            Ok(())
        }
    }

    /// Requests the worker thread to stop and waits for it to finish
    /// (join). Never leaves an orphaned thread behind.
    pub fn stop(&self) {
        #[cfg(feature = "udev-backend")]
        {
            let inner = self.inner.as_ref().expect("monitor inner missing");
            inner.stopped.store(true, Ordering::SeqCst);
            inner.wake.wake();
            let mut handle = inner.handle.lock().expect("monitor handle mutex poisoned");
            if let Some(h) = handle.take() {
                let _ = h.join();
            }
            let mut state = inner.state.lock().expect("monitor state mutex poisoned");
            state.stopped = true;
            state.running = false;
        }
        #[cfg(not(feature = "udev-backend"))]
        {
            let _ = self;
        }
    }

    /// Registers a callback for USB events. Returns a `Subscription`
    /// handle; use `cancel` (or drop the monitor) to remove it.
    /// Returns an error after `stop`.
    pub fn subscribe<F>(&self, callback: F) -> Result<Subscription, PortError>
    where
        F: FnMut(usb_event::Event) + Send + 'static,
    {
        #[cfg(feature = "udev-backend")]
        {
            let inner = self.inner.as_ref().expect("monitor inner missing");
            let mut state = inner.state.lock().expect("monitor state mutex poisoned");
            if state.stopped {
                return Err(PortError::NotImplemented("monitor stopped".into()));
            }
            let id = state.next_id;
            state.next_id = id.wrapping_add(1);
            state
                .subscribers
                .insert(id, Arc::new(Mutex::new(Box::new(callback))));
            Ok(Subscription(id))
        }
        #[cfg(not(feature = "udev-backend"))]
        {
            let _ = callback;
            Err(PortError::NotImplemented(
                "usb monitor requires the udev-backend feature".into(),
            ))
        }
    }

    /// Removes a previously registered subscription. A no-op for unknown
    /// or already-cancelled subscriptions.
    pub fn cancel(&self, subscription: Subscription) {
        #[cfg(feature = "udev-backend")]
        {
            let inner = self.inner.as_ref().expect("monitor inner missing");
            let mut state = inner.state.lock().expect("monitor state mutex poisoned");
            state.subscribers.remove(&subscription.0);
        }
        #[cfg(not(feature = "udev-backend"))]
        {
            let _ = subscription;
        }
    }
}

impl Drop for UsbMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(feature = "udev-backend")]
impl UsbEventPort for UsbMonitor {
    fn subscribe<F>(&self, callback: F) -> Result<(), PortError>
    where
        F: FnMut(usb_event::Event) + Send + 'static,
    {
        let inner = self.inner.as_ref().expect("monitor inner missing");
        let mut state = inner.state.lock().expect("monitor state mutex poisoned");
        if state.stopped {
            return Err(PortError::NotImplemented("monitor stopped".into()));
        }
        let id = state.next_id;
        state.next_id = id.wrapping_add(1);
        state.subscribers.insert(
            id,
            Arc::new(Mutex::new(
                Box::new(callback) as Box<dyn FnMut(usb_event::Event) + Send>
            )),
        );
        Ok(())
    }
}

/// Runs the udev receive loop on the worker thread.
///
/// Polls the udev socket fd plus the wake-up pipe read fd. `stop` writes
/// to the pipe, interrupting the poll so the worker can exit promptly
/// without waiting for another USB event.
#[cfg(feature = "udev-backend")]
fn run_monitor_loop(
    state: Arc<Mutex<MonitorState>>,
    stopped: Arc<AtomicBool>,
    wake_read_fd: std::os::fd::RawFd,
) -> Result<(), PortError> {
    let socket = udev::MonitorBuilder::new()
        .map_err(|e| PortError::NativeTool(format!("udev monitor failed: {e}")))?
        .match_subsystem("usb")
        .map_err(|e| PortError::NativeTool(format!("udev usb filter failed: {e}")))?
        .listen()
        .map_err(|e| PortError::NativeTool(format!("udev listen failed: {e}")))?;
    let udev_fd = socket.as_raw_fd();

    loop {
        if stopped.load(Ordering::SeqCst) {
            break;
        }
        let mut fds = [
            pollfd {
                fd: udev_fd,
                events: POLLIN,
                revents: 0,
            },
            pollfd {
                fd: wake_read_fd,
                events: POLLIN,
                revents: 0,
            },
        ];
        let rc = unsafe {
            poll(
                fds.as_mut_ptr(),
                fds.len() as u64,
                500, // 500 ms poll interval; allows stopped checks
            )
        };
        if rc < 0 {
            // errno may be EINTR: retry rather than failing the worker.
            let errno = unsafe { *libc::__errno_location() };
            if errno == libc::EINTR {
                continue;
            }
            return Err(PortError::NativeTool(format!(
                "udev poll failed: errno {errno}"
            )));
        }
        if rc == 0 {
            continue; // timeout: re-check stopped flag
        }
        if fds[1].revents & POLLIN != 0 {
            // Wake-up pipe was written: stop was requested.
            break;
        }
        if fds[0].revents & POLLIN == 0 {
            // Error or hangup on the udev fd: stop the worker so the
            // caller can retry via the subscription lifecycle.
            if fds[0].revents & (POLLERR | POLLHUP | POLLNVAL) != 0 {
                return Err(PortError::NativeTool(format!(
                    "udev socket fd error: revents={:?}",
                    fds[0].revents
                )));
            }
            continue;
        }
        // Drain all pending udev events without blocking.
        for event in socket.iter() {
            if stopped.load(Ordering::SeqCst) {
                break;
            }
            let port_event = translate_event(&event);
            // Snapshot callbacks under the mutex, release it, then invoke
            // callbacks outside the lock so a callback cannot deadlock the
            // monitor (e.g. by subscribing or cancelling).
            let cbs: Vec<UsbEventCallback> = {
                let s = state.lock().expect("monitor state mutex poisoned");
                s.subscribers.values().cloned().collect()
            };
            for cb_arc in cbs {
                let mut cb = cb_arc.lock().expect("callback mutex poisoned");
                cb(port_event.clone());
            }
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
        udev::EventType::Add => usb_event::Event::DeviceConnected { device_id: None },
        udev::EventType::Remove => usb_event::Event::DeviceDisconnected { device_id: None },
        udev::EventType::Change => usb_event::Event::DeviceReenumerated { device_id: None },
        udev::EventType::Bind | udev::EventType::Unbind | udev::EventType::Unknown => {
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

    #[test]
    fn start_stop_drop_no_orphan() {
        let monitor = UsbMonitor::new();
        assert!(monitor.start().is_ok());
        monitor.stop();
        drop(monitor);
        // Reaching here means the worker was joined successfully.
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
        assert!(matches!(monitor.start(), Err(PortError::NotImplemented(_))));
    }
}
