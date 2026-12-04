//! The transport abstraction shared by the real and mock backends.

use rawm_protocol::device::{DeviceModel, find_model, is_rawm_vid};

use crate::Result;

/// Everything needed to identify and reopen a HID device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidDeviceInfo {
    /// OS-specific device path.
    pub path: String,
    /// USB vendor identifier.
    pub vendor_id: u16,
    /// USB product identifier.
    pub product_id: u16,
    /// Serial number, when the device exposes one.
    pub serial: Option<String>,
    /// Manufacturer string.
    pub manufacturer: Option<String>,
    /// Product string.
    pub product: Option<String>,
    /// HID interface number.
    pub interface_number: i32,
    /// HID usage page.
    pub usage_page: u16,
    /// HID usage.
    pub usage: u16,
}

impl HidDeviceInfo {
    /// Returns `true` when the vendor identifier belongs to RAWM.
    #[must_use]
    pub fn is_rawm(&self) -> bool {
        is_rawm_vid(self.vendor_id)
    }

    /// Returns `true` when this is the vendor-defined HID collection.
    ///
    /// Windows refuses to open the standard mouse and keyboard collections
    /// (`usage_page 0x01`), so the protocol only ever talks to the vendor
    /// collection (`usage_page >= 0xFF00`).
    #[must_use]
    pub fn is_vendor_collection(&self) -> bool {
        self.usage_page >= 0xFF00
    }

    /// Looks up the model descriptor for this device.
    #[must_use]
    pub fn model(&self) -> Option<&'static DeviceModel> {
        find_model(self.vendor_id, self.product_id)
    }

    /// Returns a stable identifier for the physical device.
    #[must_use]
    pub fn stable_id(&self) -> String {
        match &self.serial {
            Some(serial) if !serial.is_empty() => {
                format!("{:04x}:{:04x}:{serial}", self.vendor_id, self.product_id)
            }
            _ => format!(
                "{:04x}:{:04x}:{}",
                self.vendor_id, self.product_id, self.path
            ),
        }
    }
}

/// An open HID device.
pub trait HidDevice: Send {
    /// Returns the descriptor of the open device.
    fn info(&self) -> &HidDeviceInfo;

    /// Writes one report.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Hid`] when the OS rejects the write.
    fn write_report(&mut self, report: &[u8]) -> Result<usize>;

    /// Reads one report, waiting at most `timeout_ms` milliseconds.
    ///
    /// A return value of `0` means the read timed out.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Hid`] when the OS rejects the read.
    fn read_report(&mut self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize>;

    /// Switches the handle between blocking and non-blocking reads.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Hid`] when the OS rejects the change.
    fn set_nonblocking(&mut self, enabled: bool) -> Result<()>;
}

/// A source of HID devices.
pub trait HidTransport: Send {
    /// Enumerates the currently attached devices.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Hid`] when enumeration fails.
    fn enumerate(&mut self) -> Result<Vec<HidDeviceInfo>>;

    /// Opens a device previously returned by [`HidTransport::enumerate`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::NotFound`] when the device disappeared and
    /// [`crate::Error::Hid`] when the OS rejects the open.
    fn open(&mut self, info: &HidDeviceInfo) -> Result<Box<dyn HidDevice>>;
}
