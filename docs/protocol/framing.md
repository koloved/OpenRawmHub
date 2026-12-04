# Framing, commands and integrity

## Chunk framing

```text
[0xC0 | channel]?    optional 2.4G receiver route, channel 0..=63
 0x80 | length       chunk length including the command byte, 1..=63
 command             CMD byte
 payload             length - 1 bytes
```

The `0x80` marker keeps length headers in `0x80..=0xBF`, so a leading byte in
`0xC0..=0xFF` is unambiguously a channel route. **Status: `inferred`** — the
split follows the vendor notes; round-trip tests in `rawm-protocol::frame`
cover it.

## Command set

| Command | Value | Direction | Status |
|---|---|---|---|
| `QUERY` | `0x01` | host → device | `confirmed` |
| `QUERY_RESULT` | `0x02` | device → host | `confirmed` |
| `CONFIG` | `0x03` | host → device | `confirmed` |
| `ACTION` | `0x06` | host → device | `confirmed` |
| `NOTIFY` | `0x0B` | device → host | `confirmed` |
| `PING` | `0x0E` | host → device | `confirmed` |

## Configuration identifiers

| Identifier | Value | Status |
|---|---|---|
| `LIGHT` | `0x12` | `confirmed` |
| `MOUSE_PARAM` | `0x15` | `confirmed` |
| `MOUSE_KEY` | `0x16` | `confirmed` |
| `MOUSE_FUNCTION` | `0x18` | `confirmed` |
| `SLEEP_TIME` | `0x21` | `confirmed` |
| `CRC` | `0x24` | `confirmed` |
| `BRIGHTNESS` | `0x31` | `confirmed` |
| `REBOOT` | `0x33` | `confirmed` |
| `SAVE_CONFIG_TO_FDS` | `0x34` | `confirmed` |
| `RESTORE` | `0x35` | `confirmed` |
| `READ_RSSI` | `0x42` | `confirmed` |

## Integrity

`CFG.CRC (0x24)` wraps a payload with a big-endian CRC-16/CCITT-FALSE:
polynomial `0x1021`, initial value `0xFFFF`, no reflection, no final XOR.

```text
payload || crc16_be(payload)
```

Check vector: `crc16_ccitt_false(b"123456789") == 0x29B1`. **Status:
`confirmed`** (standard parameters, verified by unit test).

## Wired status report

A wired device answers with a report whose first byte is `0x52`, followed by an
18-byte header and a 29-byte trailer:

```text
0x52 | header[18] | body[..] | trailer[29]
```

Minimum length is `1 + 18 + 29 = 48` bytes. **Status: `inferred`** — the split
is taken from the vendor notes; the body is treated as opaque in v1.

## Receiver routing

For a 2.4G receiver the host queries the dongle directly first, then the paired
device on channel `0`. The dongle answers on the same channel. **Status:
`inferred`**.

## `NOTIFY` events

| Event | Value | Payload | Status |
|---|---|---|---|
| CPI | `0x00` | `x: u16 le, y: u16 le` | `inferred` |
| Polling rate | `0x01` | `rate: u16 le` | `inferred` |
| JSON info | `0x0C` | UTF-8 JSON chunk | `inferred` |
| Battery | `0x17` | `millivolts: u16 le, charging: u8` | `inferred` |
| RSSI | `0x1C` | `rssi: i8` | `inferred` |
| Glass Mode | `0x21` | `enabled: u8` | `inferred` |
| Onboard index | `0x22` | `index: u8` | `inferred` |

Unknown event kinds are preserved verbatim as `NotifyEvent::Unknown` so a
future capture can be decoded without a protocol change.

