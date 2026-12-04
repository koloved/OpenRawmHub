# `CFG.MOUSE_KEY (0x16)` and `CFG.MOUSE_FUNCTION (0x18)`

Button remapping is confirmed as a vendor concept (`mouse_keys`,
`mouse_function`, `function`, `function_data`, `function_text`, `WHEELUP`,
`WHEELDOWN`). The **action code table below is `inferred`** and must be
validated against a live capture before being trusted on hardware.

## Encoding

Each button is a little-endian `u16` action code. A full map is
`MAX_BUTTONS = 8` codes, i.e. 16 bytes.

## Action codes

| Range | Meaning | Status |
|---|---|---|
| `0x0000` | Disabled | `inferred` |
| `0x0001..=0x0005` | Mouse: Left, Right, Middle, Back, Forward | `inferred` |
| `0x0010..=0x0013` | Scroll: Up, Down, Left, Right | `inferred` |
| `0x0020` | DPI up | `inferred` |
| `0x0021` | DPI down | `inferred` |
| `0x0022` | DPI cycle | `inferred` |
| `0x0030` | Next software profile | `inferred` |
| `0x0031` | Previous software profile | `inferred` |
| `0x0040..=0x004F` | Switch to onboard slot `code & 0x0F` | `inferred` |
| `0x0100..=0x0109` | Media: Play/Pause, Next, Prev, Mute, Vol+, Vol−, Stop, Calculator, Mail, Home | `inferred` |
| `0x0200..=0x0FFF` | Key combination: `mods << 8 \| usage` | `inferred` |

## Key combinations

`mods` is a four-bit field:

| Bit | Modifier |
|---|---|
| 0 | Ctrl |
| 1 | Shift |
| 2 | Alt |
| 3 | GUI / Super |

`usage` is a HID keyboard usage identifier (`0x04` = `A`, `0x29` = `Esc`, …).

## Read/write flow

1. `QUERY` with `MOUSE_KEY` returns the current 16-byte map.
2. The UI edits the map locally.
3. `CONFIG` with `MOUSE_KEY` writes the new map to device RAM.
4. Persisting to flash follows the policy in
   [onboard-slots.md](onboard-slots.md) — never automatically while an
   auto-profile is active.

## Deferred

Macros (`macro`, `steps`, `duration`, `wait`, `long_press`, `toggle_repeat`)
are confirmed to exist in the vendor schema but are **out of scope for v1**.

