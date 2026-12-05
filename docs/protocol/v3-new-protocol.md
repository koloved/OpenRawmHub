# The v3.0 "new protocol" (deferred to 0.2)

**Status: `unconfirmed` on hardware. Not implemented in 0.1.**

`RAWM HUBv3.0 beta` speaks a completely different protocol from the `CMD`
protocol used by the `SA-MH01`. It targets the newer devices only:

| Model | VID:PID | Kind |
|---|---|---|
| LEVIATHAN V4 GT | `373E:0098` | mouse |
| LEVIATHAN V4 GT (4K/8K) | `373E:0099` | mouse |
| NYX60 | `39AB:9005`, `371C:A010`, `3151:5068` | keyboard |

No `1915` device appears in the v3.0 catalogue, which is why the `SA-MH01`
remains on the `CMD` protocol.

## Transport

The bundle talks to the device through **WebHID feature reports**:

```js
setReport(bytes)  → device.sendFeatureReport(0, bytes)   // 64-byte report
getReport(bytes)  → device.receiveFeatureReport(0)
```

The device is selected by scanning the HID collections for an input report with
`reportId === 4` and a feature report whose first item has `reportCount === 64`.

## Request layout

```text
[0] 0x00
[1] 0x00
[2] deviceId        (2 = mouse, 0/1 = other targets)
[3] command
[4] group
[5] subcommand
[6..] payload
```

## Response layout

The reply starts with `0xA1` at index `0` or `1` depending on the interface the
answer arrived on (`hidIndex`):

```text
hidIndex = 0:  [0]=0xA1 [1]=? [2]=? [3]=deviceId [4]=cmd [5]=subcmd [6..]=payload
hidIndex = 1:  [0]=?    [1]=0xA1 [2]=? [3]=? [4]=deviceId [5]=cmd [6]=subcmd [7..]=payload
```

The bundle detects the layout by probing for the subcommand byte at index `5`
or `6` and then keeps `hidIndex` for the rest of the session.

## Confirmed command identifiers

Extracted from `static/js/index-QPvBsBFV.js`:

| Operation | `cmd` | `group` | `subcmd` |
|---|---|---|---|
| Firmware version | `0x10` | — | `0x81` |
| Device ID / serial | `0x02` | — | `0x82` |
| Battery | `0x02` | — | `0x83` |
| Serial number | `0x14` | — | `0x82` |
| Profile id (read) | `0x01` | — | `0x85` |
| Profile id (write) | `0x01` | — | `0x05` |
| Profile list | `0x01` | — | `0x86` |
| Active DPI (read) | `0x02` | `1` | `0x82` |
| Active DPI (write) | `0x02` | `1` | `0x02` |
| DPI stage info (read) | `0x0A` | `1` | `0x81` |
| DPI stage info (write) | `0x1A` | `1` | `0x01` |
| DPI stage colours (read) | `0x13` | `2` | `0x81` |
| DPI stage colours (write) | `0x13` | `2` | `0x01` |
| Polling rate (read) | `0x02` | `1` | `0x80` |
| Polling rate (write) | `0x02` | `1` | `0x00` |
| LOD (read) | `0x02` | `1` | `0x88` |
| LOD (write) | `0x02` | `1` | `0x08` |
| Motion Sync (read) | `0x02` | `1` | `0x89` |
| Motion Sync (write) | `0x02` | `1` | `0x09` |
| Ripple Control (read) | `0x02` | `1` | `0x8A` |
| Ripple Control (write) | `0x02` | `1` | `0x0A` |
| Angle Snapping (read) | `0x02` | `1` | `0x84` |
| Angle Snapping (write) | `0x02` | `1` | `0x04` |
| Angle Tuning (read) | `0x02` | `1` | `0x94` |
| Angle Tuning (write) | `0x02` | `1` | `0x14` |
| Glass Mode (read) | `0x02` | `1` | `0x8E` |
| Glass Mode (write) | `0x02` | `1` | `0x0E` |
| Button (read) | `0x00` | `3` | `0x80` |
| Button (write) | `0x00` | `3` | `0x00` |
| Factory reset | `0x02` | `0` | `0x00` with payload `[0xC0, 0x01]` |

The button commands overwrite byte `[3]` with `5 + payload_length`, so the
command byte doubles as a length for that family.

## Keyboard (`RY`) command set

The bundle also implements a keyboard protocol with these entry points:

`ryHandshake`, `ryGetDeviceInfo`, `rySetProfile`, `rySetPollingRate`,
`rySetKey`, `rySetKeysAll`, `ryGetKeys`, `rySetFn`, `ryGetFn`, `rySetMagnet`,
`ryGetMagnet`, `rySetMagnetAll`, `rySetDks`, `ryClearDks`, `rySetMt`,
`ryClearMt`, `rySetTgl`, `ryClearTgl`, `rySetSocd`, `ryClearSocd`,
`rySetRtStable`, `rySetMainLight`, `rySetCustomFrameLight`,
`rySetUserPictureMode`, `ryWriteOnboardProfile`, `ryCalibMin`, `ryCalibMax`,
`ryTravelTest`, `ryFactoryReset`, `rySetMacro`.

Their packet layouts were **not** extracted in this pass. They are `unconfirmed`
and must not be transmitted.

## Firmware update

The bundle contains a full bootloader path (`enterBL`, `erase`, `program`,
`verify`, `exitBL`) and ships `.hex` images under `Config/fwfiles/`.

**OpenRawmHub never implements or transmits any of it.** See AGENTS.md §3.

## Why this is deferred

1. No v3.0 device is available for verification.
2. The `SA-MH01` does not speak this protocol, so 0.1 is not blocked by it.
3. AGENTS.md forbids shipping unverified packet tables.

When a `V4 GT` or `NYX60` becomes available, the command table above is the
starting point for a 0.2 implementation.

