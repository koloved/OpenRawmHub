# Framing, commands and integrity

All of this is **confirmed** against the vendor bundle, the `better-rawmhub`
reference and a live `SA-MH01` capture.

## Frame

```text
byte 0: ((length >> 4) & 0xF0) | (command & 0x0F)
byte 1:   length & 0xFF
byte 2.. length: payload
```

`length` counts the whole frame including the two header bytes and is limited to
12 bits (`0x002..=0xFFF`). The command occupies the low nibble of the first
byte; the top four length bits occupy the high nibble.

## HID report envelope (host → device)

```text
[0xC0 | channel]?    optional 2.4G receiver route, 0..=63
 0x80 | chunk_len    chunk length, 1..=63
 chunk               up to report_len - 1 - prefix bytes
```

A frame longer than one chunk is split across consecutive reports. The
`MOUSE_PARAM` block is ~110 bytes, so it always spans several reports.

The vendor collection exposes a **65-byte** output report (report ID `0` plus 64
data bytes), confirmed with `HidP_GetCaps` on the live device.

## HID report envelope (device → host)

| Shape | Layout |
|---|---|
| Wired status | `[0x52][18-byte device header][stream][29-byte trailer]` |
| Chunked | `[0xC0|channel]?[0x80|length][4-byte device header][chunk]` |
| Buffer advertisement | `[0x40]`, no payload |

The wired header and trailer are device status counters, not protocol data. The
four-byte header inside a chunked report is skipped by the frame scanner.

Because the wired firmware interleaves retransmissions with `NOTIFY` frames, a
single contiguous JSON object rarely appears; the information object is
recovered field by field (see [sa-mh01.md](sa-mh01.md)).

## Command set

| Command | Value | Direction |
|---|---|---|
| `QUERY` | `0x1` | host → device |
| `QUERY_RESULT` | `0x2` | device → host |
| `CONFIG` | `0x3` | host → device |
| `ACTION` | `0x6` | host → device |
| `NOTIFY` | `0xB` | device → host |
| `PING` | `0xE` | host → device |

## `QUERY` payload

Ten bytes: `[0x03, 0x00, 0x00, <7-byte little-endian Unix seconds>]`. `0x03` is
the "PC" operating-system identifier.

## Configuration identifiers

| Identifier | Value | Payload |
|---|---|---|
| `LIGHT` | `0x12` | one lighting byte |
| `MOUSE_PARAM` | `0x15` | see [mouse-param.md](mouse-param.md) |
| `MOUSE_KEY` | `0x16` | see [buttons-and-functions.md](buttons-and-functions.md) |
| `MOUSE_FUNCTION` | `0x18` | see [buttons-and-functions.md](buttons-and-functions.md) |
| `SLEEP_TIME` | `0x21` | `u16` little-endian seconds |
| `CRC` | `0x24` | CRC wrapper |
| `GAMING_CHANNEL` | `0x27` | `0x00` standard, `0x01` RAWM Gaming |
| `BRIGHTNESS` | `0x31` | one brightness byte |
| `REBOOT` | `0x33` | action |
| `SAVE_CONFIG_TO_FDS` | `0x34` | action |
| `RESTORE` | `0x35` | action |
| `READ_RSSI` | `0x42` | action |

`ACTION` carries `[identifier, value: u32 little-endian]`.

## Integrity

When the device reports `"crc":1` in its information object, **every** packet
must be wrapped:

```text
CONFIG frame, payload = [0x24, crc_lo, crc_hi, ...original frame bytes]
```

where `crc` is CRC-16/CCITT-FALSE (polynomial `0x1021`, initial value `0xFFFF`,
no reflection, no final XOR) over the original frame bytes. The live `SA-MH01`
reports `"crc":1`, so the wrapper is mandatory for it.

Check vector: `crc16_ccitt_false(b"123456789") == 0x29B1`.

## `NOTIFY` events

| Event | Value | Payload |
|---|---|---|
| CPI | `0x00` | `u16` or `u32` little-endian |
| Polling rate | `0x01` | `u16` little-endian |
| JSON info | `0x0C` | UTF-8 JSON chunk |
| Battery | `0x17` | `percent: u8, charging: u8` |
| RSSI | `0x1C` | `u8` |
| Glass Mode | `0x21` | `u8` |
| Onboard index | `0x22` | `u8` |

Unknown kinds are preserved verbatim as `NotifyEvent::Other`.

