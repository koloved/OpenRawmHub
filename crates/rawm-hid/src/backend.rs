//! `hidapi`-backed transport.
//!
//! On Linux the crate is built with `default-features = false` and
//! `features = ["linux-native"]`, so the backend talks to `hidraw` directly and
//! never links `libusb`.

use std::ffi::CString;

use crate::error::{Error, Result};
use crate::transport::{HidDevice, HidDeviceInfo, HidTransport};

/// Report identifier prepended to every outbound report.
///
/// RAWM devices use report ID `0`, which `hidapi` still expects to be present
/// as the first byte of the buffer.
pub const REPORT_ID: u8 = 0x00;

/// A transport backed by the operating system HID stack.
pub struct HidApiTransport {
    api: hidapi::HidApi,
}

impl HidApiTransport {
    /// Opens the platform HID subsystem.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when `hidapi` cannot initialise.
    pub fn new() -> Result<Self> {
        let api = hidapi::HidApi::new().map_err(|error| Error::Hid(error.to_string()))?;
        Ok(Self { api })
    }
}

impl HidTransport for HidApiTransport {
    fn enumerate(&mut self) -> Result<Vec<HidDeviceInfo>> {
        self.api
            .refresh_devices()
            .map_err(|error| Error::Hid(error.to_string()))?;
        Ok(self
            .api
            .device_list()
            .map(|device| HidDeviceInfo {
                path: device.path().to_string_lossy().into_owned(),
                vendor_id: device.vendor_id(),
                product_id: device.product_id(),
                serial: device.serial_number().map(str::to_owned),
                manufacturer: device.manufacturer_string().map(str::to_owned),
                product: device.product_string().map(str::to_owned),
                interface_number: device.interface_number(),
                usage_page: device.usage_page(),
                usage: device.usage(),
            })
            .collect())
    }

    fn open(&mut self, info: &HidDeviceInfo) -> Result<Box<dyn HidDevice>> {
        let path = CString::new(info.path.clone())
            .map_err(|_| Error::Hid("device path contains a NUL byte".to_owned()))?;
        let device = self
            .api
            .open_path(&path)
            .map_err(|error| Error::Hid(error.to_string()))?;
        Ok(Box::new(HidApiDevice {
            device,
            info: info.clone(),
        }))
    }
}

struct HidApiDevice {
    device: hidapi::HidDevice,
    info: HidDeviceInfo,
}

impl HidDevice for HidApiDevice {
    fn info(&self) -> &HidDeviceInfo {
        &self.info
    }

    fn write_report(&mut self, report: &[u8]) -> Result<usize> {
        let mut buffer = Vec::with_capacity(report.len() + 1);
        buffer.push(REPORT_ID);
        buffer.extend_from_slice(report);
        self.device
            .write(&buffer)
            .map_err(|error| Error::Hid(error.to_string()))
    }

    fn read_report(&mut self, buffer: &mut [u8], timeout_ms: i32) -> Result<usize> {
        self.device
            .read_timeout(buffer, timeout_ms)
            .map_err(|error| Error::Hid(error.to_string()))
    }

    fn set_nonblocking(&mut self, enabled: bool) -> Result<()> {
        self.device
            .set_blocking_mode(!enabled)
            .map_err(|error| Error::Hid(error.to_string()))
    }
}
