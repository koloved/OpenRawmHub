//! Device information JSON returned by `QUERY`.
//!
//! The wired firmware answers with `NOTIFY 0x0C` JSON chunks; a 2.4G dongle
//! answers with a `QUERY_RESULT` frame carrying the same object. Every key below
//! was observed in a live `SA-MH01` capture (firmware `1.9.3`):
//!
//! ```text
//! {"r":"1.9.3","rc":22,"dn":"SA-MH01","pi":9004,"vi":6421,"battery":100,
//!  "chr":0,"cpi":1600,"polling":125,"light":48,
//!  "cpi_l":[400,800,1600,3200,0,0,0,0],"cpi_l_c":[1,2,6,4,0,0,0,0],"ob":0,
//!  "addr":"e2:63:09:d6:c1:29","esb_addr":"1f03e4c1...","msg":"","cn":7,"pm":0,
//!  "esb_ch":0,"lod":1,"lod_c":0,"kd":[8,8,8,8,8,8,8],"ms":1,"at":0,"as":0,
//!  "rctrl":0,"top":8,"atp":1,"co":"pink","lz":1,"st":60,"rf_ch":2,"crc":1,
//!  "lua":0,"noack":0,"ocn":4,"oci":0,"ocs":[129,130,134,132],"ec":1,"dgom":1,
//!  "sst":"PAW3395"}
//! ```

use serde::{Deserialize, Serialize};

/// The device information object.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Firmware revision string.
    #[serde(rename = "r", default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Firmware revision code.
    #[serde(rename = "rc", default, skip_serializing_if = "Option::is_none")]
    pub revision_code: Option<u32>,
    /// Device name.
    #[serde(rename = "dn", default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    /// Product identifier.
    #[serde(rename = "pi", default, skip_serializing_if = "Option::is_none")]
    pub product_id: Option<u32>,
    /// Vendor identifier.
    #[serde(rename = "vi", default, skip_serializing_if = "Option::is_none")]
    pub vendor_id: Option<u32>,
    /// Battery percentage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<u32>,
    /// Charging flag.
    #[serde(rename = "chr", default, skip_serializing_if = "Option::is_none")]
    pub charging: Option<u32>,
    /// Active CPI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpi: Option<u32>,
    /// DPI stage table.
    #[serde(rename = "cpi_l", default, skip_serializing_if = "Option::is_none")]
    pub cpi_levels: Option<Vec<u32>>,
    /// Per-stage indicator colours.
    #[serde(rename = "cpi_l_c", default, skip_serializing_if = "Option::is_none")]
    pub cpi_level_colors: Option<Vec<u32>>,
    /// Polling rate in Hz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polling: Option<u32>,
    /// Lighting byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<u32>,
    /// Lift-off distance index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lod: Option<u32>,
    /// Lift-off distance calibration value.
    #[serde(rename = "lod_c", default, skip_serializing_if = "Option::is_none")]
    pub lod_calibration: Option<u32>,
    /// Motion Sync flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u32>,
    /// Angle tuning value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i32>,
    /// Angle Snapping flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_: Option<u32>,
    /// Ripple Control flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rctrl: Option<u32>,
    /// Connection mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cn: Option<u32>,
    /// Power mode index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pm: Option<u32>,
    /// Per-button debounce delays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kd: Option<Vec<u32>>,
    /// Number of onboard slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocn: Option<u32>,
    /// Active onboard slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oci: Option<u32>,
    /// Onboard status flags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocs: Option<Vec<u32>>,
    /// Enhanced angle tuning flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ec: Option<u32>,
    /// Gaming mode flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dgom: Option<u32>,
    /// Sleep timer value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub st: Option<u32>,
    /// Sensor model name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sst: Option<String>,
    /// Device MAC address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addr: Option<String>,
    /// Selected 2.4G channel.
    #[serde(
        rename = "esb_selected",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub esb_selected: Option<u32>,
    /// 2.4G address.
    #[serde(rename = "esb_addr", default, skip_serializing_if = "Option::is_none")]
    pub esb_addr: Option<serde_json::Value>,
    /// 2.4G channel.
    #[serde(rename = "esb_ch", default, skip_serializing_if = "Option::is_none")]
    pub esb_channel: Option<u32>,
    /// Lizard mode flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lz: Option<u32>,
    /// Radio channel.
    #[serde(rename = "rf_ch", default, skip_serializing_if = "Option::is_none")]
    pub rf_channel: Option<u32>,
    /// Transmitter output power.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<u32>,
    /// Automatic transmitter power.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atp: Option<u32>,
    /// Colour variant name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub co: Option<String>,
    /// No-acknowledge flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noack: Option<u32>,
    /// Lua script support flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lua: Option<u32>,
    /// Onboard flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ob: Option<u32>,
    /// Free-form message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg: Option<String>,
    /// CRC wrapper flag; when set, every packet must be CRC-wrapped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crc: Option<u32>,
}

