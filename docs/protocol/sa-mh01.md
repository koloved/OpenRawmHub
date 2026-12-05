# RAWM SA-MH01

The physical verification target for 0.1.

## Identifiers

| Mode | VID | PID | Transport | Vendor interface |
|---|---|---|---|---|
| Wired | `0x1915` | `0x232C` | `Wired` | `MI_02`, usage page `0xFF00` |
| 2.4G receiver | `0x1915` | `0x232A` | `Wireless24G` | `MI_02`, usage page `0xFF00` |

The wired device exposes five HID interfaces: `MI_00` and `MI_04` are mouse
collections, `MI_01` is a keyboard collection, `MI_03` is consumer control and
`MI_02` is the vendor collection. **Only `MI_02` speaks the protocol**; Windows
refuses to open the standard mouse and keyboard collections.

## Capabilities (from the vendor catalogue)

| Capability | Value |
|---|---|
| DPI stages | 8 |
| DPI range | 50 – 26 000, step 50 |
| Split X / Y | yes |
| Polling rates | 125 / 250 / 500 / 1000 Hz |
| LOD | Low / High (two values only) |
| Buttons | 7 (`M1`..`M7`) |
| Onboard slots | 4 |
| Battery telemetry | yes |
| RSSI | yes |
| Motion Sync, Ripple Control, Angle Snapping, Angle Tuning | yes |
| Glass Mode | **not present** |
| Power modes | Office / LP / HP / Gaming+ |
| Sensor | PAW3395 |

## Live capture (read-only, `--probe`)

Measured on the connected wired device:

```text
model:    RAWM SA-MH01
firmware: 1.9.3
battery:  100%
charging: false
cpi:      1600 x 1600
polling:  125 Hz
lod:      0
power:    2
motion:   true
ripple:   true
onboard:  slot 0
```

The information object the device sends is:

```json
{"r":"1.9.3","rc":22,"dn":"SA-MH01","pi":9004,"vi":6421,"battery":100,
 "chr":0,"cpi":1600,"polling":125,"light":48,
 "cpi_l":[400,800,1600,3200,0,0,0,0],"cpi_l_c":[1,2,6,4,0,0,0,0],"ob":0,
 "addr":"e2:63:09:d6:c1:29","esb_addr":"1f03e4c1...","msg":"","cn":7,"pm":0,
 "esb_ch":0,"lod":1,"lod_c":0,"kd":[8,8,8,8,8,8,8],"ms":1,"at":0,"as":0,
 "rctrl":0,"top":8,"atp":1,"co":"pink","lz":1,"st":60,"rf_ch":2,"crc":1,
 "lua":0,"noack":0,"ocn":4,"oci":0,"ocs":[129,130,134,132],"ec":1,"dgom":1,
 "sst":"PAW3395"}
```

Key observations:

* `"crc":1` — every packet must be CRC-wrapped (see [framing.md](framing.md)).
* `"chr"` is the charging flag, not `"chg"`.
* `"as"` is Angle Snapping and `"rctrl"` is Ripple Control.
* `"sst"` is the **sensor name**, not the sleep timer.
* `"ocn":4` — four onboard slots.
* The wired firmware interleaves retransmissions with `NOTIFY` frames, so the
  object is recovered field by field.

## 2.4G receiver

The receiver answers on the direct channel with its own object:

```json
{"r":"1.9.1","rc":26,"dn":"RAWM Receiver","pi":9002,"vi":6421,
 "cn":0,"esb_addr":"dc8c5dad939ea2110708090a0b0c0d0e","esb_ch":255,"msg":""}
```

`"esb_ch":255` means no paired device. When a mouse is paired, the host queries
the dongle first and then the paired device on channel `0`.

### Verified with a paired mouse

After the mouse was switched to the dongle, `esb_ch` became `0` and the
channel-0 query returned the **mouse's** object:

```json
{"r":"1.9.3","rc":22,"dn":"SA-MH01","pi":9004,"vi":6421,"battery":100,
 "chr":0,"cpi":1600,"polling":125,"light":48,
 "cpi_l":[400,800,1600,3200,0,0,0,0],"cpi_l_c":[0,0,0,0,0,0,0,0],"ob":0,
 "addr":"00:00:0c:20:00:a2","esb_addr":"1f03e4c1...","msg":"","cn":7,"pm":0,
 "esb_ch":0,"lod":0,"lod_c":0,"kd":[4,4,4,4,4,4,4],"ms":1,"at":0,"as":0,
 "rctrl":1,"top":8,"atp":0,"co":"pink","lz":1,"st":60,"rf_ch":2,"crc":1,
 "lua":0,"noack":0,"ocn":4,"oci":0,"ocs":[129,130,134,132],"ec":1,"dgom":1,
 "sst":"PAW3395"}
```

The reversible RAM-only write test also passes through the receiver:
polling `125 → 500 → 125 Hz`, each step read back through `QUERY` on channel
`0`. `READ_RSSI` answers with `42` on the paired link and `30` on the bare
dongle.

Note that the 2.4G address (`00:00:0c:20:00:a2`) differs from the wired
Bluetooth-style address (`e2:63:09:d6:c1:29`); the firmware reports whichever
link is active.

## Legacy `SYNC` packet

The legacy `RAWMHUB.exe` v1.7.0.2 contains the literal `SYNC!@#$%^` at file
offset `0x3DF508`. The packet is `0xC0 0x92 ... SYNC!@#$%^`. **Status:
`inferred`** — the literal is confirmed, its role in a legacy firmware session
is not. 0.1 does not send it.

## 4K / 8K receivers

`X-Polling`, `Wireless Turbo` and the `0x27` channel toggle are **not**
implemented for the `SA-MH01` in 0.1. The `0x27` identifier is confirmed as the
firmware channel selector (`RAWM Gaming` / `Standard`), but the `SA-MH01`
catalogue entry lists only 125–1000 Hz.

## Wireless sleep

The 2.4G receiver is **never polled** for battery or status. All telemetry is
passive, driven by inbound `NOTIFY` frames.
