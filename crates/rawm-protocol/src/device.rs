//! Device identification and the RAWM model registry.

use serde::{Deserialize, Serialize};

use crate::capability::{AK60, DeviceCapability, SA_MH01, Z68A};

/// RAWM vendor identifier used by mice and keyboards.
pub const RAWM_VID: u16 = 0x1915;

/// Secondary RAWM vendor identifier.
pub const RAWM_VID_ALT: u16 = 0x373E;

/// Whether the device is a mouse or a keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// A gaming mouse.
    Mouse,
    /// A gaming keyboard.
    Keyboard,
}

/// How the device is attached to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// Attached over a USB cable.
    Wired,
    /// Attached through a 2.4G receiver.
    #[serde(rename = "wireless_2_4g")]
    Wireless24G,
}

impl Transport {
    /// Returns `true` for the 2.4G receiver transport.
    #[must_use]
    pub const fn is_wireless(self) -> bool {
        matches!(self, Self::Wireless24G)
    }
}

/// A USB vendor/product pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId {
    /// USB vendor identifier.
    pub vid: u16,
    /// USB product identifier.
    pub pid: u16,
}

impl DeviceId {
    /// Creates an identifier.
    #[must_use]
    pub const fn new(vid: u16, pid: u16) -> Self {
        Self { vid, pid }
    }
}

/// A statically described device model.
#[derive(Debug, Clone, Copy)]
pub struct DeviceModel {
    /// Stable identifier used in profile files.
    pub id: &'static str,
    /// Human-readable model name.
    pub name: &'static str,
    /// Mouse or keyboard.
    pub kind: DeviceKind,
    /// USB vendor identifier.
    pub vid: u16,
    /// USB product identifier.
    pub pid: u16,
    /// Attachment transport.
    pub transport: Transport,
    /// HID report length in bytes.
    pub report_len: usize,
    /// HID interface number.
    pub itf_num: i32,
    /// HID usage page of the vendor collection.
    pub usage_page: u16,
    /// Capability matrix.
    pub caps: DeviceCapability,
}

impl DeviceModel {
    /// Returns the USB identifier of the model.
    #[must_use]
    pub const fn device_id(&self) -> DeviceId {
        DeviceId::new(self.vid, self.pid)
    }
}

/// Every model known to v1.
pub static MODELS: &[DeviceModel] = &[
    DeviceModel {
        id: "sa-mh01-wired",
        name: "RAWM SA-MH01",
        kind: DeviceKind::Mouse,
        vid: RAWM_VID,
        pid: 0x232C,
        transport: Transport::Wired,
        report_len: 64,
        itf_num: 2,
        usage_page: 0xFF00,
        caps: SA_MH01,
    },
    DeviceModel {
        id: "sa-mh01-24g",
        name: "RAWM SA-MH01 (2.4G)",
        kind: DeviceKind::Mouse,
        vid: RAWM_VID,
        pid: 0x232A,
        transport: Transport::Wireless24G,
        report_len: 64,
        itf_num: 2,
        usage_page: 0xFF00,
        caps: SA_MH01,
    },
    DeviceModel {
        id: "ak60",
        name: "RAWM AK60",
        kind: DeviceKind::Keyboard,
        vid: RAWM_VID,
        pid: 0x2345,
        transport: Transport::Wired,
        report_len: 32,
        itf_num: 1,
        usage_page: 0xFF00,
        caps: AK60,
    },
    DeviceModel {
        id: "z68a",
        name: "RAWM Z68A",
        kind: DeviceKind::Keyboard,
        vid: RAWM_VID,
        pid: 0x2342,
        transport: Transport::Wired,
        report_len: 32,
        itf_num: 1,
        usage_page: 0xFF00,
        caps: Z68A,
    },
];

/// Returns `true` when `vid` belongs to RAWM.
#[must_use]
pub const fn is_rawm_vid(vid: u16) -> bool {
    vid == RAWM_VID || vid == RAWM_VID_ALT
}

/// Looks up a model by its USB identifier.
#[must_use]
pub fn find_model(vid: u16, pid: u16) -> Option<&'static DeviceModel> {
    MODELS
        .iter()
        .find(|model| model.vid == vid && model.pid == pid)
}

/// Looks up a model by its stable identifier.
#[must_use]
pub fn find_model_by_id(id: &str) -> Option<&'static DeviceModel> {
    MODELS.iter().find(|model| model.id == id)
}

/// Strips transport suffixes (`-wired`, `-24g`) to identify a physical model family.
#[must_use]
pub fn canonical_model_id(id: &str) -> &str {
    id.strip_suffix("-wired")
        .or_else(|| id.strip_suffix("-24g"))
        .unwrap_or(id)
}

/// Returns `true` when two model identifiers refer to the same physical hardware
/// across transports (e.g. `"sa-mh01-wired"` and `"sa-mh01-24g"`).
#[must_use]
pub fn same_hardware_model(a: &str, b: &str) -> bool {
    canonical_model_id(a) == canonical_model_id(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_lookup() {
        let model = find_model(RAWM_VID, 0x232C).expect("sa-mh01 wired");
        assert_eq!(model.kind, DeviceKind::Mouse);
        assert_eq!(model.transport, Transport::Wired);
        assert_eq!(
            find_model_by_id("ak60").expect("ak60").kind,
            DeviceKind::Keyboard
        );
        assert!(find_model(0x1234, 0x5678).is_none());
    }

    #[test]
    fn vendor_identifiers() {
        assert!(is_rawm_vid(RAWM_VID));
        assert!(is_rawm_vid(RAWM_VID_ALT));
        assert!(!is_rawm_vid(0x046D));
    }

    #[test]
    fn model_ids_are_unique() {
        let mut ids: Vec<&str> = MODELS.iter().map(|model| model.id).collect();
        ids.sort_unstable();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn same_hardware_model_matches_across_transports() {
        assert!(same_hardware_model("sa-mh01-wired", "sa-mh01-24g"));
        assert!(!same_hardware_model("sa-mh01-wired", "ak60"));
    }
}
