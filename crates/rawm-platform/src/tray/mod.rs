//! System tray integration.
//!
//! The tray is created on the daemon's main thread, which also owns the OS
//! message loop. On Windows it uses `Shell_NotifyIconW` and `TrackPopupMenuEx`
//! directly (matching `titan-control`) so icon masks, DPI scaling, left-click
//! activation, Explorer restarts (`TaskbarCreated`), and dynamic submenus work
//! reliably. On Linux it uses `ksni` (StatusNotifierItem).

use crate::error::Result;

/// A command produced by the tray menu or icon click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayCommand {
    /// Open or focus the settings window.
    Open,
    /// Quit the daemon.
    Exit,
    /// Toggle the auto-profile pause flag.
    TogglePause,
    /// Switch to a named profile.
    SwitchProfile(String),
    /// Switch to a DPI stage (0-based index).
    SwitchDpi(u8),
}

/// Snapshot rendered into the tray tooltip and context menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayState {
    /// Human-readable device label, or `"No device"`.
    pub device_label: String,
    /// Battery percentage when known.
    pub battery_percent: Option<u8>,
    /// Whether the device reports charging.
    pub charging: bool,
    /// Active polling rate in Hz, if known.
    pub polling_rate_hz: Option<u16>,
    /// Active X DPI, if known.
    pub dpi: Option<u16>,
    /// Short power/performance mode label (`"Office"`, `"LP"`, `"HP"`).
    pub power_mode_label: String,
    /// Active profile identifier, if any.
    pub active_profile_id: Option<String>,
    /// Display name of the active profile.
    pub active_profile_label: String,
    /// Available profiles as `(id, display_name)`.
    pub profiles: Vec<(String, String)>,
    /// Active DPI stages as `(stage_index, dpi_value)`.
    pub dpi_stages: Vec<(u8, u32)>,
    /// Currently active DPI stage index, if any.
    pub active_dpi_stage: Option<u8>,
    /// Whether auto-profiles are paused.
    pub paused: bool,
    /// Whether at least one device is connected.
    pub connected: bool,
}

impl TrayState {
    /// Formats the hover tooltip string.
    #[must_use]
    pub fn tooltip(&self) -> String {
        if !self.connected {
            return format!("OpenRawmHub · {}", self.device_label);
        }
        if let Some(pct) = self.battery_percent {
            let mut line = if self.charging {
                format!("{pct}%+")
            } else {
                format!("{pct}%")
            };
            if let Some(hz) = self.polling_rate_hz {
                line.push_str(&format!(" {hz}hz"));
            }
            if let Some(dpi) = self.dpi {
                line.push_str(&format!(" {dpi}dpi"));
            }
            if !self.power_mode_label.is_empty() {
                line.push(' ');
                line.push_str(&self.power_mode_label);
            }
            return line;
        }
        let mut parts = vec![self.device_label.clone()];
        if let Some(dpi) = self.dpi {
            parts.push(format!("{dpi}dpi"));
        }
        if let Some(hz) = self.polling_rate_hz {
            parts.push(format!("{hz}hz"));
        }
        if !self.active_profile_label.is_empty() {
            parts.push(self.active_profile_label.clone());
        }
        parts.join(" · ")
    }
}

/// The tray icon and its menu.
pub struct Tray {
    inner: platform::Inner,
    last_state: Option<TrayState>,
    last_add_attempt: Option<std::time::Instant>,
}