impl DeviceInfo {
    /// Parses the object from the JSON text the device sent.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Json`] when the text is not a JSON object.
    pub fn parse(text: &str) -> crate::Result<Self> {
        Ok(serde_json::from_str(text)?)
    }

    /// Recovers the object from a stream that interleaves several copies.
    ///
    /// The wired firmware re-sends the whole object on every retry and packs it
    /// into reports that also carry a device trailer, so a single contiguous
    /// object never appears. Every `"key":value` pair is still intact, so the
    /// last occurrence of each known key is collected and re-assembled.
    #[must_use]
    pub fn recover(text: &str) -> Option<Self> {
        let mut pairs = Vec::new();
        for key in KEYS {
            if let Some(value) = find_value(text, key) {
                pairs.push(format!("\"{key}\":{value}"));
            }
        }
        if pairs.is_empty() {
            return None;
        }
        let json = format!("{{{}}}", pairs.join(","));
        let info = Self::parse(&json).ok()?;
        // Require the fields the UI actually needs, otherwise the caller would
        // stop reading after the first few keys and show catalogue defaults.
        (info.revision.is_some() && info.cpi.is_some() && info.polling.is_some()).then_some(info)
    }

    /// Returns `true` when the object carries at least one identifying field.
    #[must_use]
    pub fn looks_like_info(&self) -> bool {
        self.revision.is_some()
            || self.cpi.is_some()
            || self.battery.is_some()
            || self.product_id.is_some()
    }

    /// Returns the firmware revision string.
    #[must_use]
    pub fn firmware(&self) -> Option<&str> {
        self.revision.as_deref()
    }

    /// Returns the battery percentage.
    #[must_use]
    pub fn battery_percent(&self) -> Option<u8> {
        self.battery.and_then(|value| u8::try_from(value).ok())
    }

    /// Returns `true` when the device reports charging.
    #[must_use]
    pub fn is_charging(&self) -> bool {
        self.charging.is_some_and(|value| value != 0)
    }

    /// Returns `true` when packets must be CRC-wrapped.
    #[must_use]
    pub fn requires_crc(&self) -> bool {
        self.crc.is_some_and(|value| value == 1)
    }

    /// Returns the DPI stage table padded to eight entries.
    #[must_use]
    pub fn dpi_stages(&self) -> [u32; crate::mouse::DPI_STAGES] {
        let mut stages = [0u32; crate::mouse::DPI_STAGES];
        if let Some(levels) = &self.cpi_levels {
            for (slot, value) in stages.iter_mut().zip(levels) {
                *slot = *value;
            }
        }
        stages
    }
}

/// Every key the firmware has been observed to send.
const KEYS: &[&str] = &[
    "r",
    "rc",
    "dn",
    "pi",
    "vi",
    "battery",
    "chr",
    "cpi",
    "cpi_l",
    "cpi_l_c",
    "polling",
    "light",
    "lod",
    "lod_c",
    "ms",
    "at",
    "as",
    "rctrl",
    "cn",
    "pm",
    "kd",
    "ocn",
    "oci",
    "ocs",
    "ec",
    "dgom",
    "st",
    "sst",
    "addr",
    "esb_selected",
    "esb_addr",
    "esb_ch",
    "lz",
    "rf_ch",
    "top",
    "atp",
    "co",
    "noack",
    "lua",
    "ob",
    "msg",
    "crc",
];

fn find_value(text: &str, key: &str) -> Option<String> {
    let quoted = format!("\"{key}\":");
    if let Some(offset) = text.find(&quoted) {
        return parse_value(&text[offset + quoted.len()..]);
    }
    // A dropped report can leave the key glued to the tail of a previous
    // fragment (`"dn":"Sbattery":100`), so a bare `key":` is accepted too —
    // unless the key is a suffix of a longer one (`st` inside `sst`).
    if KEYS
        .iter()
        .any(|other| other.len() > key.len() && other.ends_with(key))
    {
        return None;
    }
    let bare = format!("{key}\":");
    let offset = text.find(&bare)?;
    parse_value(&text[offset + bare.len()..])
}

