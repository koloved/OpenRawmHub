//! Native USB hot-plug notifications.
//!
//! The daemon must never poll `hidapi` for device presence: polling a 2.4G
//! receiver wakes a sleeping wireless mouse. Each platform therefore uses its
//! own notification source:
//!
//! | Platform | Mechanism |
//! |---|---|
//! | Windows | `RegisterDeviceNotificationW` on a message-only window |
//! | Linux | netlink `NETLINK_KOBJECT_UEVENT` |
//! | macOS | 2 s enumeration diff (documented fallback, see below) |
//!
//! The macOS fallback exists because `IOHIDManager` bindings are not part of
//! v1; it is the only place in the codebase that enumerates on a timer, and it
//! is disabled entirely when no auto-profile rules are active.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::transport::HidDeviceInfo;

/// A device arrival or removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotplugEvent {
    /// A device was attached.
    Arrived(HidDeviceInfo),
    /// A device was detached.
    Removed(HidDeviceInfo),
}

impl HotplugEvent {
    /// Returns the device descriptor carried by the event.
    #[must_use]
    pub fn info(&self) -> &HidDeviceInfo {
        match self {
            Self::Arrived(info) | Self::Removed(info) => info,
        }
    }

    /// Returns `true` for an arrival.
    #[must_use]
    pub const fn is_arrival(&self) -> bool {
        matches!(self, Self::Arrived(_))
    }
}

/// A background hot-plug listener.
pub struct HotplugWatcher {
    rx: Receiver<HotplugEvent>,
    _thread: JoinHandle<()>,
}

impl HotplugWatcher {
    /// Starts the platform listener.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hotplug`] when the listener thread cannot be created.
    pub fn spawn() -> Result<Self> {
        let (tx, rx) = channel();
        let thread = platform::spawn(tx)?;
        Ok(Self {
            rx,
            _thread: thread,
        })
    }

    /// Returns the next event without blocking.
    #[must_use]
    pub fn try_recv(&self) -> Option<HotplugEvent> {
        self.rx.try_recv().ok()
    }

    /// Waits up to `timeout` for the next event.
    #[must_use]
    pub fn recv_timeout(&self, timeout: Duration) -> Option<HotplugEvent> {
        self.rx.recv_timeout(timeout).ok()
    }
}

