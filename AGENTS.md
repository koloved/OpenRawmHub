# AGENTS.md — Engineering Guide for OpenRawmHub

This file defines mandatory rules, constraints, and workflows for all agents working in **OpenRawmHub**. Full requirements, phased milestones, and acceptance criteria are specified in [SPEC.md](SPEC.md) (local reference file, gitignored).

---

## 1. Mission, Language, and Technical Constraints

- **Language Standard:** All repository documentation, `docs/protocol/`, code comments, docstrings, and git commit messages MUST be written in **English**. The application UI ships with both **English (`en`)** and **Russian (`ru`)** i18n dictionaries.
- **Implementation Stack:** 100% Rust (Edition `2024`, MSRV `1.88+`). No Electron, WebView, Node.js, or Python runtime dependencies in the shipped binary. License: `MIT`.
- **GUI Stack:** `iced` with `default-features = false` and **`tiny-skia`** software renderer only (**strictly no `wgpu` in the dependency graph** — verify with `cargo tree`). Use **system fonts** (do not embed heavy TTF files) and a compact default window (`~760×560`). Minimalist card-based UI with custom rounded pill toggles; no mouse/keyboard raster renders or coordinate hotspot maps.
- **Single-Binary Multi-Mode Architecture:**
  - Launching `openrawmhub` with **no flags**: if daemon is running, send IPC to open/focus `--ui`; otherwise start daemon and open `--ui` (unless `--minimized` is passed for OS autostart).
  - `--daemon`: background tray/HID/profile service; MUST NEVER initialize `iced`, windows, or fonts, and MUST NOT use multi-threaded `tokio` (use synchronous threads/channels or `tokio` strictly with `current_thread`).
  - `--ui`: separate GUI process; MUST exit completely when the window closes so the OS reclaims 100% of GUI memory.
- **HID, Wireless Sleep & USB Hot-Plug:**
  - Use `hidapi` behind `HidTransport`, with **`linux-native` (`hidraw`, strictly no `libusb`)** on Linux.
  - Zero `hidapi` polling: use native OS USB hot-plug notifications (`WM_DEVICECHANGE` / `CM_Register_Notification` on Windows, netlink `KOBJECT_UEVENT` on Linux, `IOKit` on macOS).
  - **Never poll a 2.4G receiver** for battery or status (polling wakes sleeping wireless mice and drains battery); rely passively on inbound `NOTIFY` events.
  - Handle OS sleep/resume (`PBT_APMRESUMEAUTOMATIC` on Windows, `logind` `PrepareForSleep` on Linux, `NSWorkspaceDidWakeNotification` on macOS) to re-validate/reopen HID handles cleanly.
- **Resource Budgets:**
  - Daemon + tray at idle: **≤ 10 MB RAM** (target `3–6 MB`), idle CPU **< 0.1%**.
  - Open `--ui` window: **≤ 50 MB RAM**.
  - Auto-profile switch latency: **≤ 150 ms**.
- **v1 Scope Boundaries:** Wired and 2.4G RAWM **mice and keyboards** (`VID 0x1915`, `0x373E`). Physical verification target is **RAWM SA-MH01** (`0x232C` / `0x232A`). **Bluetooth is excluded from v1.** On Linux, **only Wayland** is supported (no X11).

---

## 2. Clean-Room Policy (No Direct Copying)

The repository must remain legally clean under the **MIT** license:
- Reference projects (`better-rawmhub`, `protocol-rawm-sa-mh01.md`, `titan-control`) and local vendor binaries listed in [SPEC.md](SPEC.md) may be inspected **only to understand protocol framing, constants, device IDs, and architectural patterns**.
- **Never copy** source code, UI assets, icons, locale strings, or tables verbatim from `better-rawmhub` (note that `better-rawmhub` has no top-level `LICENSE` file) or vendor binaries.
- Never commit personal/local filesystem paths (e.g., user home directories) into tracked repository files.
- Reimplement all protocol structs, capability tables, i18n dictionaries, and `iced` widgets from scratch in idiomatic Rust.

---

## 3. Hardware Safety Rules (CRITICAL)

1. **Strict DFU / Firmware Ban:** Never implement or transmit firmware update, bootloader, or DFU commands.
2. **Flash Memory Protection (`SAVE_CONFIG_TO_FDS = 0x34`):**
   - **Auto-profile switches:** write **ONLY to device RAM (`CONFIG`) without `0x34`**.
   - **Manual edits while an auto-profile is active:** apply to device RAM and save to that auto-profile's JSON **without triggering `0x34`** (so the base onboard flash profile is preserved). Only send `0x34` if the user explicitly clicks `"Save to onboard slot"`.
   - **Manual edits when no auto-profile is active:** coalesce (~250 ms) and send `0x34` after ~1.2 s debounce (or on explicit onboard save).
3. **No Invented Protocols & No Blind Hardware Writes:**
   - Every new HID report format (especially `MOUSE_KEY 0x16`, `MOUSE_FUNCTION 0x18`, `onboard` slots, and keyboard `HS` write commands) must first be verified from vendor binary analysis, unit-tested, and exercised against `MockTransport`.
   - For keyboards (`AK60`, `Z68A`, etc.), implement the v1 foundation (`DeviceKind`, `DeviceCapability`, `HS` transport, `0xF5` handshake, detection, `MockTransport`, base device UI). Implement advanced keyboard commands (`SOCD`, `MT`, `RS`, `DKS`, Rapid Trigger, per-key RGB) in v1 **only** where exact packet formats are confirmed from `RAWM HUBv3.0 beta.exe`. Never invent unverified packet tables; defer anything unconfirmed to `v1.1` / community-verified.

