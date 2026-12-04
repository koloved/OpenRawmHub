# `CFG.MOUSE_PARAM (0x15)`

**Status: `confirmed`** — the layout is taken from `writeMouseConfig()` in the
vendor bundle and matches the `better-rawmhub` reference.

The block is self-describing: every variable-length section is prefixed by its
element count, so the parser never needs a fixed size. A typical `SA-MH01` block
is ~110 bytes and therefore spans several HID reports.

## Layout

| Offset | Size | Field | Encoding |
|---|---|---|---|
| `0x00` | 2 | `cpi_x` | `u16` LE, or `0,0` when split X/Y |
| `0x02` | 2 | `polling_rate` | `u16` LE, Hz |
| `0x04` | 1 | `light_byte` | lighting byte |
| `0x05` | 1 | `short_count` | `8`, or `0` when the 32-bit table is used |
| `0x06` | 16 | `short_levels[8]` | 8 × `u16` LE (only when `short_count != 0`) |
| `0x16` | 1 | `onboard` | active onboard slot |
| `0x17` | 1 | `power_mode` | `0` Office, `1` LP, `2` HP, `3` Gaming+ |
| `0x18` | 4 | `combined_cpi` | `u32` LE `x | y << 16` when split, else `0` |
| `0x1C` | 1 | `long_count` | `8`, or `0` when the 16-bit table is used |
| `0x1D` | 32 | `long_levels[8]` | 8 × `u32` LE (only when `long_count != 0`) |
| `0x3D` | 1 | `lod` | lift-off distance index |
| `0x3E` | 1 | `delay_count` | number of debounce entries |
| `0x3F` | n | `key_delays[n]` | one byte per button |
| `0x3F+n` | 1 | `motion_sync` | `0` / `1` |
| `0x40+n` | 1 | `angle_tuning` | signed value |
| `0x41+n` | 1 | `angle_snapping` | `0` / `1` |
| `0x42+n` | 1 | `ripple_control` | `0` / `1` |
| `0x43+n` | 1 | `colour_count` | number of stage colours |
| `0x44+n` | m | `level_colors[m]` | three bits per stage (`& 0x07`) |
| `0x44+n+m` | 1 | `tx_output_power` | `0xFF` when unknown |
| `0x45+n+m` | 1 | `battery_count` | number of battery thresholds |
| `0x46+n+m` | 2k | `battery_levels[k]` | `u16` LE, full → empty |
| `0x46+n+m+2k` | 1 | `auto_tx_power` | |
| `0x47+n+m+2k` | 1 | `status_count` | number of onboard status bytes |
| `0x48+n+m+2k` | s | `onboard_status[s]` | |
| `0x48+n+m+2k+s` | 1 | `glass_mode` | `0` / `1` |

## Notes

* The firmware always expects **eight** DPI slots; unused slots are zero.
* Split X/Y is only active when `cpi_x != cpi_y`; otherwise the combined field
  is zero and `cpi_x` is used for both axes.
* The 32-bit table is used when any stage exceeds `0xFFFF`.
* `SA-MH01` battery thresholds (full → empty):
  `4100, 4020, 3900, 3790, 3720, 3670, 3630, 3610, 3560, 3480, 3200` mV.

## Related blocks

| Block | Value | Contents |
|---|---|---|
| `LIGHT` | `0x12` | Lighting byte |
| `BRIGHTNESS` | `0x31` | LED brightness |
| `SLEEP_TIME` | `0x21` | Sleep timer (`u16` LE seconds) |
| `GAMING_CHANNEL` | `0x27` | Firmware channel selector |