fn spawn_thread(
    name: &str,
    body: impl FnOnce(Sender<HotplugEvent>) + Send + 'static,
    tx: Sender<HotplugEvent>,
) -> Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || body(tx))
        .map_err(|error| Error::Hotplug(error.to_string()))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::collections::HashMap;
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;

    use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_DEVICEINTERFACE,
        DEV_BROADCAST_DEVICEINTERFACE_W, DEV_BROADCAST_HDR, DEVICE_NOTIFY_WINDOW_HANDLE,
        DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, RegisterClassW,
        RegisterDeviceNotificationW, TranslateMessage, UnregisterDeviceNotification,
        WM_DEVICECHANGE, WNDCLASSW,
    };
    use windows_sys::core::GUID;

    use super::{HotplugEvent, spawn_thread};
    use crate::backend::HidApiTransport;
    use crate::error::{Error, Result};
    use crate::transport::{HidDeviceInfo, HidTransport};

    /// `GUID_DEVINTERFACE_HID`.
    const GUID_DEVINTERFACE_HID: GUID = GUID {
        data1: 0x4D1E_55B2,
        data2: 0xF16F,
        data3: 0x11CF,
        data4: [0x88, 0xCB, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30],
    };

    const CLASS_NAME: &[u16] = &[
        b'R' as u16,
        b'a' as u16,
        b'w' as u16,
        b'm' as u16,
        b'H' as u16,
        b'o' as u16,
        b't' as u16,
        b'p' as u16,
        b'l' as u16,
        b'u' as u16,
        b'g' as u16,
        0,
    ];

    /// Sender shared with the window procedure.
    static EVENT_SENDER: std::sync::OnceLock<std::sync::Mutex<Option<Sender<HotplugEvent>>>> =
        std::sync::OnceLock::new();

    pub(super) fn spawn(tx: Sender<HotplugEvent>) -> Result<JoinHandle<()>> {
        spawn_thread("rawm-hotplug", run, tx)
    }

    fn run(tx: Sender<HotplugEvent>) {
        if let Err(error) = run_inner(tx) {
            log::warn!("hot-plug listener stopped: {error}");
        }
    }

    fn run_inner(tx: Sender<HotplugEvent>) -> Result<()> {
        let sender = EVENT_SENDER.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(mut guard) = sender.lock() {
            *guard = Some(tx);
        }

        // SAFETY: the window class and the message-only window are created and
        // destroyed on this thread, and the window procedure only touches the
        // static sender above.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(std::ptr::null());
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = instance;
            class.lpszClassName = CLASS_NAME.as_ptr();
            RegisterClassW(&class);

            let window: HWND = CreateWindowExW(
                0,
                CLASS_NAME.as_ptr(),
                CLASS_NAME.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if window.is_null() {
                return Err(Error::Hotplug("CreateWindowExW failed".to_owned()));
            }

            let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = std::mem::zeroed();
            filter.dbcc_size = std::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
            filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
            filter.dbcc_classguid = GUID_DEVINTERFACE_HID;
            let notification = RegisterDeviceNotificationW(
                window,
                (&raw const filter).cast(),
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            if notification.is_null() {
                return Err(Error::Hotplug(
                    "RegisterDeviceNotificationW failed".to_owned(),
                ));
            }

            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }

            UnregisterDeviceNotification(notification);
        }
        Ok(())
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_DEVICECHANGE {
            let arrived = match wparam as u32 {
                DBT_DEVICEARRIVAL => Some(true),
                DBT_DEVICEREMOVECOMPLETE => Some(false),
                _ => None,
            };
            if let Some(arrived) = arrived {
                // SAFETY: `lparam` points to a `DEV_BROADCAST_HDR` whose
                // `dbch_devicetype` tells us which concrete structure follows.
                unsafe {
                    let header = lparam as *const DEV_BROADCAST_HDR;
                    if !header.is_null() && (*header).dbch_devicetype == DBT_DEVTYP_DEVICEINTERFACE
                    {
                        let interface = lparam as *const DEV_BROADCAST_DEVICEINTERFACE_W;
                        let name = (*interface).dbcc_name.as_ptr();
                        let mut len = 0usize;
                        while *name.add(len) != 0 {
                            len += 1;
                        }
                        let slice = std::slice::from_raw_parts(name, len);
                        let path = String::from_utf16_lossy(slice);
                        dispatch(arrived, path);
                    }
                }
            }
        }
        // SAFETY: forwarding to the default handler is always valid.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(
                window, message, wparam, lparam,
            )
        }
    }

    fn dispatch(arrived: bool, path: String) {
        let Some(sender) = EVENT_SENDER.get() else {
            return;
        };
        let Ok(guard) = sender.lock() else {
            return;
        };
        let Some(tx) = guard.as_ref() else {
            return;
        };
        let mut transport = match HidApiTransport::new() {
            Ok(transport) => transport,
            Err(error) => {
                log::warn!("hot-plug enumeration failed: {error}");
                return;
            }
        };
        let devices = transport.enumerate().unwrap_or_default();
        let matched = devices
            .iter()
            .find(|info| info.path.eq_ignore_ascii_case(&path))
            .cloned();
        let event = match (arrived, matched) {
            (true, Some(info)) => HotplugEvent::Arrived(info),
            (false, Some(info)) => HotplugEvent::Removed(info),
            (false, None) => HotplugEvent::Removed(HidDeviceInfo {
                path,
                vendor_id: 0,
                product_id: 0,
                serial: None,
                manufacturer: None,
                product: None,
                interface_number: -1,
                usage_page: 0,
                usage: 0,
            }),
            (true, None) => return,
        };
        let _ = tx.send(event);
    }

    /// Keeps the unused-import warning away on non-Windows builds.
    #[allow(dead_code)]
    fn _unused(_: HashMap<u8, u8>) {}
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod platform {
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;

    use super::{HotplugEvent, spawn_thread};
    use crate::backend::HidApiTransport;
    use crate::error::{Error, Result};
    use crate::transport::HidTransport;

    pub(super) fn spawn(tx: Sender<HotplugEvent>) -> Result<JoinHandle<()>> {
        spawn_thread("rawm-hotplug", run, tx)
    }

    fn run(tx: Sender<HotplugEvent>) {
        if let Err(error) = run_inner(tx) {
            log::warn!("hot-plug listener stopped: {error}");
        }
    }

    fn run_inner(tx: Sender<HotplugEvent>) -> Result<()> {
        // SAFETY: the socket is created, bound and read on this thread only.
        unsafe {
            let fd = libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                libc::NETLINK_KOBJECT_UEVENT,
            );
            if fd < 0 {
                return Err(Error::Hotplug("netlink socket failed".to_owned()));
            }
            let mut address: libc::sockaddr_nl = std::mem::zeroed();
            address.nl_family = libc::AF_NETLINK as u16;
            address.nl_pid = std::process::id();
            address.nl_groups = 1;
            let bind_result = libc::bind(
                fd,
                (&raw const address).cast(),
                std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            );
            if bind_result < 0 {
                libc::close(fd);
                return Err(Error::Hotplug("netlink bind failed".to_owned()));
            }

            let mut buffer = [0u8; 4096];
            loop {
                let read = libc::recv(fd, buffer.as_mut_ptr().cast(), buffer.len(), 0);
                if read <= 0 {
                    continue;
                }
                let message = String::from_utf8_lossy(&buffer[..read as usize]).into_owned();
                if let Some(event) = translate(&message) {
                    let _ = tx.send(event);
                }
            }
        }
    }

    fn translate(message: &str) -> Option<HotplugEvent> {
        let arrived = message.starts_with("add@") || message.contains("\nACTION=add");
        let removed = message.starts_with("remove@") || message.contains("\nACTION=remove");
        if !arrived && !removed {
            return None;
        }
        let device = message
            .lines()
            .find_map(|line| line.strip_prefix("DEVNAME="))?;
        if !device.starts_with("hidraw") {
            return None;
        }
        let path = format!("/dev/{device}");
        let mut transport = HidApiTransport::new().ok()?;
        let devices = transport.enumerate().ok()?;
        let info = devices.into_iter().find(|info| info.path == path)?;
        Some(if arrived {
            HotplugEvent::Arrived(info)
        } else {
            HotplugEvent::Removed(info)
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use std::collections::HashMap;
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use super::{HotplugEvent, spawn_thread};
    use crate::backend::HidApiTransport;
    use crate::error::Result;
    use crate::transport::{HidDeviceInfo, HidTransport};

    /// Enumeration interval of the documented macOS fallback.
    const INTERVAL: Duration = Duration::from_secs(2);

    pub(super) fn spawn(tx: Sender<HotplugEvent>) -> Result<JoinHandle<()>> {
        spawn_thread("rawm-hotplug", run, tx)
    }

    fn run(tx: Sender<HotplugEvent>) {
        let Ok(mut transport) = HidApiTransport::new() else {
            return;
        };
        let mut known: HashMap<String, HidDeviceInfo> = HashMap::new();
        loop {
            std::thread::sleep(INTERVAL);
            let Ok(devices) = transport.enumerate() else {
                continue;
            };
            let current: HashMap<String, HidDeviceInfo> = devices
                .into_iter()
                .map(|info| (info.path.clone(), info))
                .collect();
            for (path, info) in &current {
                if !known.contains_key(path) {
                    let _ = tx.send(HotplugEvent::Arrived(info.clone()));
                }
            }
            for (path, info) in &known {
                if !current.contains_key(path) {
                    let _ = tx.send(HotplugEvent::Removed(info.clone()));
                }
            }
            known = current;
        }
    }
}
