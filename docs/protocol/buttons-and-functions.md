# Buttons, Modifiers, and Mouse Functions (`0x03`, `0x16`, `0x18`, `NOTIFY 0x14`)

> Status: **Confirmed** against the vendor web bundle (`RAWM HUBv3.0 beta`) and `SA-MH01` device descriptor definitions. Macros (`0x17`) remain out of scope for v1.

---

## 1. Frame Envelope and CRC (`CFG.CRC = 0x24`)

All button and function writes use `CMD_CONFIG (0x03)`. When `DeviceInfo` reports `"crc": 1`, **every** outbound frame (`CMD_QUERY`, `CMD_CONFIG`, `CMD_ACTION`, `CMD_PING`)—including `0x03`, `0x16`, `0x18`, and `0x34`—must be wrapped in `CFG.CRC (0x24)`:

```text
Inner frame:  [cmd_and_len_hi, len_lo, payload...]        (length L = 2 + payload.len())
Wrapped frame:[0x03 | ((total >> 4) & 0xF0), total & 0xFF, 0x24, crc_lo, crc_hi, ...Inner frame]
```

- `total = L + 5`
- `crc = crc16_ccitt_false(Inner frame)` (`poly = 0x1021`, `init = 0xFFFF`, no reflection, no final XOR), encoded **little-endian** (`crc_lo`, `crc_hi`) before the inner frame.

---

## 2. Physical Trigger Identifiers (`key_id`)

Physical button IDs used inside `0x16`, `0x18`, and `NOTIFY 0x14` (confirmed from the `SA-MH01` / mouse descriptor table):

| Button | Trigger ID (`u8`) | Notes |
| --- | --- | --- |
| `Wheel Up` | `0x07` (`7`) | Scroll-up trigger |
| `Wheel Down` | `0x08` (`8`) | Scroll-down trigger |
| `M1` (Left) | `0x0A` (`10`) | Protected primary click |
| `M2` (Right) | `0x0B` (`11`) | |
| `M3` (Middle) | `0x0C` (`12`) | |
| `M4` (Back) | `0x0D` (`13`) | |
| `M5` (Forward) | `0x0E` (`14`) | |
| `M6` | `0x0F` (`15`) | Safe target for RAM-only tests |
| `M7` | `0x10` (`16`) | |
| `M8` | `0x11` (`17`) | 8-button mice (e.g. `RAWM Knife`) |

Combination triggers carry `key_id_len = 2` with `[primary_id, secondary_id]`.

---

## 3. Reset Key Table (`CFG.RESET = 0x03`)

```text
CMD_CONFIG payload: [0x03]
```

In the vendor web client, every full-profile RAM apply (`btn3`) and flash save (`btn1`/`btn2`) emits `CFG.RESET (0x03)` once before uploading the active key list via `0x16`/`0x18`. `0x03` clears remapped button entries in RAM so removed overrides revert to hardware defaults without touching onboard flash (`0x34`).

Individual `0x16`/`0x18` frames overwrite only the specified `key_id` entry in RAM; whether a single-button write without `0x03` leaves all other buttons untouched is verified alongside `SA-MH01` testing.

---

## 4. Key / Mouse / Media / Wheel Mapping (`CFG.MOUSE_KEY = 0x16`)

Payload bytes inside `CMD_CONFIG (0x03)`:

| Offset | Field | Size | Description |
| --- | --- | --- | --- |
| `0` | `cfg_id` | 1 | `0x16` (`CONFIG_TYPE_MOUSE_KEY`) |
| `1` | `key_id_len` | 1 | Number of trigger bytes (`1` or `2`) |
| `2..2+N` | `key_id` | `N` | Physical trigger ID(s) (`M1 = 0x0A..M7 = 0x10`, wheel `0x07`/`0x08`) |
| `2+N` | `vk1` | 1 | First modifier HID scan code (`0x00` if none, else `0xE0..=0xE3`) |
| `3+N` | `type_code` | 1 | Action type selector (`MOUSE_KEY_TYPE_*`) |
| `4+N` | `code` | 1 | Action payload byte interpreted according to `type_code` |
| `5+N` | `vk2` | 1 | Second modifier HID scan code (`0x00` if none, else `0xE0..=0xE3`) |
| `6+N` | `reserved` | 1 | Always `0x00` |

### 4.1 Modifier Encoding (`vk1` and `vk2`)

Only standard USB HID left-modifier scan codes are emitted by the vendor key encoder:

| Modifier | HID Scan Code (`u8`) |
| --- | --- |
| None | `0x00` |
| `Ctrl` (`VK_CONTROL` -> `SC_KEY_LEFTCTRL`) | `0xE0` |
| `Shift` (`VK_SHIFT` -> `SC_KEY_LEFTSHIFT`) | `0xE1` |
| `Alt` / `Option` (`VK_MENU` -> `SC_KEY_LEFTALT`) | `0xE2` |
| `Win` / `Command` (`VK_LWIN` -> `SC_KEY_LEFTMETA`) | `0xE3` |

Up to two simultaneous modifiers are stored across `(vk1, vk2)`. Note that on the wire `vk1` precedes `(type_code, code)` and `vk2` follows `code`.

### 4.2 `type_code` and `code` Values

| `type_code` | Name | `code` Encoding |
| --- | --- | --- |
| `0x00` | `MOUSE_KEY_TYPE_KBD` | USB HID Keyboard/Keypad usage ID (`0x00`–`0xE7`): `A..=Z` (`0x04..=0x1D`), `1..=0` (`0x1E..=0x27`), `Enter` (`0x28`), `Esc` (`0x29`), `Backspace` (`0x2A`), `Tab` (`0x2B`), `Space` (`0x2C`), `F1..=F12` (`0x3A..=0x45`), navigation/arrows (`0x46..=0x52`), numpad (`0x53..=0x63`), L/R modifiers (`0xE0..=0xE7`) |
| `0x01` | `MOUSE_KEY_TYPE_MKEY` | `1` = Left (`M1`), `2` = Right (`M2`), `3` = Middle (`M3`), `4` = Back (`M4`), `5` = Forward (`M5`), `6..=8` = `M6..=M8` |
| `0x02` | `MOUSE_KEY_TYPE_MOVE` | Relative X delta (`i8 as u8`), `vk2` carries relative Y delta (macros) |
| `0x03` | `MOUSE_KEY_TYPE_WHEEL` | Signed step biased at `0x40`: Wheel Up = `0x40 + step`, Wheel Down = `0x40 - step` (`step = 1` -> `0x41` / `0x3F`) |
| `0x04` | `MOUSE_KEY_TYPE_MEDIA` | Consumer index `1..=16` (see table below) |
| `0x05` | `MOUSE_KEY_TYPE_AC_PAN` | Signed step biased at `0x40`: Tilt Left = `0x40 - step`, Tilt Right = `0x40 + step` (`step = 1` -> `0x3F` / `0x41`) |
| `0x06` | `MOUSE_KEY_TYPE_POSITION` | Pointer positioning (macros) |

### 4.3 `MOUSE_KEY_TYPE_MEDIA (0x04)` Code Table

| Wire `code` | Media Key |
| --- | --- |
| `0x01` | Mute |
| `0x02` | Volume Up |
| `0x03` | Volume Down |
| `0x04` | Play / Pause |
| `0x05` | Stop |
| `0x06` | Previous Track |
| `0x07` | Next Track |
| `0x08` | Mail |
| `0x09` | Calculator |
| `0x0A` | My Computer / File Browser |
| `0x0B` | Browser Search |
| `0x0C` | Browser Home |
| `0x0D` | Browser Refresh |
| `0x0E` | Browser Stop |
| `0x0F` | Browser Forward |
| `0x10` | Browser Back |

---

## 5. Special Mouse Functions (`CFG.MOUSE_FUNCTION = 0x18`)

Payload bytes inside `CMD_CONFIG (0x03)`:

| Offset | Field | Size | Description |
| --- | --- | --- | --- |
| `0` | `cfg_id` | 1 | `0x18` (`CONFIG_TYPE_MOUSE_FUNCTION`) |
| `1` | `key_id_len` | 1 | Number of trigger bytes (`1` or `2`) |
| `2..2+N` | `key_id` | `N` | Physical trigger ID(s) |
| `2+N` | `touch_type` | 1 | `0x02` (`TOUCH_TYPE_PRESS`) or `0x03` (`TOUCH_TYPE_RELEASE`) |
| `3+N` | `func_id` | 1 | `FUNCTION_*` identifier |
| `4+N..6+N` | `data` | 2 | Little-endian `u16` function parameter |
| `6+N` | `reserved` | 1 | Always `0x00` |
| `7+N..9+N` | `text_len` | 2 | Little-endian `u16` byte length of optional UTF-8 string |
| `9+N..` | `text` | `text_len` | Optional UTF-8 string (for `FUNCTION_SHELL_CMD`) |

### 5.1 Confirmed `func_id` Values