fn parse_value(text: &str) -> Option<String> {
    let text = text.trim_start();
    match text.chars().next()? {
        '"' => {
            let mut escape = false;
            for (index, character) in text.char_indices().skip(1) {
                if escape {
                    escape = false;
                } else if character == '\\' {
                    escape = true;
                } else if character == '"' {
                    return Some(text[..=index].to_owned());
                }
            }
            None
        }
        '[' => {
            let mut depth = 0i32;
            for (index, character) in text.char_indices() {
                match character {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(text[..=index].to_owned());
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        _ => {
            // A value without a delimiter is still arriving; accepting it would
            // pin a truncated number such as `1` from `1000`.
            let end = text.find([',', '}', ']'])?;
            let value = text[..end].trim();
            (!value.is_empty()).then(|| value.to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exact object captured from a wired `SA-MH01` on firmware `1.9.3`.
    const CAPTURED: &str = r#"{"r":"1.9.3","rc":22,"dn":"SA-MH01","pi":9004,"vi":6421,"battery":100,"chr":0,"cpi":1600,"polling":125,"light":48,"cpi_l":[400,800,1600,3200,0,0,0,0],"cpi_l_c":[1,2,6,4,0,0,0,0],"ob":0,"addr":"e2:63:09:d6:c1:29","esb_addr":"1f03e4c16228a8db292a2b2c2d2e2f30","msg":"","cn":7,"pm":0,"esb_ch":0,"lod":1,"lod_c":0,"kd":[8,8,8,8,8,8,8],"ms":1,"at":0,"as":0,"rctrl":0,"top":8,"atp":1,"co":"pink","lz":1,"st":60,"rf_ch":2,"crc":1,"lua":0,"noack":0,"ocn":4,"oci":0,"ocs":[129,130,134,132],"ec":1,"dgom":1,"sst":"PAW3395"}"#;

    #[test]
    fn parses_the_captured_object() {
        let info = DeviceInfo::parse(CAPTURED).expect("parses");
        assert_eq!(info.firmware(), Some("1.9.3"));
        assert_eq!(info.device_name.as_deref(), Some("SA-MH01"));
        assert_eq!(info.product_id, Some(9004));
        assert_eq!(info.vendor_id, Some(6421));
        assert_eq!(info.battery_percent(), Some(100));
        assert!(!info.is_charging());
        assert_eq!(info.cpi, Some(1600));
        assert_eq!(info.polling, Some(125));
        assert_eq!(info.dpi_stages(), [400, 800, 1600, 3200, 0, 0, 0, 0]);
        assert_eq!(info.ocn, Some(4));
        assert_eq!(info.sst.as_deref(), Some("PAW3395"));
        assert!(info.requires_crc());
        assert!(info.looks_like_info());
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let info = DeviceInfo::parse(r#"{"r":"1.0.0","future_key":42}"#).expect("parses");
        assert_eq!(info.firmware(), Some("1.0.0"));
    }

    #[test]
    fn empty_object_is_not_info() {
        let info = DeviceInfo::parse("{}").expect("parses");
        assert!(!info.looks_like_info());
    }

    #[test]
    fn round_trips_through_json() {
        let info = DeviceInfo::parse(CAPTURED).expect("parses");
        let text = serde_json::to_string(&info).expect("serializes");
        assert_eq!(DeviceInfo::parse(&text).expect("parses"), info);
    }

    #[test]
    fn recovers_from_an_interleaved_stream() {
        // Two copies of the object interleaved with notify frames, exactly as
        // the wired firmware sends it.
        let stream = concat!(
            "\u{0b}\u{d2}\u{0c}{\"r\":\"1.9.3\",\"rc\":22,\"dn\":\"SA-MH01\",\"pi\":9004,",
            "\"vi\":6421,\"battery\":100,\"chr\":0,\"cpi\":1600,",
            "\u{0b}\u{04}\u{14}\u{00}{\"r\":\"1.9.3\",\"rc\":22,\"dn\":\"S",
            "battery\":100,\"chr\":0,\"cpi\":1600,\"polling\":125,",
            "\"cpi_l\":[400,800,1600,3200,0,0,0,0],\"ocn\":4,\"crc\":1,\"sst\":\"PAW3395\"}"
        );
        let info = DeviceInfo::recover(stream).expect("recovers");
        assert_eq!(info.firmware(), Some("1.9.3"));
        assert_eq!(info.device_name.as_deref(), Some("SA-MH01"));
        assert_eq!(info.cpi, Some(1600));
        assert_eq!(info.polling, Some(125));
        assert_eq!(info.dpi_stages(), [400, 800, 1600, 3200, 0, 0, 0, 0]);
        assert_eq!(info.ocn, Some(4));
        assert!(info.requires_crc());
    }

    #[test]
    fn recovery_rejects_a_stream_without_identity() {
        assert!(DeviceInfo::recover("no json here").is_none());
    }
}
