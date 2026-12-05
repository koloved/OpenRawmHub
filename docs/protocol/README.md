# RAWM protocol documentation

This directory records everything OpenRawmHub knows about the RAWM HID
protocol. It is written **before** the corresponding code, and every statement
carries an explicit confidence marker.

## Confidence markers

| Marker | Meaning |
|---|---|
| `confirmed` | Observed directly in a vendor binary, a vendor resource, or a live HID capture. |
| `inferred` | Derived from the confirmed baseline plus the documented framing rules; consistent, but not observed byte-for-byte. |
| `unconfirmed` | Plausible but unverified. **Never** transmitted to physical hardware. |

Code that serializes a field marked `inferred` is covered by round-trip unit
tests and exercised against `MockTransport`. Code for `unconfirmed` fields does
not exist in 0.1.

## Reverse-engineering targets

| Target | Path | Role |
|---|---|---|
| `RAWM HUBv3.0 beta.exe` | `C:\Users\kolov\Downloads\RAWM_HUBv3.0_beta\$PLUGINSDIR\RAWM HUBv3.0 beta.exe` | Primary, latest devices |
| `RAWMHUB.exe` v1.7.0.2 | `C:\Users\kolov\AppData\Local\Programs\RAWMHUB\RAWMHUB.exe` | Secondary, legacy `SA-MH01` quirks |

The analysis of both binaries is recorded in [re-findings.md](re-findings.md).

## Documents

| Document | Contents |
|---|---|
| [re-findings.md](re-findings.md) | Binary analysis: container format, protection, extracted strings and schema keys |
| [framing.md](framing.md) | Chunk framing, channel routing, command set, CRC, wired `0x52` report |
| [mouse-param.md](mouse-param.md) | `CFG.MOUSE_PARAM (0x15)` byte layout |
| [buttons-and-functions.md](buttons-and-functions.md) | `CFG.MOUSE_KEY (0x16)` / `CFG.MOUSE_FUNCTION (0x18)` action table |
| [onboard-slots.md](onboard-slots.md) | Onboard slot read/switch/save and the `0x34` flash policy |
| [keyboards-hs.md](keyboards-hs.md) | `HS` transport, `0xF5` handshake, confirmed vs deferred commands |
| [sa-mh01.md](sa-mh01.md) | `SA-MH01` specifics, legacy `SYNC` packet, 4K/8K notes |

## Hardware safety

No document in this directory authorises a firmware, bootloader or DFU
command. `SAVE_CONFIG_TO_FDS (0x34)` is the only flash write OpenRawmHub ever
performs, and only under the policy in [onboard-slots.md](onboard-slots.md).

