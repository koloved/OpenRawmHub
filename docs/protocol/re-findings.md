# Reverse-engineering findings

All offsets are **file offsets** in the analysed binary. Strings were extracted
with a byte-oriented scan of the whole file; no disassembly of protected code
was attempted.

## Target A — `RAWM HUBv3.0 beta.exe`

| Property | Value |
|---|---|
| Size | `176,607,744` bytes |
| Format | PE32+ (`MZ`, `PE\0\0`), machine `0x8664` (x86-64) |
| Sections | 14 |
| `.text` | virtual size `144,133,845` — implausibly large for hand-written code |
| Notable sections | `CPADinfo`, `LZMADEC`, `malloc_h`, `.gxfg`, `.retplne` |

### Conclusion: the binary is protected

`CPADinfo` is a VMProtect section name, and `.gxfg` / `.retplne` are consistent
with a VMProtect mutation/obfuscation pass. The oversized `.text` section is the
virtualised code blob.

A full-file ASCII scan for protocol identifiers returned **one** hit:

| String | Offset |
|---|---|
| `onboard` | `0x8F28AAB` |

No hits for `MOUSE_KEY`, `MOUSE_FUNCTION`, `SAVE_CONFIG`, `SA-MH01`, `AK60`,
`Z68A`, `IQ_GET_SOFT_DRV_VER`, `writeHsFrame`, `SYNC!`, `X-Polling`,
`GlassMode`, `MotionSync`, `AngleSnap`, `RippleControl`, `calib_lod` or `RAWM`.

**Status: `unconfirmed` for every packet layout.** Static extraction of the
protocol tables from this binary is not feasible without unpacking the
VMProtect layer, which is out of scope for v1. Confirmation must come from live
HID captures against a physical device.

## Target B — `RAWMHUB.exe` v1.7.0.2

| Property | Value |
|---|---|
| Size | `34,461,696` bytes |
| Format | PE32+ (`MZ`, `PE\0\0`), machine `0x8664` |
| Sections | 6 |
| `.text` | `3,776,190` |
| `.rsrc` | `29,599,832` — a Qt resource bundle |

### Confirmed strings

| String | Offset | Meaning |
|---|---|---|
| `SYNC!@#$%^` | `0x3DF508` | Payload of the legacy `SYNC` packet (`0xC0 0x92 ... SYNC!`) |
| `6e400003-b5a3-f393-e0a9-e50e24dcca9e` | `0x3DF4C0` | Nordic UART Service TX characteristic (Bluetooth, excluded from v1) |
| `resources/themes/black/ra_main/home/product/onboard-activated.png` | `0x6558C0` | Qt resource path; confirms the `onboard` UI concept |
| `mouse_key` | `0x3C4F68` | Configuration key |
| `mouse_function` | `0x3C4FC0` | Configuration key |
| `polling_rate` | `0x3C5298` | Configuration key |
| `power_mode` | `0x3C52D8` | Configuration key |
| `battery` | `0x3C51A0` | Configuration key |
| `angle_tuning` | `0x3C5350` | Configuration key |
| `lods` | `0x3C5360` | Configuration key |
| `calib_lod` | `0x3C5398` | Configuration key (deferred to v2) |
| `glass_mode` | `0x3C53A8` | Configuration key |
| `rssi` | `0xFBE1D3` | Configuration key |
| `restore` | `0x593306` | Action label |
| `-ENCRYPTED-` | `0x3C5xxx` | Marker used by the vendor's encrypted configuration blobs |
| `RaWmTeCh202405171102` | `0x3C5xxx` | Vendor build identifier |
| `USERPROFILE`, `rawmhub` | `0x3C5xxx` | Configuration directory under the user profile |

### Device descriptor schema (confirmed key names)

The region `0x3C4E80..0x3C5900` contains a contiguous JSON schema used to
describe every supported model. The keys below are confirmed present:

```text
keys touch mouse_keys data auto_click auto_click_down auto_click_up
auto_click_rand mouse_function function function_data function_text macro
activate press release repeat long_press long_press_repeat long_press_release
toggle_repeat macro_endKey macro_toggleKey steps duration wait code event locked
label visible alias icon setup_icon display_name battery reconnect_timeout
without_activate mouse keyboard receiver working_modes light light_colors
red green blue enhancement cpi_range cpi_step cpi_levels cpi_xy polling_rates
boost_polling_rates polling_rate_max power_modes power_modes2 power_mode_tips
shortcuts models battery_levels vendor_id product_id angle_tuning lods
STRID_SETTING_UNIT_MM calib_lod glass_mode oms.hub JSON revision revision_code
config_num cpi polling cpi_l cpi_l_c ob esb_addr esb_selected esb_ch lod lod_c
rctrl chr top atp co rf_ch crc lua noack ocn oci ocs ec dgom wired
WHEELUP WHEELDOWN devName url url2 md5 mandatory
```

### What this confirms for v1

1. The vendor describes devices declaratively (`models`, `vendor_id`,
   `product_id`, `working_modes`, `cpi_range`, `cpi_step`, `cpi_levels`,
   `cpi_xy`, `polling_rates`, `power_modes`, `lods`, `battery_levels`) — the
   same shape as `DeviceCapability` in `rawm-protocol`.
2. Button remapping is a first-class concept (`mouse_keys`, `mouse_function`,
   `function`, `function_data`, `function_text`).
3. `WHEELUP` / `WHEELDOWN` are distinct action names.
4. `esb_*` keys describe the 2.4G link (`esb_addr`, `esb_ch`, `esb_selected`),
   and `rf_ch` / `noack` / `crc` describe radio parameters.
5. `ob`, `ocn`, `oci`, `ocs` are onboard-slot related fields.

### What remains `inferred`

The **byte layout** of every HID packet. The vendor binary stores the schema,
not the wire format, in readable form. The layouts in
[mouse-param.md](mouse-param.md) and [buttons-and-functions.md](buttons-and-functions.md)
are therefore `inferred` and must be validated against a live capture before
being trusted on hardware.

## Next steps

1. Capture a live HID session with `RAWMHUB.exe` on a physical `SA-MH01`
   (USBPcap or Wireshark with the `usbmon`/`USBPcap` backend).
2. Diff the captured `QUERY_RESULT` payloads against the layouts in this
   directory and promote `inferred` fields to `confirmed`.
3. Re-run the analysis on an unpacked `RAWM HUBv3.0 beta.exe` if a clean dump
   becomes available.

