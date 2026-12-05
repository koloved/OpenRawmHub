//! Event-driven window and process watchers.
//!
//! | Platform | Focus source | Process source |
//! |---|---|---|
//! | Windows | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` | `RegisterWaitForSingleObject` on the tracked process |
//! | Linux | not available in v1 (no compositor IPC yet) | `/proc` scan, 2 s, only while rules exist |
//! | macOS | not available in v1 | not available in v1 |
//!
//! The watcher is only started when at least one auto-profile rule is enabled;
//! the daemon stops it as soon as the rule list becomes empty.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use rawm_profiles::AppIdentity;

use crate::error::{Error, Result};

/// An event produced by the watcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    /// The focused window changed.
    FocusChanged(Option<AppIdentity>),
    /// A tracked process started.
    ProcessStarted(AppIdentity),
    /// A tracked process exited.
    ProcessExited(AppIdentity),
}

/// A background watcher.
pub struct Watcher {
    rx: Receiver<WatchEvent>,
    _thread: JoinHandle<()>,
}

impl Watcher {
    /// Starts the platform watcher.
    ///
    /// `watched_exes` lists executable names/stems targeted by enabled
    /// `WhileProcessRunning` rules so startup process matching and exit waits
    /// only track relevant processes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Watcher`] when the watcher thread cannot be created and
    /// [`Error::Unsupported`] when the platform has no watcher.
    pub fn spawn(watched_exes: Vec<String>) -> Result<Self> {
        let (tx, rx) = channel();
        let thread = platform::spawn(tx, watched_exes)?;
        Ok(Self {
            rx,
            _thread: thread,
        })
    }

    /// Returns the next event without blocking.
    #[must_use]
    pub fn try_recv(&self) -> Option<WatchEvent> {
        self.rx.try_recv().ok()
    }

    /// Waits up to `timeout` for the next event.
    #[must_use]
    pub fn recv_timeout(&self, timeout: Duration) -> Option<WatchEvent> {
        self.rx.recv_timeout(timeout).ok()
    }
}

