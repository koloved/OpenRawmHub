# OpenRawmHub

A fast, lightweight, cross-platform configurator and background profile manager
for RAWM gaming mice and keyboards, written in pure Rust.

OpenRawmHub replaces the proprietary `RAWMHUB.exe` without Electron or WebView
overhead: a small background daemon owns the HID connection and the system tray,
and a separate GUI process is started only when you open the settings window.

![OpenRawmHub settings window](docs/screenshot.png)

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

## Supported devices (v1)

| Model | Kind | VID:PID | Transport |
|---|---|---|---|
| RAWM SA-MH01 | mouse | `1915:232C` | wired |
| RAWM SA-MH01 | mouse | `1915:232A` | 2.4G receiver |
| RAWM AK60 | keyboard | `1915:2345` | wired |
| RAWM Z68A | keyboard | `1915:2342` | wired |

Bluetooth is out of scope for v1. On Linux only Wayland is supported.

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
| Physical `SA-MH01` | **not yet verified** — no hardware session was run |
| Physical keyboards | **not yet verified** |
| Linux Wayland and macOS | **not yet verified** — CI only |

### Measured on Windows (release build, `--mock`, 4 virtual devices)

| Metric | Value |
|---|---|
| Binary size | 3.2 MB |
| Daemon private memory | 2.7 MB |
| Daemon RSS | 12.5 MB (includes shared system DLL pages) |
| Daemon threads | 6 |

The private-memory figure is inside the 3–6 MB target; the RSS figure is above
the 10 MB budget because it counts shared pages that the OS maps into every
process. A physical-hardware measurement is still outstanding.

The packet layouts in `docs/protocol/` are marked `inferred` where the vendor
binary did not confirm them. They must be validated against a live capture
before being trusted on hardware.

## License

MIT. See [LICENSE](LICENSE).
