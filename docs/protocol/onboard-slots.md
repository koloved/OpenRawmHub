# Onboard memory slots

## Confirmed facts

* The vendor schema contains `ob`, `ocn`, `oci`, `ocs`, `config_num` and
  `revision_code` — onboard-slot state is a first-class concept.
* The legacy binary ships `resources/themes/black/ra_main/home/product/onboard-activated.png`,
  confirming an "onboard active" UI state.
* `SAVE_CONFIG_TO_FDS (0x34)` is the flash-write action.

## Inferred mechanism

| Operation | Request | Status |
|---|---|---|
| Read active slot | `QUERY` `MOUSE_PARAM`, read `onboard_status` | `inferred` |
| Switch slot | `CONFIG` `MOUSE_PARAM` with the target slot in `onboard_status` | `inferred` |
| Save current RAM config to slot | `ACTION` `SAVE_CONFIG_TO_FDS (0x34)` | `confirmed` (identifier) |
| Factory restore | `ACTION` `RESTORE (0x35)` | `confirmed` (identifier) |
| Reboot | `ACTION` `REBOOT (0x33)` | `confirmed` (identifier) |

## Flash-write policy (mandatory)

This policy is enforced in `rawm-app` and covered by unit tests.

| Situation | Device RAM write | `0x34` flash write |
|---|---|---|
| Auto-profile switch | yes | **never** |
| Manual edit while an auto-profile is active | yes | **never** — persisted to that auto-profile's JSON instead |
| Manual edit with no auto-profile active | yes, coalesced at ~250 ms | after ~1.2 s of inactivity |
| User clicks "Save to onboard slot" | yes | yes, immediately |

The base onboard flash profile must never be overwritten as a side effect of
switching applications.

## Forbidden

Firmware update, bootloader entry and DFU commands are **not implemented
anywhere** in this repository and must never be added.

