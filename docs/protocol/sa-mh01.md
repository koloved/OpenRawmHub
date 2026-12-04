# RAWM SA-MH01

The physical verification target for v1.

## Identifiers

| Mode | VID | PID | Transport | Report length |
|---|---|---|---|---|
| Wired | `0x1915` | `0x232C` | `Wired` | 64 |
| 2.4G receiver | `0x1915` | `0x232A` | `Wireless24G` | 64 |

## Capabilities

| Capability | Value |
|---|---|
| DPI stages | 8 |
| DPI range | 50 – 26 000, step 50 |
| Split X / Y | yes |
| Polling rates | 125 / 250 / 500 / 1000 Hz |
| LOD | Low / Medium / High |
| Buttons | 7 |
| Onboard slots | 5 |
| Battery telemetry | yes |
| RSSI | yes |
| Motion Sync, Ripple Control, Angle Snapping, Angle Tuning, Glass Mode | yes |
| Power modes | Office / LP / HP / Gaming+ |

## Legacy `SYNC` packet

The legacy `RAWMHUB.exe` v1.7.0.2 contains the literal `SYNC!@#$%^` at file
offset `0x3DF508`. The packet is `0xC0 0x92 ... SYNC!@#$%^`.

**Status: `confirmed`** that the literal exists; **`inferred`** that it is
required for a legacy firmware session. v1 sends it only when the device
reports a legacy firmware revision, and never as part of a flash write.

## 4K / 8K receivers

`X-Polling`, `Wireless Turbo` and the `0x27` channel toggle are **not**
implemented in v1. The capability matrix exposes only the rates the base
`SA-MH01` supports; a 4K/8K receiver is detected but its extra rates stay
disabled until a capture confirms the encoding.

## Wireless sleep

The 2.4G receiver is **never polled** for battery or status. All telemetry is
passive, driven by inbound `NOTIFY` frames (`0x17` battery, `0x1C` RSSI).