---

## 4. Reverse-Engineering Workflow

- **Primary RE Target (Latest Devices):** `RAWM HUBv3.0 beta.exe` (exact local path specified in [SPEC.md](SPEC.md)).
  - Inspect the binary/container format first: use **Arkana MCP** for native PE binaries, or extract/inspect embedded resources if it is a packed/Electron/Qt bundle.
- **Secondary Reference (Legacy SA-MH01 Quirks):** `RAWMHUB.exe` (`v1.7.0.2`, local path in [SPEC.md](SPEC.md)) — check only for legacy `SA-MH01` firmware quirks (e.g., `SYNC` packet `0xC0 0x92`).

### Rules:
1. **Document First, Code Second:** Record all findings in English under `docs/protocol/` (e.g., `buttons-and-functions.md`, `onboard-slots.md`, `keyboards-hs.md`, `sa-mh01.md`) with offsets/addresses/modules and explicit `confirmed` vs `inferred` / `unconfirmed` status.
2. **v1 Priorities:**
   - `CFG.MOUSE_KEY (0x16)` and `CFG.MOUSE_FUNCTION (0x18)` read/write layouts and action/key tables.
   - `onboard` slot read/switch/save mechanics.
   - `HS` / keyboard protocols (`0xF5` handshake + only confirmed write formats for `AK60`, `Z68A`, and newer keyboards).
   - Legacy `SYNC` (`0xC0 0x92`), `MOUSE_PARAM` tail bytes, and 4K/8K parameters (`X-Polling`, `Turbo` if trivial).
3. Skip macros, `calib_lod`, and R-Plus/Lua (deferred to v2).

---

## 5. Architecture Rules

1. **Crate Isolation:**
   - `rawm-protocol`: zero OS, HID driver, or UI dependencies; pure structs + `serde` + byte-vector unit tests.
   - `rawm-hid`: `HidTransport` trait + `hidapi` (`linux-native` on Linux) + native OS USB hot-plug + full `MockTransport` (`--mock`).
   - `rawm-profiles`: atomic JSON persistence (temp file + rename) and deterministic rule evaluation (`FocusBased` and `WhileProcessRunning` top-to-bottom).
   - `rawm-platform`: all OS-specific code isolated behind `#[cfg(target_os = "...")]`.
   - `rawm-app`: lightweight `--daemon` (no `iced`, no multi-threaded `tokio`), `--ui` (`iced` + `tiny-skia`, no `wgpu`, system fonts, `~760×560`), and default launcher IPC routing.
   - **Windows Subsystem & File Logging:** Set `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `rawm-app` so no console flashes on startup/`--minimized`. Include a tiny capped/rotating file logger (`~1 MB` max in the OS local app-data dir, `WARN`/`ERROR` by default, `DEBUG` with `--debug`) for community bug reports despite `panic = "abort"`.
   - **Main-Thread Event Loop & Stale Socket Cleanup:** Keep OS tray + event loops on the `--daemon` main thread (Win32 message loop for tray/`WM_DEVICECHANGE`/`WM_POWERBROADCAST`/`SetWinEventHook`; macOS main runloop for `NSStatusBar`/`NSWorkspace`/`IOKit`). On Linux/macOS, before binding the IPC Unix Domain Socket (`$XDG_RUNTIME_DIR` / temp dir), test-connect to detect and unlink stale sockets left after `SIGKILL` or `panic = "abort"`.
2. **Zero Idle Polling & Elevated UAC Handling:**
   - Windows: `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` + `RegisterWaitForSingleObject`. If opening a process with `SYNCHRONIZE` returns `ERROR_ACCESS_DENIED` (elevated/anti-cheat games), fall back gracefully to `PROCESS_QUERY_LIMITED_INFORMATION` + lightweight `GetExitCodeProcess` polling **only while that elevated PID is tracked**.
   - Linux (Wayland-only): native compositor IPCs (Hyprland, Sway, KDE Plasma). On **GNOME Wayland**, do **not** spend time on blocked `org.gnome.Shell.Eval` — without a companion extension, degrade directly to the lightweight process fallback (1–2 s interval), enabled **only** when active rules exist.
   - macOS: `NSWorkspace` notifications without Accessibility permissions.
   - Unhook/disable all watchers whenever auto-profiles are disabled or the rule list is empty.
3. **Release Profile:** Root `Cargo.toml` `[profile.release]` must include `opt-level = "s"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.
4. **UI & i18n:** Custom rounded pill toggles, cards, smooth sliders, `System`/`Light`/`Dark` + accent color, active auto-profile indicator, and strict i18n key usage (`en` and `ru`, zero hardcoded UI strings).

---

## 6. Quality & Verification Standards

0. **Never push without an explicit request.** Committing locally is fine when
   the task asks for it, but `git push` (and any other action that publishes to
   a remote) requires the user to ask for it in that turn. Do not push "to be
   safe", do not push at the end of a task, and do not push after a fix unless
   the user says so.

1. **Pre-commit / Phase Checks:**
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `cargo tree` check confirming no `wgpu` and no `libusb` on Linux.
2. **Code Hygiene:** Avoid logic duplication, keep functions concise with shallow nesting and early returns, add concise docstrings to public items, and comment non-obvious *why* decisions.
3. **Honest Reporting:** Always distinguish clearly between checks verified via **`MockTransport` / unit tests**, **CI (including macOS)**, and **physical `SA-MH01` hardware (Windows / Linux Wayland VM)**. Never claim real-hardware compatibility (especially for keyboards or macOS) without actual observed execution on that hardware/OS.
