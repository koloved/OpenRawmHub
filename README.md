# OpenRawmHub

> **Status: 0.1 — early preview, not a finished product.**
>
> Only the wired and 2.4G `SA-MH01` mouse has been exercised on real hardware,
> and only for reading state and writing DPI/polling/sensor settings to RAM.
> The UI has never been reviewed by a designer, the keyboard path is a stub,
> button remapping is not implemented, and the Linux and macOS builds have only
> been compiled and unit-tested. Expect rough edges.

A fast, lightweight, cross-platform configurator and background profile manager
for RAWM gaming mice and keyboards, written in pure Rust.

OpenRawmHub replaces the proprietary `RAWMHUB.exe` without Electron or WebView
overhead: a small background daemon owns the HID connection and the system tray,
and a separate GUI process is started only when you open the settings window.

![OpenRawmHub settings window](docs/screenshot.webp)

## Highlights

- **Single binary, three roles** — no flags focuses an existing window or starts
  the daemon and opens one; `--daemon` runs the background service; `--ui` runs
  the settings window.
- **Tiny footprint** — the daemon never initialises a GUI toolkit, and closing
  the window terminates the GUI process, returning all of its memory.
- **Event-driven** — native USB hot-plug notifications and OS window hooks; the
  2.4G receiver is never polled, so a sleeping wireless mouse stays asleep.
- **Flash-safe** — automatic profile switches write to device RAM only. The
  onboard flash is written exclusively by an explicit "Save to onboard slot".
- **No firmware flashing** — DFU, bootloader and firmware-update commands do not
  exist anywhere in this repository.
- **English and Russian UI** — every string is translated through a key-based
  dictionary.

## Supported devices (0.1)

| Model | Kind | VID:PID | Transport |
|---|---|---|---|
| RAWM SA-MH01 | mouse | `1915:232C` | wired |
| RAWM SA-MH01 | mouse | `1915:232A` | 2.4G receiver |
| RAWM AK60 | keyboard | `1915:2345` | wired |
| RAWM Z68A | keyboard | `1915:2342` | wired |

Bluetooth is out of scope for 0.1. On Linux only Wayland is supported.

## Building

Requires Rust 1.88 or newer (Edition 2024).

```bash
cargo build --release -p rawm-app
```

The binary is `target/release/openrawmhub` (`openrawmhub.exe` on Windows).

### Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The dependency graph is guarded in CI: `wgpu`, `libusb` and `tokio` must never
appear in it.

## Usage

```text
openrawmhub              # focus the window, or start the daemon and open it
openrawmhub --daemon     # background service only
openrawmhub --ui         # settings window only
openrawmhub --minimized  # start the daemon without a window (autostart)
openrawmhub --mock       # virtual devices, no hardware required
openrawmhub --debug      # debug logging and the debug tab
openrawmhub --status     # print the daemon state as JSON
```

`OPENRAWMHUB_DATA_DIR` overrides the per-user data directory, which is useful
for portable installs and for tests.

## Repository layout

```text
crates/
  rawm-protocol/   framing, CRC, capability matrix, payload parsers
  rawm-hid/        HidTransport, hidapi backend, hot-plug, mock devices
  rawm-profiles/   atomic JSON profiles and the auto-switch engine
  rawm-platform/   paths, logging, single instance, autostart, tray, watchers
  rawm-app/        CLI, IPC, daemon and the iced UI
docs/protocol/     reverse-engineering notes (English, with confidence markers)
packaging/         udev rules, .desktop, macOS plist, portable build script
```

## Verification status

Honest status of what has actually been exercised:

| Area | Status |
|---|---|
| Protocol framing, CRC, payload round-trips | unit-tested |
| Mock `SA-MH01` (wired + 2.4G), `AK60`, `Z68A` | unit-tested |
| Profile store and auto-switch engine | unit-tested |
| Daemon startup, device discovery, IPC | exercised on Windows with `--mock` |
| `iced` window | builds and launches on Windows |
| Physical `SA-MH01` read-only query | **verified** — firmware 1.9.3, battery 100 %, CPI 1600, 125 Hz |
| Physical `SA-MH01` RAM-only write | **verified** — polling 125 → 500 → 125 Hz, read back each time |
| Physical `SA-MH01` 2.4G receiver query | **verified** — firmware 1.9.1, `READ_RSSI` answers |
| Physical `SA-MH01` 2.4G paired-device write | **verified** — channel `0xC0\|0`, polling 125 → 500 → 125 Hz, read back each time |
| Physical `SA-MH01` flash write (`0x34`) | **not exercised** — no need to touch the onboard profile |
| Physical `SA-MH01` button remapping | **deferred to 0.2** — the `0x16`/`0x18` payload is unconfirmed; the UI shows the tab read-only |
| Physical keyboards | **deferred to 0.2** — the `RY` command set is unconfirmed |
| CI: Windows, Ubuntu, macOS | **green** — fmt, clippy `-D warnings`, tests and the dependency guard |
| Linux Wayland and macOS runtime | **not yet verified** — CI compiles and tests them, no hardware session |

### Measured on Windows (release build, live wired `SA-MH01` + receiver)

| Metric | Value |
|---|---|
| Binary size | 3.2 MB |
| Daemon private memory | 3.0 MB |
| Daemon RSS | 12.3 MB (includes shared system DLL pages) |
| Daemon threads | 9 |
| UI private memory | 10.2 MB |
| UI RSS | 23.0 MB |
| UI threads | 24 |

The private-memory figure is inside the 3–6 MB target; the RSS figure is above
the 10 MB budget because it counts shared pages that the OS maps into every
process. The UI is well inside its 50 MB budget.

The packet layouts in `docs/protocol/` are marked `inferred` where the vendor
binary did not confirm them. They must be validated against a live capture
before being trusted on hardware.

## Known limitations in 0.1

This is a preview build. What is missing or unpolished:

- **Button remapping does nothing.** The tab lists the current assignments
  read-only. The `0x16` / `0x18` payload could not be recovered from either
  vendor binary, and nothing is sent to the device.
- **Keyboards are a stub.** Detection, the `HS` handshake and the base screen
  exist; no keymap, actuation, Rapid Trigger, SOCD/MT/RS/DKS or per-key RGB
  command is implemented.
- **The UI has not been design-reviewed.** Layout, spacing and the custom pill
  toggles are functional, not polished. Only the Performance, Profiles,
  Settings and Debug tabs have been exercised; Lighting writes are wired but
  untested on hardware.
- **The tray is Windows-only.** On Linux the tray is a no-op stub, and the
  auto-profile watcher only tracks processes (no compositor focus events).
- **macOS has never run.** It compiles and passes unit tests in CI; the tray,
  watchers and HID backend are unverified.
- **Auto-profiles are untested end to end.** The rule engine is unit-tested and
  the rules editor works, but no real game was used to trigger a switch.
- **No installer.** The build is a portable executable plus this repository.
- **Flash writes are deliberately not automated.** `0x34` is only sent when you
  press "Save to onboard slot".

## License

MIT. See [LICENSE](LICENSE).
