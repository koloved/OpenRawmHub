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

Because AGENTS.md forbids sending unverified packet tables to hardware, v1
**does not write button mappings**. The data model and the UI editor exist, and
the map round-trips through JSON profiles, but the daemon never transmits it.

## What would confirm it

A capture of `RAWMHUB.exe` v1.7.0.2 remapping a button on a physical `SA-MH01`,
or a documented `MOUSE_KEY` payload from a firmware release note. Once the
layout is known, `MouseKeyMap::to_bytes` is the only function that needs to
change.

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
confirmed to exist in the vendor schema but are out of scope for v1.

