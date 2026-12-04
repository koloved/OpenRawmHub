# `CFG.MOUSE_PARAM (0x15)`

The parameter block is 60 bytes, so that `1 (command) + 1 (identifier) + 60`
fits into a single 63-byte chunk. **Status: `inferred`** — the field set is
confirmed by the vendor schema (`cpi_range`, `cpi_step`, `cpi_levels`,
`cpi_xy`, `polling_rates`, `power_modes`, `lods`, `angle_tuning`,
`glass_mode`), the byte offsets are a documented model that must be validated
against a live capture.

## Layout

| Offset | Size | Field | Encoding | Status |
|---|---|---|---|---|
| `0x00` | 2 | `dpi_x` | `u16` LE | `inferred` |
| `0x02` | 2 | `dpi_y` | `u16` LE | `inferred` |
| `0x04` | 16 | `dpi_stages[8]` | 8 × `u16` LE | `inferred` |
| `0x14` | 24 | `dpi_colors[8]` | 8 × RGB | `inferred` |
| `0x2C` | 2 | `polling_rate` | `u16` LE, Hz | `inferred` |
| `0x2E` | 1 | `power_mode` | `0` Office, `1` LP, `2` HP, `3` Gaming+ | `inferred` |
| `0x2F` | 1 | `lod` | `0` Low, `1` Medium, `2` High | `inferred` |
| `0x30` | 1 | `key_delay` | `u8` | `inferred` |
| `0x31` | 1 | `flags` | bitfield, see below | `inferred` |
| `0x32` | 1 | `angle_tuning` | `u8` | `inferred` |
| `0x33` | 1 | reserved | zero | — |
| `0x34` | 2 | `sleep_time` | `u16` LE, seconds | `inferred` |
| `0x36` | 1 | `onboard_status` | bitfield | `inferred` |
| `0x37` | 5 | reserved | zero | — |

## Flag bits (`0x31`)

| Bit | Field |
|---|---|
| 0 | Motion Sync |
| 1 | Angle Snapping |
| 2 | Ripple Control |
| 3 | Glass Mode |

## Validation rules

* `dpi_x` / `dpi_y` are clamped to `cpi_range` and snapped to `cpi_step` by
  `DpiCapability::clamp`.
* `polling_rate` must be a member of `DeviceCapability::polling_rates`.
* `power_mode` and `lod` must decode, otherwise the whole block is rejected
  with `Error::InvalidValue` rather than silently defaulted.

## Related blocks

| Block | Value | Contents |
|---|---|---|
| `LIGHT` | `0x12` | Lighting mode and colour |
| `BRIGHTNESS` | `0x31` | LED brightness |
| `SLEEP_TIME` | `0x21` | Sleep timer |