// The macOS fallback returns `Unsupported` without spawning, so the helper is
// unused there.
#[allow(dead_code)]
fn spawn_thread(
    name: &str,
    body: impl FnOnce(Sender<WatchEvent>) + Send + 'static,
    tx: Sender<WatchEvent>,
) -> Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || body(tx))
        .map_err(|error| Error::Watcher(error.to_string()))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use rawm_profiles::AppIdentity;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
    use windows_sys::Win32::System::ProcessStatus::EnumProcesses;
    use windows_sys::Win32::System::Threading::{
        GetCurrentThreadId, GetExitCodeProcess, INFINITE, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
        RegisterWaitForSingleObject, WT_EXECUTEONLYONCE,
    };
    use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW,
        GetWindowThreadProcessId, MSG, PostThreadMessageW, TranslateMessage, WINEVENT_OUTOFCONTEXT,
        WM_QUIT,
    };

    use super::{WatchEvent, spawn_thread};
    use crate::error::Result;

    static EVENT_SENDER: OnceLock<Mutex<Option<Sender<WatchEvent>>>> = OnceLock::new();
    static TRACKED_PIDS: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    static WATCHED_EXES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    static GENERATION: AtomicU64 = AtomicU64::new(1);

    fn normalize_stem(raw: &str) -> String {
        let file = raw
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(raw)
            .to_ascii_lowercase();
        file.strip_suffix(".exe").unwrap_or(&file).to_owned()
    }

    fn matches_watched(identity: &AppIdentity) -> bool {
        let stem = normalize_stem(&identity.exe);
        if stem.is_empty() {
            return false;
        }
        WATCHED_EXES
            .get()
            .and_then(|m| m.lock().ok())
            .is_some_and(|list| list.iter().any(|item| item == &stem))
    }

    pub(super) fn spawn(
        tx: Sender<WatchEvent>,
        watched_exes: Vec<String>,
    ) -> Result<JoinHandle<()>> {
        GENERATION.fetch_add(1, Ordering::Relaxed);
        if let Some(pids) = TRACKED_PIDS.get()
            && let Ok(mut guard) = pids.lock()
        {
            guard.clear();
        }
        let normalized: Vec<String> = watched_exes
            .into_iter()
            .map(|e| normalize_stem(&e))
            .filter(|e| !e.is_empty())
            .collect();
        let store = WATCHED_EXES.get_or_init(|| Mutex::new(Vec::new()));
        if let Ok(mut guard) = store.lock() {
            *guard = normalized;
        }
        spawn_thread("rawm-watcher", run, tx)
    }

    fn run(tx: Sender<WatchEvent>) {
        let sender = EVENT_SENDER.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = sender.lock() {
            *guard = Some(tx.clone());
        }
        let epoch = GENERATION.load(Ordering::Relaxed);

        // One-time initial snapshot so `WhileProcessRunning` rules detect
        // applications already open before the watcher started, plus the active
        // foreground window, without any continuous polling.
        scan_initial_processes(epoch, &tx);
        // SAFETY: OS returns the current foreground window handle (nullable).
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_null()
            && let Some((identity, pid)) = unsafe { identity_for_window(fg) }
        {
            let _ = tx.send(WatchEvent::FocusChanged(Some(identity.clone())));
            ensure_tracked(pid, epoch, identity, &tx);
        }

        // SAFETY: the hook is installed and removed on this thread, which also
        // runs the message loop that delivers the callbacks.
        unsafe {
            let tid = GetCurrentThreadId();
            let hook: HWINEVENTHOOK = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if hook.is_null() {
                log::warn!("SetWinEventHook failed; auto-profiles are disabled");
                return;
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                if GENERATION.load(Ordering::Relaxed) != epoch {
                    let _ = PostThreadMessageW(tid, WM_QUIT, 0, 0);
                    break;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            UnhookWinEvent(hook);
        }
    }

    fn scan_initial_processes(epoch: u64, tx: &Sender<WatchEvent>) {
        let mut pids = vec![0u32; 1024];
        let mut needed = 0u32;
        // SAFETY: `pids` buffer and `needed` out-pointer are valid.
        let ok = unsafe {
            EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * std::mem::size_of::<u32>()) as u32,
                &raw mut needed,
            )
        };
        if ok == 0 {
            return;
        }
        let count = (needed as usize / std::mem::size_of::<u32>()).min(pids.len());
        for &pid in &pids[..count] {
            if pid <= 4 {
                continue;
            }
            if let Some(identity) = unsafe { identity_for_pid(pid) }
                && matches_watched(&identity)
            {
                ensure_tracked(pid, epoch, identity, tx);
            }
        }
    }

    fn ensure_tracked(pid: u32, epoch: u64, identity: AppIdentity, tx: &Sender<WatchEvent>) {
        if !matches_watched(&identity) {
            return;
        }
        let set = TRACKED_PIDS.get_or_init(|| Mutex::new(HashSet::new()));
        let inserted = set
            .lock()
            .map(|mut guard| guard.insert(pid))
            .unwrap_or(false);
        if inserted {
            let _ = tx.send(WatchEvent::ProcessStarted(identity.clone()));
            track_process(pid, epoch, identity, tx);
        }
    }

    unsafe extern "system" fn on_foreground(
        _hook: HWINEVENTHOOK,
        _event: u32,
        window: HWND,
        _object: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        // SAFETY: `window` is supplied by the OS and may be null.
        let resolved = unsafe { identity_for_window(window) };
        let Some(sender) = EVENT_SENDER.get() else {
            return;
        };
        let Ok(guard) = sender.lock() else {
            return;
        };
        let Some(tx) = guard.as_ref() else {
            return;
        };
        let epoch = GENERATION.load(Ordering::Relaxed);
        match resolved {
            Some((identity, pid)) => {
                let _ = tx.send(WatchEvent::FocusChanged(Some(identity.clone())));
                ensure_tracked(pid, epoch, identity, tx);
            }
            None => {
                let _ = tx.send(WatchEvent::FocusChanged(None));
            }
        }
    }

    unsafe fn identity_for_window(window: HWND) -> Option<(AppIdentity, u32)> {
        if window.is_null() {
            return None;
        }
        // SAFETY: `window` is a valid window handle.
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, &raw mut pid);
        }
        if pid == 0 {
            return None;
        }
        unsafe { identity_for_pid(pid) }.map(|identity| (identity, pid))
    }

    unsafe fn identity_for_pid(pid: u32) -> Option<AppIdentity> {
        // SAFETY: the handle is closed before returning.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &raw mut size);
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buffer[..size as usize]);
            Some(AppIdentity::from_exe(path))
        }
    }

    struct ExitContext {
        pid: u32,
        epoch: u64,
        process_handle: usize,
        identity: AppIdentity,
        sender: Sender<WatchEvent>,
    }

    fn track_process(pid: u32, epoch: u64, identity: AppIdentity, sender: &Sender<WatchEvent>) {
        // SAFETY: the process handle is closed by the wait callback or the
        // elevated-process fallback thread.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                // Elevated or anti-cheat processes often return `ERROR_ACCESS_DENIED`
                // for `SYNCHRONIZE`; fall back to `PROCESS_QUERY_LIMITED_INFORMATION`
                // + `GetExitCodeProcess` only while this PID is tracked.
                let query = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if query.is_null() {
                    log::debug!("cannot wait on pid {pid}; exit will not be observed");
                    return;
                }
                let tx = sender.clone();
                let raw_handle = query as usize;
                let _ = std::thread::Builder::new()
                    .name(format!("rawm-uac-{pid}"))
                    .spawn(move || {
                        const STILL_ACTIVE: u32 = 259;
                        let handle = raw_handle as HANDLE;
                        loop {
                            std::thread::sleep(Duration::from_secs(1));
                            if GENERATION.load(Ordering::Relaxed) != epoch {
                                CloseHandle(handle);
                                return;
                            }
                            let mut code = 0u32;
                            let ok = GetExitCodeProcess(handle, &raw mut code);
                            if ok == 0 || code != STILL_ACTIVE {
                                break;
                            }
                        }
                        CloseHandle(handle);
                        if GENERATION.load(Ordering::Relaxed) == epoch {
                            if let Some(set) = TRACKED_PIDS.get()
                                && let Ok(mut guard) = set.lock()
                            {
                                guard.remove(&pid);
                            }
                            let _ = tx.send(WatchEvent::ProcessExited(identity));
                        }
                    });
                return;
            }
            let context = Box::new(ExitContext {
                pid,
                epoch,
                process_handle: process as usize,
                identity,
                sender: sender.clone(),
            });
            let raw = Box::into_raw(context);
            let mut wait: HANDLE = std::ptr::null_mut();
            let ok = RegisterWaitForSingleObject(
                &raw mut wait,
                process,
                Some(on_process_exit),
                raw.cast(),
                INFINITE,
                WT_EXECUTEONLYONCE,
            );
            if ok == 0 {
                drop(Box::from_raw(raw));
                CloseHandle(process);
            }
        }
    }

    unsafe extern "system" fn on_process_exit(context: *mut core::ffi::c_void, _timed_out: bool) {
        if context.is_null() {
            return;
        }
        // SAFETY: the pointer was produced by `Box::into_raw` in
        // `track_process` and is reclaimed exactly once here.
        let context = unsafe { Box::from_raw(context.cast::<ExitContext>()) };
        unsafe {
            CloseHandle(context.process_handle as HANDLE);
        }
        if GENERATION.load(Ordering::Relaxed) == context.epoch {
            if let Some(set) = TRACKED_PIDS.get()
                && let Ok(mut guard) = set.lock()
            {
                guard.remove(&context.pid);
            }
            let _ = context
                .sender
                .send(WatchEvent::ProcessExited(context.identity));
        }
    }

    #[allow(dead_code)]
    fn _unused(_: LPARAM) {}
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashSet;
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use rawm_profiles::AppIdentity;

    use super::{WatchEvent, spawn_thread};
    use crate::error::Result;

    const INTERVAL: Duration = Duration::from_secs(2);

    pub(super) fn spawn(
        tx: Sender<WatchEvent>,
        _watched_exes: Vec<String>,
    ) -> Result<JoinHandle<()>> {
        spawn_thread("rawm-watcher", run, tx)
    }

    fn run(tx: Sender<WatchEvent>) {
        let mut running: HashSet<String> = HashSet::new();
        loop {
            std::thread::sleep(INTERVAL);
            let current = scan_processes();
            for exe in current.difference(&running) {
                let _ = tx.send(WatchEvent::ProcessStarted(AppIdentity::from_exe(exe)));
            }
            for exe in running.difference(&current) {
                let _ = tx.send(WatchEvent::ProcessExited(AppIdentity::from_exe(exe)));
            }
            running = current;
        }
    }

    fn scan_processes() -> HashSet<String> {
        let mut names = HashSet::new();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return names;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.chars().all(|character| character.is_ascii_digit()) {
                continue;
            }
            let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) else {
                continue;
            };
            names.insert(comm.trim().to_owned());
        }
        names
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;

    use super::WatchEvent;
    use crate::error::{Error, Result};

    pub(super) fn spawn(
        _tx: Sender<WatchEvent>,
        _watched_exes: Vec<String>,
    ) -> Result<JoinHandle<()>> {
        Err(Error::Unsupported(
            "auto-profile watchers are not implemented on this platform in v1",
        ))
    }
}
