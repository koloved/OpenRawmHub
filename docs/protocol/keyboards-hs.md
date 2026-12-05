# `HS` keyboard transport

## Frame shape

Keyboard frames are fixed **32-byte** reports that do **not** use the standard
`CMD` envelope. **Status: `confirmed`** (report length and the absence of the
envelope are stated in the vendor notes and reflected in
`DeviceModel::report_len = 32`, `itf_num = 1`).

## `0xF5` handshake

`IQ_GET_SOFT_DRV_VER` is command `0xF5`. The host sends a 32-byte report whose
first byte is `0xF5`; the device answers with a report whose bytes `1..=3` are
`major`, `minor`, `patch`.

**Status: `inferred`** — the command byte is confirmed, the reply layout is a
documented model.

## Confirmed in 0.1

| Feature | Status |
|---|---|
| `DeviceKind::Keyboard` | `confirmed` |
| `DeviceCapability` for `AK60` / `Z68A` | `confirmed` (model IDs and PIDs from the vendor catalogue) |
| `HS` transport and 32-byte framing | `confirmed` |
| `0xF5` handshake | `inferred` |
| Detection and `MockTransport` | implemented |
| Base device screen | implemented |

## Deferred to 0.2 / community verification

The following are **not** implemented for live hardware writes, because their
exact packet formats could not be confirmed from `RAWM HUBv3.0 beta.exe`
(the binary is VMProtect-protected, see [re-findings.md](re-findings.md)):

| Feature | Status |
|---|---|
| Keymap / layer writes | `unconfirmed` |
| Magnetic actuation point | `unconfirmed` |
| Rapid Trigger | `unconfirmed` |
| `SOCD` | `unconfirmed` |
| `MT` (Mod-Tap) | `unconfirmed` |
| `RS` (Tap-Hold) | `unconfirmed` |
| `DKS` (Dynamic Keystroke) | `unconfirmed` |
| Per-key / zone RGB | `unconfirmed` |

The capability matrix advertises these features so the UI can render them, but
the UI must mark them **"unverified on physical hardware"** and must not send
invented bytes.