| `func_id` | Name | Notes |
| --- | --- | --- |
| `0x00` | `FUNCTION_NONE` | Unassign / disabled |
| `0x01` | `FUNCTION_TOGGLE_CPI` | Switch directly to CPI stage `data` |
| `0x02` | `FUNCTION_NEXT_CPI` | Cycle to next CPI stage |
| `0x03` | `FUNCTION_PREVIOUS_CPI` | Cycle to previous CPI stage |
| `0x04`..`0x07` | `*_ASSIST` | Game-assist toggles (device-specific) |
| `0x08` | `FUNCTION_SWITCH_AUTO_CLICK` | Toggle rapid auto-click |
| `0x09` | `FUNCTION_PRESS_CPI` | Sniper CPI hold: sends `TOUCH_TYPE_PRESS (0x02)` with `data = cpi / cpi_step` AND `TOUCH_TYPE_RELEASE (0x03)` with `data = 0` |
| `0x0A` | `FUNCTION_NEXT_STEP_CPI` | Increase CPI by one step |
| `0x0B` | `FUNCTION_PREVIOUS_STEP_CPI` | Decrease CPI by one step |
| `0x0C` | `FUNCTION_CHOOSE_ASSIST` | Choose assist preset |
| `0x0D` | `FUNCTION_TOGGLE_ESB_ADDR` | Toggle 2.4G pairing address |
| `0x0E` | `FUNCTION_SHOW_POWER` | Flash battery LED indicator |
| `0x0F` | `FUNCTION_TOGGLE_BLE_DEVICE` | Switch BLE host |
| `0x10` | `FUNCTION_SHELL_CMD` | Host shell / URL trigger (text payload) |
| `0x11` | `FUNCTION_TOGGLE_ONBOARD` | Toggle onboard profile (`data = slot`) |
| `0x12` | `FUNCTION_NEXT_ONBOARD` | Switch to next onboard slot |
| `0x13` | `FUNCTION_PREVIOUS_ONBOARD` | Switch to previous onboard slot |
| `0x14` | `FUNCTION_CHOOSE_ONBOARD` | Choose onboard slot `data` |
| `0x15` | `FUNCTION_TOGGLE_MINI_HUB` | Toggle mini-hub mode |
| `0x16` | `FUNCTION_TOGGLE_WORK_MODE` | Toggle wired/wireless work mode |

---

## 6. Button Read-Back (`CMD_QUERY` -> `NOTIFY 0x14`)

Issuing `CMD_QUERY (0x01)` produces the JSON info payload (`QUERY_RESULT (0x02)` / `NOTIFY 0x0C`) followed asynchronously by a stream of `CMD_NOTIFY (0x0B)` frames with kind `NOTIFY_TYPE_MOUSE_CONFIG (0x14)`:

1. **Stream start:** 1-byte value `[slot]` (`slot != 0xFF`). Clears any cached key table for onboard slot `slot`.
2. **Entry frames:** Multi-byte values whose first byte is the same configuration type used by `CMD_CONFIG` (`0x16` for key mappings, `0x18` for mouse functions, `0x05` / `0x2B` for macros). Each packet updates one button or trigger slot in slot `slot`'s key table (`add_key_info()`).
3. **Stream end:** 1-byte value `[0xFF]`. Indicates all non-default mappings for that slot have been transmitted.

Any button `M1..=M7` not mentioned in the `NOTIFY 0x14` stream is using its factory default assignment (`Left`, `Right`, `Middle`, `Back`, `Forward`, `DPI cycle`, `None`).

---

## 7. Multi-Step Macros (`CFG.MACRO = 0x05`, `CFG.MACRO_APPEND = 0x2B`)

Confirmed against `send_event_config_macro()` and `add_key_info()` in `RAWM HUBv3.0 beta`.

- Trigger modes (`macro_type`): `0x00` On Press, `0x01` On Release, `0x02` Repeat While Held, `0x06` Toggle Repeat.
- Segment header (`0x05` first chunk, `0x2B` subsequent chunks, max `56` actions per segment):
  `[cfg_id, key_id_len, ...key_id, macro_type, end_key, count, ...actions, 0x00, flags, toggle_key, seq]` (`seq` sets bit `0x80` when more segments follow).
- Each key/mouse/media action record (`13` bytes):
  `x (u16 le), y (u16 le), interval_ms (u16 le), continue_ms (u16 le), style=0x16, kind (0x00 KBD / 0x01 MKEY / 0x04 MEDIA), code (u8), event (0x00 Down / 0x02 Up), keep_ms (u16 le)`.