impl Tray {
    /// Creates the tray icon.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Tray`] when the platform refuses to create the
    /// icon.
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: platform::Inner::new()?,
            last_state: None,
            last_add_attempt: None,
        })
    }

    /// Returns `true` when the tray icon is registered with the OS shell.
    #[must_use]
    pub fn is_registered(&self) -> bool {
        self.inner.is_added()
    }

    /// Returns the last OS error if tray registration failed.
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        self.inner.last_error()
    }

    /// Updates the tray tooltip, icon indicator, and menu state when changed,
    /// or retries registration every 2 seconds if the shell was not ready yet.
    pub fn update(&mut self, state: &TrayState) {
        let needs_retry = !self.inner.is_added()
            && self
                .last_add_attempt
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2));
        if self.last_state.as_ref() == Some(state) && !needs_retry {
            return;
        }
        if !self.inner.is_added() {
            self.last_add_attempt = Some(std::time::Instant::now());
        }
        self.last_state = Some(state.clone());
        self.inner.update(state);
    }

    /// Returns the next menu command, if any.
    #[must_use]
    pub fn poll(&self) -> Option<TrayCommand> {
        self.inner.poll()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::collections::VecDeque;
    use std::ffi::c_void;
    use std::mem;
    use std::ptr;
    use std::sync::{Arc, Mutex};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    use super::{TrayCommand, TrayState};
    use crate::error::{Error, Result};

    const WM_TRAY: u32 = WM_USER + 42;
    const NIN_SELECT: u32 = WM_USER;
    const NIN_KEYSELECT: u32 = WM_USER + 1;
    const ICON_ID: u32 = 1;

    const CMD_OPEN: u32 = 1001;
    const CMD_PAUSE: u32 = 1002;
    const CMD_EXIT: u32 = 1003;
    const CMD_PROFILE_BASE: u32 = 2000;
    const CMD_DPI_BASE: u32 = 3000;

    struct Shared {
        state: TrayState,
        commands: VecDeque<TrayCommand>,
        taskbar_msg: u32,
        hicon: HICON,
        added: bool,
        last_error: Option<String>,
    }

    // SAFETY: `hicon` is only accessed on the daemon main thread inside `Inner`
    // and `tray_proc` (which runs on the same thread via `PeekMessageW`/`DispatchMessageW`).
    unsafe impl Send for Shared {}

    pub(super) struct Inner {
        hwnd: HWND,
        shared: Arc<Mutex<Shared>>,
        raw_ctx: *mut Mutex<Shared>,
    }

    impl Inner {
        pub(super) fn new() -> Result<Self> {
            let class_name = wide("OpenRawmHubTrayClass");
            let instance = unsafe { GetModuleHandleW(ptr::null()) };
            let taskbar_msg = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };

            let wnd_class = WNDCLASSEXW {
                cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(tray_proc),
                hInstance: instance,
                hIcon: build_icon(None, false),
                lpszClassName: class_name.as_ptr(),
                ..unsafe { mem::zeroed() }
            };
            unsafe {
                RegisterClassExW(&raw const wnd_class);
            }

            let hicon = build_icon(None, false);
            let shared = Arc::new(Mutex::new(Shared {
                state: TrayState {
                    device_label: "OpenRawmHub".to_owned(),
                    active_profile_label: "Default".to_owned(),
                    ..TrayState::default()
                },
                commands: VecDeque::new(),
                taskbar_msg,
                hicon,
                added: false,
                last_error: None,
            }));
            let raw_ctx = Arc::into_raw(Arc::clone(&shared)).cast_mut();

            // A message-only window does NOT receive broadcast `TaskbarCreated`
            // messages; a top-level zero-size popup window with `WS_EX_TOOLWINDOW` does.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                    class_name.as_ptr(),
                    wide("OpenRawmHubTray").as_ptr(),
                    WS_OVERLAPPED,
                    CW_USEDEFAULT,
                    0,
                    CW_USEDEFAULT,
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    instance,
                    raw_ctx.cast(),
                )
            };
            if hwnd.is_null() {
                // SAFETY: `raw_ctx` was created with `Arc::into_raw` above.
                unsafe {
                    drop(Arc::from_raw(raw_ctx));
                }
                if !hicon.is_null() {
                    unsafe {
                        DestroyIcon(hicon);
                    }
                }
                return Err(Error::Tray(format!(
                    "CreateWindowExW failed: {}",
                    std::io::Error::last_os_error()
                )));
            }

            let added = add_tray_icon(hwnd, hicon, "OpenRawmHub");
            if added {
                if let Ok(mut guard) = shared.lock() {
                    guard.added = true;
                    guard.last_error = None;
                }
            } else {
                let err = std::io::Error::last_os_error().to_string();
                log::warn!(
                    "Shell_NotifyIconW(NIM_ADD) failed ({err}); will retry on TaskbarCreated/update"
                );
                if let Ok(mut guard) = shared.lock() {
                    guard.last_error = Some(err);
                }
            }

            Ok(Self {
                hwnd,
                shared,
                raw_ctx,
            })
        }

        pub(super) fn is_added(&self) -> bool {
            self.shared.lock().is_ok_and(|g| g.added)
        }

        pub(super) fn last_error(&self) -> Option<String> {
            self.shared.lock().ok().and_then(|g| g.last_error.clone())
        }

        pub(super) fn update(&self, state: &TrayState) {
            let tooltip = state.tooltip();
            let mut old_icon: HICON = ptr::null_mut();
            let new_icon = build_icon(state.battery_percent, state.charging);
            let mut was_added = false;
            if let Ok(mut guard) = self.shared.lock() {
                guard.state = state.clone();
                was_added = guard.added;
                if !new_icon.is_null() {
                    old_icon = guard.hicon;
                    guard.hicon = new_icon;
                }
            }
            let ok = if was_added {
                modify_tray_icon(self.hwnd, new_icon, &tooltip)
            } else {
                add_tray_icon(self.hwnd, new_icon, &tooltip)
            };
            if ok {
                if let Ok(mut guard) = self.shared.lock() {
                    if !was_added {
                        log::info!("system tray icon registered");
                    }
                    guard.added = true;
                    guard.last_error = None;
                }
            } else {
                let err = std::io::Error::last_os_error().to_string();
                if let Ok(mut guard) = self.shared.lock() {
                    guard.last_error = Some(err);
                }
            }
            if !old_icon.is_null() {
                unsafe {
                    DestroyIcon(old_icon);
                }
            }
        }

        pub(super) fn poll(&self) -> Option<TrayCommand> {
            self.shared
                .lock()
                .ok()
                .and_then(|mut guard| guard.commands.pop_front())
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            unsafe {
                let mut nid: NOTIFYICONDATAW = mem::zeroed();
                nid.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = self.hwnd;
                nid.uID = ICON_ID;
                Shell_NotifyIconW(NIM_DELETE, &raw const nid);
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                DestroyWindow(self.hwnd);
                if let Ok(mut guard) = self.shared.lock()
                    && !guard.hicon.is_null()
                {
                    DestroyIcon(guard.hicon);
                    guard.hicon = ptr::null_mut();
                }
                drop(Arc::from_raw(self.raw_ctx));
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn copy_tip(dest: &mut [u16; 128], tip: &str) {
        let encoded = wide(tip);
        let len = (encoded.len().saturating_sub(1)).min(dest.len() - 1);
        dest[..len].copy_from_slice(&encoded[..len]);
        dest[len] = 0;
    }

    fn add_tray_icon(hwnd: HWND, hicon: HICON, tooltip: &str) -> bool {
        unsafe {
            let mut nid: NOTIFYICONDATAW = mem::zeroed();
            nid.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = ICON_ID;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = hicon;
            copy_tip(&mut nid.szTip, tooltip);
            Shell_NotifyIconW(NIM_ADD, &raw const nid) != 0
        }
    }

    fn modify_tray_icon(hwnd: HWND, hicon: HICON, tooltip: &str) -> bool {
        unsafe {
            let mut nid: NOTIFYICONDATAW = mem::zeroed();
            nid.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = ICON_ID;
            nid.uFlags = NIF_TIP | if hicon.is_null() { 0 } else { NIF_ICON };
            nid.hIcon = hicon;
            copy_tip(&mut nid.szTip, tooltip);
            if Shell_NotifyIconW(NIM_MODIFY, &raw const nid) == 0 {
                // Re-add in case Explorer restarted or startup raced the shell.
                return add_tray_icon(hwnd, hicon, tooltip);
            }
            true
        }
    }

    /// Builds a DPI-aware 32-bpp ARGB tray icon: a clean vertical battery icon
    /// when a wireless battery reading is available, or the embedded `OpenRawmHub`
    /// icon otherwise, with a valid 1-bpp AND mask.
    fn build_icon(battery: Option<u8>, charging: bool) -> HICON {
        unsafe {
            let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
            let mut bmi: BITMAPINFO = mem::zeroed();
            bmi.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = size;
            bmi.bmiHeader.biHeight = -size; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            let hdc = CreateCompatibleDC(ptr::null_mut());
            let mut bits: *mut c_void = ptr::null_mut();
            let color_bmp: HBITMAP = CreateDIBSection(
                hdc,
                &raw const bmi,
                DIB_RGB_COLORS,
                &raw mut bits,
                ptr::null_mut(),
                0,
            );
            if color_bmp.is_null() || bits.is_null() {
                if !hdc.is_null() {
                    DeleteDC(hdc);
                }
                return ptr::null_mut();
            }

            let pixel_count = (size * size) as usize;
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), pixel_count);
            if let Some(pct) = battery {
                draw_battery_icon(pixels, size, pct, charging);
            } else if let Some((src, sw, sh)) = crate::icon::app_icon_rgba() {
                let scaled = crate::icon::resize_rgba(&src, sw, sh, size as u32, size as u32);
                for (dst, px) in pixels.iter_mut().zip(scaled.as_chunks::<4>().0.iter()) {
                    *dst = (u32::from(px[3]) << 24)
                        | (u32::from(px[0]) << 16)
                        | (u32::from(px[1]) << 8)
                        | u32::from(px[2]);
                }
            } else {
                pixels.fill(0x00_00_00_00);
            }

            // 1-bpp AND mask, word-aligned rows (2-byte aligned).
            let stride = ((size + 15) / 16) * 2;
            let mut and_mask = vec![0u8; (stride * size) as usize];
            for y in 0..size {
                for x in 0..size {
                    let alpha = (pixels[(y * size + x) as usize] >> 24) & 0xFF;
                    if alpha == 0 {
                        let byte_idx = (y * stride + (x / 8)) as usize;
                        and_mask[byte_idx] |= 0x80 >> (x % 8);
                    }
                }
            }

            let mask_bmp: HBITMAP = CreateBitmap(size, size, 1, 1, and_mask.as_ptr().cast());
            let mut info: ICONINFO = mem::zeroed();
            info.fIcon = 1;
            info.hbmMask = mask_bmp;
            info.hbmColor = color_bmp;
            let hicon = CreateIconIndirect(&raw const info);

            if !mask_bmp.is_null() {
                DeleteObject(mask_bmp);
            }
            DeleteObject(color_bmp);
            if !hdc.is_null() {
                DeleteDC(hdc);
            }
            hicon
        }
    }

    /// Renders a crisp vertical battery icon with charge-level fill matching
    /// typical system battery tray indicators (`pct` 0..=100).
    fn draw_battery_icon(pixels: &mut [u32], size: i32, pct: u8, charging: bool) {
        pixels.fill(0x00_00_00_00);
        let pad_x = (size / 5).max(3);
        let x0 = pad_x;
        let x1 = (size - pad_x).max(x0 + 6);
        let cap_h = (size / 10).max(1);
        let y0 = cap_h + 1;
        let y1 = (size - 1).max(y0 + 6);
        let cap_w = ((x1 - x0) / 2).max(2);
        let cap_x0 = x0 + (x1 - x0 - cap_w) / 2;
        let cap_x1 = cap_x0 + cap_w;

        let cap_color = 0xFF_B4_BC_C8;
        let rim_color = 0xFF_8E_97_A4;
        let well_color = 0xFF_1B_1F_29;
        let fill_color = if pct <= 20 {
            0xFF_EF_44_44
        } else if pct <= 40 {
            0xFF_F5_9E_0B
        } else {
            0xFF_76_D9_3B
        };

        for y in 1..y0 {
            for x in cap_x0..cap_x1 {
                pixels[(y * size + x) as usize] = cap_color;
            }
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let border = x == x0 || x == x1 - 1 || y == y0 || y == y1 - 1;
                pixels[(y * size + x) as usize] = if border { rim_color } else { well_color };
            }
        }
        let inner_y0 = y0 + 1;
        let inner_y1 = y1 - 1;
        let inner_h = (inner_y1 - inner_y0).max(1);
        let filled_h = ((inner_h as u32 * u32::from(pct.min(100))) + 50) / 100;
        let fill_top = inner_y1 - (filled_h as i32).min(inner_h);
        for y in fill_top..inner_y1 {
            for x in (x0 + 1)..(x1 - 1) {
                pixels[(y * size + x) as usize] = fill_color;
            }
        }
        // Subtle `+` polarity indicator near the top of the battery well (or gold dot when charging).
        let mid_x = (x0 + x1) / 2;
        let plus_y = (inner_y0 + 2).min(inner_y1 - 2);
        let mark_color = if charging {
            0xFF_FF_EB_3B
        } else {
            0xFF_FF_FF_FF
        };
        for dx in -1..=1 {
            let px = mid_x + dx;
            if px > x0 && px < x1 - 1 {
                pixels[(plus_y * size + px) as usize] = mark_color;
            }
        }
        for dy in -1..=1 {
            let py = plus_y + dy;
            if py > y0 && py < y1 - 1 {
                pixels[(py * size + mid_x) as usize] = mark_color;
            }
        }
    }

    unsafe extern "system" fn tray_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Mutex<Shared>;
        if msg == WM_NCCREATE {
            let cs = unsafe { &*(lparam as *const CREATESTRUCTW) };
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        if ptr.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        let shared = unsafe { &*ptr };

        let taskbar_msg = shared.lock().map(|g| g.taskbar_msg).unwrap_or(0);
        if taskbar_msg != 0 && msg == taskbar_msg {
            if let Ok(g) = shared.lock() {
                add_tray_icon(hwnd, g.hicon, &g.state.tooltip());
            }
            return 0;
        }

        if msg == WM_TRAY {
            let event = (lparam as usize & 0xFFFF) as u32;
            match event {
                NIN_SELECT | NIN_KEYSELECT | WM_LBUTTONUP => {
                    if let Ok(mut g) = shared.lock() {
                        g.commands.push_back(TrayCommand::Open);
                    }
                    return 0;
                }
                WM_CONTEXTMENU | WM_RBUTTONUP => {
                    show_context_menu(hwnd, shared);
                    return 0;
                }
                _ => {}
            }
        }

        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn show_context_menu(hwnd: HWND, shared: &Mutex<Shared>) {
        let state = match shared.lock() {
            Ok(g) => g.state.clone(),
            Err(_) => return,
        };

        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }

            let battery = state
                .battery_percent
                .map(|p| format!(" · {p}%"))
                .unwrap_or_default();
            let header = format!("{}{}", state.device_label, battery);
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&header).as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

            // Profiles submenu
            let profiles_menu = CreatePopupMenu();
            if !profiles_menu.is_null() {
                if state.profiles.is_empty() {
                    AppendMenuW(
                        profiles_menu,
                        MF_STRING | MF_GRAYED,
                        0,
                        wide("(None)").as_ptr(),
                    );
                } else {
                    for (idx, (id, name)) in state.profiles.iter().enumerate() {
                        let checked = state.active_profile_id.as_deref() == Some(id.as_str());
                        let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
                        AppendMenuW(
                            profiles_menu,
                            flags,
                            (CMD_PROFILE_BASE as usize) + idx,
                            wide(name).as_ptr(),
                        );
                    }
                }
                AppendMenuW(
                    menu,
                    MF_POPUP,
                    profiles_menu as usize,
                    wide("Profiles").as_ptr(),
                );
            }

            // DPI stage submenu
            if !state.dpi_stages.is_empty() {
                let dpi_menu = CreatePopupMenu();
                if !dpi_menu.is_null() {
                    for (idx, (stage, dpi)) in state.dpi_stages.iter().enumerate() {
                        let checked = state.active_dpi_stage == Some(*stage);
                        let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
                        let label = format!("Stage {} · {} DPI", stage + 1, dpi);
                        AppendMenuW(
                            dpi_menu,
                            flags,
                            (CMD_DPI_BASE as usize) + idx,
                            wide(&label).as_ptr(),
                        );
                    }
                    AppendMenuW(menu, MF_POPUP, dpi_menu as usize, wide("DPI").as_ptr());
                }
            }

            let pause_flags = MF_STRING | if state.paused { MF_CHECKED } else { 0 };
            AppendMenuW(
                menu,
                pause_flags,
                CMD_PAUSE as usize,
                wide("Pause auto-profiles").as_ptr(),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_OPEN as usize, wide("Open").as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, wide("Exit").as_ptr());
            SetMenuDefaultItem(menu, CMD_OPEN, 0);

            let mut pt: POINT = mem::zeroed();
            GetCursorPos(&raw mut pt);
            SetForegroundWindow(hwnd);
            let chosen = TrackPopupMenuEx(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
                pt.x,
                pt.y,
                hwnd,
                ptr::null(),
            ) as u32;
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);

            if chosen != 0
                && let Ok(mut g) = shared.lock()
            {
                match chosen {
                    CMD_OPEN => g.commands.push_back(TrayCommand::Open),
                    CMD_PAUSE => g.commands.push_back(TrayCommand::TogglePause),
                    CMD_EXIT => g.commands.push_back(TrayCommand::Exit),
                    c if c >= CMD_DPI_BASE => {
                        let idx = (c - CMD_DPI_BASE) as usize;
                        if let Some((stage, _)) = state.dpi_stages.get(idx) {
                            g.commands.push_back(TrayCommand::SwitchDpi(*stage));
                        }
                    }
                    c if c >= CMD_PROFILE_BASE => {
                        let idx = (c - CMD_PROFILE_BASE) as usize;
                        if let Some((id, _)) = state.profiles.get(idx) {
                            g.commands.push_back(TrayCommand::SwitchProfile(id.clone()));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use ksni::blocking::TrayMethods;
    use ksni::{Icon, MenuItem, menu::CheckmarkItem, menu::StandardItem, menu::SubMenu};

    use super::{TrayCommand, TrayState};
    use crate::error::{Error, Result};

    struct LinuxTray {
        state: Arc<Mutex<TrayState>>,
        commands: Arc<Mutex<VecDeque<TrayCommand>>>,
    }

    impl ksni::Tray for LinuxTray {
        fn id(&self) -> String {
            "openrawmhub".to_owned()
        }

        fn title(&self) -> String {
            "OpenRawmHub".to_owned()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            if let Some((rgba, w, h)) = crate::icon::app_icon_rgba() {
                let mut data = Vec::with_capacity(rgba.len());
                for px in rgba.as_chunks::<4>().0 {
                    data.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
                }
                return vec![Icon {
                    width: w as i32,
                    height: h as i32,
                    data,
                }];
            }
            Vec::new()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            let title = self
                .state
                .lock()
                .map(|g| g.tooltip())
                .unwrap_or_else(|_| "OpenRawmHub".to_owned());
            ksni::ToolTip {
                title,
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            if let Ok(mut q) = self.commands.lock() {
                q.push_back(TrayCommand::Open);
            }
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let st = self.state.lock().map(|g| g.clone()).unwrap_or_default();
            let battery = st
                .battery_percent
                .map(|p| format!(" · {p}%"))
                .unwrap_or_default();
            let mut items: Vec<MenuItem<Self>> = vec![
                StandardItem {
                    label: format!("{}{}", st.device_label, battery),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
            ];

            if !st.profiles.is_empty() {
                let profile_items = st
                    .profiles
                    .iter()
                    .map(|(id, name)| {
                        let id_clone = id.clone();
                        let active = st.active_profile_id.as_deref() == Some(id.as_str());
                        CheckmarkItem {
                            label: name.clone(),
                            checked: active,
                            activate: Box::new(move |tray: &mut Self| {
                                if let Ok(mut q) = tray.commands.lock() {
                                    q.push_back(TrayCommand::SwitchProfile(id_clone.clone()));
                                }
                            }),
                            ..Default::default()
                        }
                        .into()
                    })
                    .collect();
                items.push(
                    SubMenu {
                        label: "Profiles".to_owned(),
                        submenu: profile_items,
                        ..Default::default()
                    }
                    .into(),
                );
            }

            if !st.dpi_stages.is_empty() {
                let dpi_items = st
                    .dpi_stages
                    .iter()
                    .map(|(stage, dpi)| {
                        let stage_val = *stage;
                        CheckmarkItem {
                            label: format!("Stage {} · {} DPI", stage + 1, dpi),
                            checked: st.active_dpi_stage == Some(stage_val),
                            activate: Box::new(move |tray: &mut Self| {
                                if let Ok(mut q) = tray.commands.lock() {
                                    q.push_back(TrayCommand::SwitchDpi(stage_val));
                                }
                            }),
                            ..Default::default()
                        }
                        .into()
                    })
                    .collect();
                items.push(
                    SubMenu {
                        label: "DPI".to_owned(),
                        submenu: dpi_items,
                        ..Default::default()
                    }
                    .into(),
                );
            }

            items.push(
                CheckmarkItem {
                    label: "Pause auto-profiles".to_owned(),
                    checked: st.paused,
                    activate: Box::new(|tray: &mut Self| {
                        if let Ok(mut q) = tray.commands.lock() {
                            q.push_back(TrayCommand::TogglePause);
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items.push(MenuItem::Separator);
            items.push(
                StandardItem {
                    label: "Open".to_owned(),
                    activate: Box::new(|tray: &mut Self| {
                        if let Ok(mut q) = tray.commands.lock() {
                            q.push_back(TrayCommand::Open);
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items.push(
                StandardItem {
                    label: "Exit".to_owned(),
                    activate: Box::new(|tray: &mut Self| {
                        if let Ok(mut q) = tray.commands.lock() {
                            q.push_back(TrayCommand::Exit);
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items
        }
    }

    pub(super) struct Inner {
        handle: ksni::blocking::Handle<LinuxTray>,
        state: Arc<Mutex<TrayState>>,
        commands: Arc<Mutex<VecDeque<TrayCommand>>>,
    }

    impl Inner {
        pub(super) fn new() -> Result<Self> {
            let state = Arc::new(Mutex::new(TrayState {
                device_label: "OpenRawmHub".to_owned(),
                active_profile_label: "Default".to_owned(),
                ..TrayState::default()
            }));
            let commands = Arc::new(Mutex::new(VecDeque::new()));
            let tray = LinuxTray {
                state: Arc::clone(&state),
                commands: Arc::clone(&commands),
            };
            let handle = tray
                .spawn()
                .map_err(|error| Error::Tray(error.to_string()))?;
            Ok(Self {
                handle,
                state,
                commands,
            })
        }

        pub(super) fn is_added(&self) -> bool {
            true
        }

        pub(super) fn last_error(&self) -> Option<String> {
            None
        }

        pub(super) fn update(&self, state: &TrayState) {
            if let Ok(mut g) = self.state.lock() {
                *g = state.clone();
            }
            self.handle.update(|_| {});
        }

        pub(super) fn poll(&self) -> Option<TrayCommand> {
            self.commands.lock().ok().and_then(|mut q| q.pop_front())
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    use super::{TrayCommand, TrayState};
    use crate::error::{Error, Result};

    const ICON_SIZE: u32 = 16;

    pub(super) struct Inner {
        tray: TrayIcon,
        open_id: MenuId,
        pause_id: MenuId,
        exit_id: MenuId,
    }

    impl Inner {
        pub(super) fn new() -> Result<Self> {
            let menu = Menu::new();
            let open = MenuItem::new("Open", true, None);
            let pause = MenuItem::new("Pause auto-profiles", true, None);
            let separator = PredefinedMenuItem::separator();
            let exit = MenuItem::new("Exit", true, None);
            menu.append(&open)
                .map_err(|error| Error::Tray(error.to_string()))?;
            menu.append(&pause)
                .map_err(|error| Error::Tray(error.to_string()))?;
            menu.append(&separator)
                .map_err(|error| Error::Tray(error.to_string()))?;
            menu.append(&exit)
                .map_err(|error| Error::Tray(error.to_string()))?;

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("OpenRawmHub")
                .with_icon(build_icon()?)
                .build()
                .map_err(|error| Error::Tray(error.to_string()))?;

            Ok(Self {
                tray,
                open_id: open.id().clone(),
                pause_id: pause.id().clone(),
                exit_id: exit.id().clone(),
            })
        }

        pub(super) fn is_added(&self) -> bool {
            true
        }

        pub(super) fn last_error(&self) -> Option<String> {
            None
        }

        pub(super) fn update(&self, state: &TrayState) {
            let _ = self.tray.set_tooltip(Some(state.tooltip()));
        }

        pub(super) fn poll(&self) -> Option<TrayCommand> {
            let event = MenuEvent::receiver().try_recv().ok()?;
            if event.id == self.open_id {
                Some(TrayCommand::Open)
            } else if event.id == self.pause_id {
                Some(TrayCommand::TogglePause)
            } else if event.id == self.exit_id {
                Some(TrayCommand::Exit)
            } else {
                None
            }
        }
    }

    fn build_icon() -> Result<Icon> {
        if let Some((rgba, w, h)) = crate::icon::app_icon_rgba() {
            return Icon::from_rgba(rgba, w, h).map_err(|error| Error::Tray(error.to_string()));
        }
        let mut rgba = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let index = ((y * ICON_SIZE + x) * 4) as usize;
                let inside = (2..ICON_SIZE - 2).contains(&x) && (2..ICON_SIZE - 2).contains(&y);
                if inside {
                    rgba[index] = 0x1E;
                    rgba[index + 1] = 0x90;
                    rgba[index + 2] = 0xFF;
                    rgba[index + 3] = 0xFF;
                }
            }
        }
        Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE).map_err(|error| Error::Tray(error.to_string()))
    }
}
