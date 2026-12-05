# Onboard Memory Slots and Flash Safety (`0x34`, `0x15`, `NOTIFY 0x22`, `NOTIFY 0x23`)

> Status: **Confirmed** against the vendor web bundle (`RAWM HUBv3.0 beta`) and `SA-MH01` live captures.

---

## 1. Device Info & Notifications

`DeviceInfo` returned by `CMD_QUERY` reports onboard slot metadata:

| Key | Description |
| --- | --- |
| `ocn` (`onboardConfigNum`) | Number of onboard slots supported by the device (e.g. `4` on `SA-MH01`) |
| `oci` (`onboardIndex`) | Active onboard slot index (`0..onboardConfigNum`) |
| `ocs` (`onboardStatus`) | Array of per-slot status bitmasks (`u8` per slot) |
| `ob` (`onboard`) | Onboard enable byte written in `CFG.MOUSE_PARAM (0x15)` |

Per-slot status byte (`onboardStatus[slot]`):
- **Bit 7 (`0x80`):** Allow cycling to this slot via onboard-switch hardware buttons.
- **Bits 0..2 (`0x07`):** LED indicator color bitmask (`LED_B = 0x01`, `LED_G = 0x02`, `LED_R = 0x04`).

Asynchronous `NOTIFY` updates:
- **`NOTIFY 0x04`:** Onboard event notification.
- **`NOTIFY 0x22` (`NOTIFY_TYPE_MOUSE_ONBOARD_INDEX`):** `[slot]` — device switched its active onboard slot.
- **`NOTIFY 0x23` (`NOTIFY_TYPE_MOUSE_ONBOARD_STATUS`):** `[s0, s1, ...]` — updated `onboardStatus` flags per slot.

---

## 2. RAM-Only Apply vs Onboard Flash Save (`0x34`)

### 2.1 RAM-Only Apply (Auto-Profiles & Live Previews)

Performance, lighting, sleep timer, and button remaps can all be applied directly to **device RAM without sending `0x34`**:
- `CFG.MOUSE_PARAM (0x15)`, `CFG.LIGHT (0x12)`, `CFG.BRIGHTNESS (0x31)`, `CFG.SLEEP_TIME (0x21)` update active RAM parameters immediately.
- `CFG.RESET (0x03)` followed by the full key/function table (`CFG.MOUSE_KEY 0x16` / `CFG.MOUSE_FUNCTION 0x18`) applies button mappings to RAM without writing flash.
- Auto-profile switches **MUST NEVER** issue `0x34`, preserving flash write endurance and keeping the onboard fallback intact when software exits or switches devices.

### 2.2 Explicit Onboard Flash Commit (`ACTION_SAVE_CONFIG_TO_FDS = 0x34`)

`CMD_ACTION (0x06)` with `ACTION_SAVE_CONFIG_TO_FDS (0x34)` carries a little-endian `u32` parameter:

```text
Begin transaction:  ACTION (0x06) [0x34, u32_le(0x0000_0001 | ((slot as u32) << 8))]
Commit transaction: ACTION (0x06) [0x34, u32_le(0x0000_0000 | (secondary << 8))]
```

Exact sequence used by the vendor software when writing onboard slot `slot`:

1. Send `CMD_CONFIG CFG.RESET (0x03)`.
2. Send `CMD_ACTION 0x34` **Begin** with parameter `0x01 | ((slot as u32) << 8)`.
3. Send every button/function frame (`0x16` / `0x18`, etc.) for that slot.
4. Send `CMD_ACTION 0x34` **Commit** with parameter `0x00` for the primary edited slot (or `0x00 | (1 << 8)` when updating a secondary slot in the background).
5. On Commit (`param == 0`), the firmware commits RAM/FDS state and emits `NOTIFY 0x14` / `NOTIFY 0x22` reload frames.

### 2.3 Per-Slot Status Configuration

Changing whether a slot is cycle-enabled (`0x80`) or changing its indicator LED bits (`0x07`) updates `onboardStatus[slot]` and writes `CFG.MOUSE_PARAM (0x15)`. Saving to FDS afterward persists the flag to flash.

---

## 3. OpenRawmHub Flash Protection Policy

1. **Auto-profile switches:** Write **RAM only** (`0x15`, `0x03`, `0x16`, `0x18`, `0x12`, `0x31`, `0x21`); **never send `0x34`**.
2. **Manual UI edits while an auto-profile is active:** Apply to **device RAM** and update the active auto-profile JSON only; **never send `0x34`** unless the user explicitly triggers **Save to onboard slot**.
3. **Manual UI edits with no auto-profile active:** Coalesce rapid slider/toggle edits and debounce ~1.2 s before committing to flash, or commit immediately when **Save to onboard slot** is clicked.
4. **DFU Ban:** No firmware update or `ACTION_SHUTDOWN_GOTO_DFU (0x3F)` command is ever implemented or sent.
