# Reverse-engineering findings

## Correction to the first pass

An earlier revision of this document claimed `RAWM HUBv3.0 beta.exe` was
VMProtect-protected. **That was wrong.** The sections `CPADinfo`, `.gxfg`,
`.retplne`, `LZMADEC` and `malloc_h` are standard MSVC and Chromium/Electron
artefacts, and the binary is a plain Electron application:

| Marker | Evidence |
|---|---|
| `app.asar` | `resources/app.asar`, 1,640,171 bytes |
| `chrome_100_percent.pak`, `icudtl.dat`, `v8_context_snapshot.bin` | Electron runtime files |
| `LICENSE.electron.txt`, `LICENSES.chromium.html` | Electron distribution |
| `package.json` | `"main": "main.js"`, `electron-updater` dependency |

The application logic is **JavaScript**, not native code, and it is fully
readable.

## Target A — `RAWM HUBv3.0 beta` (Electron)

### Layout

```text
$PLUGINSDIR/
├── RAWM HUBv3.0 beta.exe          Electron host (176 MB)
├── resources/
│   ├── app.asar                   main process + updater (1.6 MB)
│   ├── app.asar.unpacked/         icons
│   └── web/                       the actual UI and protocol code
│       ├── Config/env-models.json device catalogue
│       └── static/js/index-*.js   bundled protocol implementation
```

### What the bundle contains

`static/js/index-QPvBsBFV.js` (2.1 MB) implements the **new protocol** used by
the `LEVIATHAN V4 GT` (`373E:0098`) and the `NYX60` keyboards. It talks to the
device through WebHID feature reports:

```js
setReport(bytes)  → device.sendFeatureReport(0, bytes)   // 64-byte report
getReport(bytes)  → device.receiveFeatureReport(0)
```

with a request layout of `[2]=deviceId, [3]=cmd, [4]=group, [5]=subcmd, [6..]=payload`
and a response that starts with `0xA1` at index `0` or `1` depending on the
interface (`hidIndex`).

**This protocol does not apply to the `SA-MH01`.** The v3.0 catalogue
(`Config/env-models.json`) lists only `LEVIATHAN V4 GT` (`373E:0098`/`0099`) and
`NYX60` (`39AB:9005`, `371C:A010`, `3151:5068`) — no `1915` device at all.

## Target B — `better-rawmhub` (open reference)

`better-rawmhub/src/hid.js` documents the **`CMD` protocol** used by the
`SA-MH01` and the rest of the `1915` family, reconstructed from the vendor
bundle and measured on hardware. Its `src/catalogue.json` carries the full
device descriptors.

This is the authoritative source for the `SA-MH01`, and it matches the live
capture recorded in [sa-mh01.md](sa-mh01.md).

## Target C — `RAWMHUB.exe` v1.7.0.2 (legacy Qt)

The legacy binary is a Qt application (`resources/themes/...` resource paths,
29 MB `.rsrc`). It contains the same configuration keys (`mouse_key`,
`mouse_function`, `polling_rate`, `power_mode`, `calib_lod`, `glass_mode`) and
the `SYNC!@#$%^` literal at file offset `0x3DF508`.

## Clean-room note

The vendor JavaScript and the `better-rawmhub` sources were read **as a protocol
specification only**. No vendor code, asset, locale string or table was copied
into this repository; every struct, encoder and test here is written from
scratch in Rust.

