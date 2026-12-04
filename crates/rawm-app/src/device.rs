//! A live device session: an open HID handle plus its cached configuration.

use std::time::{Duration, Instant};

use rawm_hid::{HidDevice, HidDeviceInfo, HidTransport};
use rawm_protocol::buttons::MouseKeyMap;
use rawm_protocol::cmd::{CfgId, Cmd};
use rawm_protocol::device::DeviceModel;
use rawm_protocol::frame::Frame;
use rawm_protocol::keyboard::{FirmwareVersion, HsFrame};
use rawm_protocol::mouse::MouseParam;
use rawm_protocol::notify::{self, NotifyEvent};

use crate::error::{Error, Result};
use crate::ipc::DeviceSnapshot;

/// Delay before a manual edit is persisted to flash.
pub const FLASH_DEBOUNCE: Duration = Duration::from_millis(1200);

/// A connected device.
pub struct DeviceSession {
    /// Descriptor of the open device.
    pub info: HidDeviceInfo,
    /// Model descriptor.
    pub model: &'static DeviceModel,
    device: Box<dyn HidDevice>,
    /// Cached mouse parameters.
    pub param: MouseParam,
    /// Cached button map.
    pub keys: MouseKeyMap,
    /// Firmware version, when the device reported one.
    pub firmware: Option<FirmwareVersion>,
    /// Battery percentage, when the device reported one.
    pub battery_percent: Option<u8>,
    /// Whether the device reports charging.
    pub charging: bool,
    /// Receiver RSSI, when known.
    pub rssi: Option<i8>,
    /// Active onboard slot.
    pub onboard_index: u8,
    /// Deadline after which a manual edit is written to flash.
    pub flash_deadline: Option<Instant>,
}

impl DeviceSession {
    /// Opens a device and reads its current configuration.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the device is not a known RAWM model or the
    /// open fails.
    pub fn open(transport: &mut dyn HidTransport, info: HidDeviceInfo) -> Result<Self> {
        let model = info.model().ok_or(rawm_hid::Error::NotRawm)?;
        let device = transport.open(&info)?;
        let mut session = Self {
            info,
            model,
            device,
            param: MouseParam::default(),
            keys: MouseKeyMap::default(),
            firmware: None,
            battery_percent: None,
            charging: false,
            rssi: None,
            onboard_index: 0,
            flash_deadline: None,
        };
        session.refresh()?;
        Ok(session)
    }

    /// Re-reads the configuration from the device.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the device does not answer.
    pub fn refresh(&mut self) -> Result<()> {
        if self.model.kind == rawm_protocol::device::DeviceKind::Keyboard {
            self.handshake()?;
            return Ok(());
        }
        let reply = self.request(&Frame::query(None, CfgId::MouseParam))?;
        if reply.payload.len() > 1 {
            self.param = MouseParam::from_bytes(&reply.payload[1..])?;
        }
        let reply = self.request(&Frame::query(None, CfgId::MouseKey))?;
        if reply.payload.len() > 1 {
            self.keys = MouseKeyMap::from_bytes(&reply.payload[1..])?;
        }
        Ok(())
    }

    fn handshake(&mut self) -> Result<()> {
        let frame = HsFrame::handshake();
        self.device.write_report(&frame.bytes)?;
        let mut buffer = [0u8; 64];
        let read = self.device.read_report(&mut buffer, 250)?;
        if read >= 4
            && let Ok(reply) = HsFrame::from_slice(&buffer[..read])
        {
            self.firmware = reply.firmware_version();
        }
        Ok(())
    }

    fn request(&mut self, frame: &Frame) -> Result<Frame> {
        let encoded = frame.encode()?;
        self.device.write_report(&encoded)?;
        let mut buffer = [0u8; 64];
        let read = self.device.read_report(&mut buffer, 500)?;
        if read == 0 {
            return Err(Error::Ipc("device did not answer".to_owned()));
        }
        Ok(Frame::decode(&buffer[..read])?)
    }

    /// Writes mouse parameters to device RAM.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the write fails.
    pub fn write_param(&mut self, param: MouseParam) -> Result<()> {
        let frame = Frame::config(None, CfgId::MouseParam, &param.to_bytes());
        self.request(&frame)?;
        self.param = param;
        Ok(())
    }

    /// Writes the button map to device RAM.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the write fails.
    pub fn write_keys(&mut self, keys: MouseKeyMap) -> Result<()> {
        let frame = Frame::config(None, CfgId::MouseKey, &keys.to_bytes());
        self.request(&frame)?;
        self.keys = keys;
        Ok(())
    }

    /// Sends `SAVE_CONFIG_TO_FDS (0x34)`.
    ///
    /// This is the only flash write in the codebase and must only be called
    /// under the policy documented in `docs/protocol/onboard-slots.md`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the action fails.
    pub fn save_to_flash(&mut self) -> Result<()> {
        self.request(&Frame::action(None, CfgId::SaveConfigToFds))?;
        self.flash_deadline = None;
        Ok(())
    }

    /// Sends `RESTORE (0x35)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the action fails.
    pub fn restore(&mut self) -> Result<()> {
        self.request(&Frame::action(None, CfgId::Restore))?;
        self.refresh()
    }

    /// Sends `REBOOT (0x33)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the action fails.
    pub fn reboot(&mut self) -> Result<()> {
        self.request(&Frame::action(None, CfgId::Reboot))?;
        Ok(())
    }

    /// Reads one pending report without blocking.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the read fails.
    pub fn poll(&mut self) -> Result<Option<NotifyEvent>> {
        let mut buffer = [0u8; 64];
        let read = self.device.read_report(&mut buffer, 0)?;
        if read == 0 {
            return Ok(None);
        }
        let frame = Frame::decode(&buffer[..read])?;
        if frame.cmd != Cmd::Notify {
            return Ok(None);
        }
        let event = notify::parse(&frame.payload)?;
        self.apply_notify(&event);
        Ok(Some(event))
    }

    fn apply_notify(&mut self, event: &NotifyEvent) {
        match event {
            NotifyEvent::Cpi { x, y } => {
                self.param.dpi_x = *x;
                self.param.dpi_y = *y;
            }
            NotifyEvent::PollingRate(rate) => self.param.polling_rate = *rate,
            NotifyEvent::Battery {
                millivolts,
                charging,
            } => {
                self.battery_percent = Some(notify::battery_percent(*millivolts));
                self.charging = *charging;
            }
            NotifyEvent::Rssi(value) => self.rssi = Some(*value),
            NotifyEvent::GlassMode(enabled) => self.param.glass_mode = *enabled,
            NotifyEvent::OnboardIndex(index) => self.onboard_index = *index,
            NotifyEvent::JsonInfo(_) | NotifyEvent::Unknown { .. } => {}
        }
    }

    /// Returns a snapshot for the UI.
    #[must_use]
    pub fn snapshot(&self) -> DeviceSnapshot {
        DeviceSnapshot {
            id: self.info.stable_id(),
            model_id: self.model.id.to_owned(),
            model_name: self.model.name.to_owned(),
            kind: self.model.kind,
            transport: self.model.transport,
            firmware: self.firmware.map(|version| version.to_string()),
            battery_percent: self.battery_percent,
            charging: self.charging,
            rssi: self.rssi,
            dpi_x: self.param.dpi_x,
            dpi_y: self.param.dpi_y,
            polling_rate: self.param.polling_rate,
            onboard_index: self.onboard_index,
            connected: true,
        }
    }
}
