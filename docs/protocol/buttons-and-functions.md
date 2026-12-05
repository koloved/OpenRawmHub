# `CFG.MOUSE_KEY (0x16)` and `CFG.MOUSE_FUNCTION (0x18)`

## Status: `unconfirmed` for the `SA-MH01`

Button remapping is a confirmed vendor concept — the legacy binary contains
`mouse_key`, `mouse_function`, `function`, `function_data`, `function_text`,
`WHEELUP` and `WHEELDOWN`, and the v3.0 bundle implements `GetButton` /
`SetButton` for the **new protocol**.

However, **no source in this investigation documents the `CMD`-protocol
`MOUSE_KEY` payload for the `SA-MH01`**:

* `better-rawmhub` implements `MOUSE_PARAM`, `LIGHT`, `BRIGHTNESS`,
  `SLEEP_TIME`, `SAVE_CONFIG_TO_FDS`, `RESTORE` and `REBOOT`, but **not**
  `MOUSE_KEY`.
* The v3.0 bundle's `SetButton` targets the new protocol
  (`[2]=deviceId, [3]=cmd, [4]=group, [5]=subcmd`), which the `SA-MH01` does not
  speak.

Because AGENTS.md forbids sending unverified packet tables to hardware, 0.1
**does not write button mappings**. The data model and the UI editor exist, and
the map round-trips through JSON profiles, but the daemon never transmits it.

## What would confirm it

A capture of `RAWMHUB.exe` v1.7.0.2 remapping a button on a physical `SA-MH01`,
or a documented `MOUSE_KEY` payload from a firmware release note. Once the
layout is known, `MouseKeyMap::to_bytes` is the only function that needs to
change.

## Arkana cross-reference check on `RAWMHUB.exe` v1.7.0.2

The legacy binary was loaded into Arkana (`sha256
2984b3f6aa86ab1db1d81d7951eb2ff2652d8c3503cbcaacd7a207ff5d816bdc`, PE32+,
34,461,696 bytes) and the strings were located and cross-referenced.

### String locations

| String | File offset | Virtual address | Section |
|---|---|---|---|
| `mouse_keys` | `0x3C4F68` | `0x1403C5B68` | `.rdata` |
| `mouse_function` | `0x3C4FC0` | `0x1403C5BC0` | `.rdata` |
| `function_data` | `0x3C4FE0` | `0x1403C5BE0` | `.rdata` |
| `function_text` | `0x3C4FF0` | `0x1403C5BF0` | `.rdata` |

### What the surrounding bytes show

The four strings sit in one contiguous, NUL-padded table:

```text
keys · touch · x · y · mouse_keys · data · auto_click · auto_click_down ·
auto_click_up · auto_click_rand · mouse_function · function · function_data ·
function_text · macro · activate · press · release · repeat · long_press ·
long_press_repeat · long_press_release · toggle_repeat · …
```

This is the **JSON descriptor schema** the application parses at runtime, not a
set of code-referenced constants.

### Cross-reference result

`get_string_usage_context` and `get_cross_reference_map` return **no code
references** for either string, and a full-file search for the absolute virtual
address (`68 5B 3C 40 01 00 00 00`) finds **zero** occurrences — the binary only
reaches the table through RIP-relative addressing inside the JSON parser.

### A misleading near-match

The binary also contains `mouse_key_code`, `mouse_key_event` and
`mouse_key_time` (`0x3DDF90`, `0x3DDFA0`, `0x3DE020`) together with this SQLite
DDL at `0x3DC1A0`:

```sql
CREATE TABLE IF NOT EXISTS macroinfo (
  _id INTEGER PRIMARY KEY AUTOINCREMENT, configId INTEGER, keyId INTEGER,
  id VARCHAR, posX INTEGER, posY INTEGER, touch_target VARCHAR DEFAULT 'mapping',
  style INTEGER, interval_time INTEGER, continue_time INTEGER,
  description VARCHAR, not_repeatable INTEGER DEFAULT 0, touch_style INTEGER
  DEFAULT 0, moba_reverse INTEGER DEFAULT 0, moba_radius INTEGER DEFAULT 63,
  mouse_key_code INTEGER DEFAULT 0, mouse_key_event INTEGER DEFAULT 0,
  mouse_key_time INTEGER DEFAULT 0, slide_style INTEGER, slide_range INTEGER)
```

Those columns belong to **macro recording**, not to `CFG.MOUSE_KEY (0x16)`.
Anyone grepping for `mouse_key` in this binary will hit them first and draw the
wrong conclusion.

### Conclusion

The legacy binary stores button configuration as JSON (`mouse_keys` →
`mouse_function` → `function_data` / `function_text`) and builds the wire packet
in native code without a named constant. **The `0x16` / `0x18` payload layout
cannot be recovered from this binary by string cross-referencing.**

`MOUSE_KEY` and `MOUSE_FUNCTION` therefore stay `unconfirmed`, and 0.1 continues
to never transmit them.

## Current model

`MouseKeyMap` holds eight `Action` values. The action codes below are the
**inferred** model used by the UI; they are never sent to a device:

| Range | Meaning |
|---|---|
| `0x0000` | Disabled |
| `0x0001..=0x0005` | Mouse: Left, Right, Middle, Back, Forward |
| `0x0010..=0x0013` | Scroll: Up, Down, Left, Right |
| `0x0020..=0x0022` | DPI up, DPI down, DPI cycle |
| `0x0030..=0x0031` | Next / previous software profile |
| `0x0040..=0x004F` | Onboard slot |
| `0x0100..=0x0109` | Media keys |
| `0x0200..=0x0FFF` | Key combination: `mods << 8 \| usage` |

## Deferred

Macros (`macro`, `steps`, `duration`, `wait`, `long_press`, `toggle_repeat`) are
confirmed to exist in the vendor schema but are out of scope for 0.1.
