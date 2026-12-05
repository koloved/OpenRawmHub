//! A live device session: an open HID handle plus its cached configuration.

use std::time::{Duration, Instant};

use rawm_hid::{HidDevice, HidDeviceInfo, HidTransport};
use rawm_protocol::buttons::MouseKeyMap;
use rawm_protocol::cmd::{CfgId, Cmd};
use rawm_protocol::device::DeviceModel;
use rawm_protocol::frame::{Frame, Reassembler, chunk_reports};
use rawm_protocol::info::DeviceInfo;
use rawm_protocol::keyboard::HsFrame;
use rawm_protocol::mouse::MouseParam;
use rawm_protocol::notify::{self, NotifyEvent};
use rawm_protocol::report::{Inbound, parse_report};

use crate::error::{Error, Result};
use crate::ipc::DeviceSnapshot;

/// Delay before a manual edit is persisted to flash.
pub const FLASH_DEBOUNCE: Duration = Duration::from_millis(1200);

/// How long to wait for one device information answer.
///
/// Kept short: the daemon scans several interfaces at startup and a slow
/// timeout there is what made the window feel like it took seconds to open.
const QUERY_TIMEOUT: Duration = Duration::from_millis(1200);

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
    /// The device information object.
    pub device_info: DeviceInfo,
    /// Firmware revision string.
    pub firmware: Option<String>,
    /// Battery percentage.
    pub battery_percent: Option<u8>,
    /// Whether the device reports charging.
    pub charging: bool,
    /// Receiver RSSI.
    pub rssi: Option<u8>,
    /// Active onboard slot.
    pub onboard_index: u8,
    /// Deadline after which a manual edit is written to flash.
    pub flash_deadline: Option<Instant>,
    reassembler: Reassembler,
    info_text: String,
    channel: Option<u8>,
    crc: bool,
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
            device_info: DeviceInfo::default(),
            firmware: None,
            battery_percent: None,
            charging: false,
            rssi: None,
            onboard_index: 0,
            flash_deadline: None,
            reassembler: Reassembler::new(),
            info_text: String::new(),
            channel: None,
            crc: false,
        };
        session.refresh()?;
        Ok(session)
    }

    /// Re-reads the device information.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the device does not answer.
    pub fn refresh(&mut self) -> Result<()> {
        if self.model.kind == rawm_protocol::device::DeviceKind::Keyboard {
            self.handshake()?;
            return Ok(());
        }
        self.query_once()?;
        if self.model.transport.is_wireless() && self.channel.is_none() {
            // A dongle answers first; ask the paired device on channel 0.
            self.channel = Some(0);
            self.info_text.clear();
            self.reassembler.clear();
            if self.query_once().is_err() {
                // No paired device answered; keep the dongle information.
                self.channel = None;
            }
        }
        Ok(())
    }

    fn query_once(&mut self) -> Result<()> {
        // A previous answer must not be mistaken for this one.
        self.info_text.clear();
        self.reassembler.clear();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        // The vendor retries the query every 700 ms, up to three times.
        for _ in 0..2 {
            self.send_frame(&Frame::query(timestamp))?;
            let deadline = Instant::now() + QUERY_TIMEOUT;
            while Instant::now() < deadline {
                let _ = self.read_frame(1)?;
                if let Some(info) = self.take_info() {
                    self.accept_info(info);
                    return Ok(());
                }
            }
        }
        Err(Error::Ipc("device did not answer the query".to_owned()))
    }

    fn take_info(&mut self) -> Option<DeviceInfo> {
        // The stream interleaves several JSON objects and notify frames, so
        // scan for a balanced object instead of taking the first `{` and the
        // last `}`.
        let text = self.info_text.clone();
        let mut search = 0;
        let mut best: Option<DeviceInfo> = None;
        while let Some(offset) = text[search..].find('{') {
            let open = search + offset;
            let mut depth = 0i32;
            let mut in_string = false;
            let mut escape = false;
            for (index, character) in text[open..].char_indices() {
                if in_string {
                    if escape {
                        escape = false;
                    } else if character == '\\' {
                        escape = true;
                    } else if character == '"' {
                        in_string = false;
                    }
                    continue;
                }
                match character {
                    '"' => in_string = true,
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            let candidate = &text[open..=open + index];
                            if let Ok(info) = DeviceInfo::parse(candidate)
                                && info.looks_like_info()
                            {
                                // Keep scanning: a later copy is the most
                                // recent answer and is never truncated.
                                best = Some(info);
                            }
                            break;
                        }
                    }
                    _ => {}
                }
            }
            search = open + 1;
        }
        if best.is_some() {
            return best;
        }
        // The wired firmware interleaves retransmissions, so fall back to the
        // field-wise recovery the vendor uses.
        DeviceInfo::recover(&text)
    }

    fn accept_info(&mut self, info: DeviceInfo) {
        self.firmware = info.firmware().map(str::to_owned);
        self.battery_percent = info.battery_percent();
        self.charging = info.is_charging();
        self.crc = info.requires_crc();
        self.onboard_index = info.oci.and_then(|v| u8::try_from(v).ok()).unwrap_or(0);
        if let Some(cpi) = info.cpi {
            self.param.cpi_x = u16::try_from(cpi).unwrap_or(self.param.cpi_x);
            self.param.cpi_y = self.param.cpi_x;
        }
        if let Some(polling) = info.polling {
            self.param.polling_rate = u16::try_from(polling).unwrap_or(self.param.polling_rate);
        }
        if let Some(lod) = info.lod {
            self.param.lod = u8::try_from(lod).unwrap_or(self.param.lod);
        }
        if let Some(ms) = info.ms {
            self.param.motion_sync = ms != 0;
        }
        if let Some(rctrl) = info.rctrl {
            self.param.ripple_control = rctrl != 0;
        }
        if let Some(snapping) = info.as_ {
            self.param.angle_snapping = snapping != 0;
        }
        if let Some(pm) = info.pm {
            self.param.power_mode = u8::try_from(pm).unwrap_or(self.param.power_mode);
        }
        if let Some(at) = info.at {
            self.param.angle_tuning = u8::try_from(at).unwrap_or(self.param.angle_tuning);
        }
        if info.cpi_levels.is_some() {
            self.param.dpi_levels = info.dpi_stages();
        }
        self.device_info = info;
    }

    fn handshake(&mut self) -> Result<()> {
        let frame = HsFrame::handshake();
        self.device.write_report(&frame.bytes)?;
        let mut buffer = [0u8; 64];
        let read = self.device.read_report(&mut buffer, 250)?;
        if read >= 4
            && let Ok(reply) = HsFrame::from_slice(&buffer[..read])
        {
            self.firmware = reply.firmware_version().map(|version| version.to_string());
        }
        Ok(())
    }

    fn send_frame(&mut self, frame: &Frame) -> Result<()> {
        let body = if self.crc {
            frame.wrap_crc()?
        } else {
            frame.encode()?
        };
        for report in chunk_reports(&body, self.channel, self.model.report_len) {
            self.device.write_report(&report)?;
        }
        Ok(())
    }

    fn read_frame(&mut self, timeout_ms: i32) -> Result<Option<Frame>> {
        let mut buffer = [0u8; 128];
        let read = self.device.read_report(&mut buffer, timeout_ms)?;
        if read == 0 {
            return Ok(None);
        }
        match parse_report(&buffer[..read]) {
            Inbound::Chunk { data, .. } | Inbound::Wired(data) => {
                self.reassembler.push(data);
                let text = String::from_utf8_lossy(data);
                if !text.is_empty() {
                    self.info_text.push_str(&text);
                    if self.info_text.len() > 65536 {
                        let keep = self.info_text.len() - 32768;
                        self.info_text.drain(..keep);
                    }
                }
            }
            Inbound::BufferSize | Inbound::Unknown(_) => return Ok(None),
        }
        Ok(self.reassembler.next_frame())
    }

    /// Writes mouse parameters to device RAM.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the write fails.
    pub fn write_param(&mut self, param: MouseParam) -> Result<()> {
        self.send_frame(&Frame::config(CfgId::MouseParam, &param.to_bytes()))?;
        self.param = param;
        Ok(())
    }

    /// Writes the button map to device RAM.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the write fails.
    pub fn write_keys(&mut self, keys: MouseKeyMap) -> Result<()> {
        self.send_frame(&Frame::config(CfgId::MouseKey, &keys.to_bytes()))?;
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
        self.send_frame(&Frame::action(CfgId::SaveConfigToFds, 0))?;
        self.flash_deadline = None;
        Ok(())
    }

    /// Sends `RESTORE (0x35)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the action fails.
    pub fn restore(&mut self) -> Result<()> {
        self.send_frame(&Frame::action(CfgId::Restore, 0))?;
        self.refresh()
    }

    /// Sends `REBOOT (0x33)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the action fails.
    pub fn reboot(&mut self) -> Result<()> {
        self.send_frame(&Frame::action(CfgId::Reboot, 0))?;
        Ok(())
    }

    /// Sends `READ_RSSI (0x42)` and waits for the `NOTIFY 0x1C` answer.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the action cannot be sent.
    pub fn read_rssi(&mut self) -> Result<Option<u8>> {
        self.send_frame(&Frame::action(CfgId::ReadRssi, 0))?;
        let deadline = Instant::now() + Duration::from_millis(800);
        while Instant::now() < deadline {
            if let Some(NotifyEvent::Rssi(value)) = self.poll()? {
                self.rssi = Some(value);
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    /// Reads one pending report without blocking.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Hid`] when the read fails.
    pub fn poll(&mut self) -> Result<Option<NotifyEvent>> {
        let Some(frame) = self.read_frame(0)? else {
            return Ok(None);
        };
        if frame.cmd != Cmd::Notify {
            return Ok(None);
        }
        let event = notify::parse(&frame.payload)?;
        self.apply_notify(&event);
        Ok(Some(event))
    }

    fn apply_notify(&mut self, event: &NotifyEvent) {
        match event {
            NotifyEvent::Cpi(value) => {
                let cpi = u16::try_from(*value).unwrap_or(self.param.cpi_x);
                self.param.cpi_x = cpi;
                self.param.cpi_y = cpi;
            }
            NotifyEvent::Polling(rate) => self.param.polling_rate = *rate,
            NotifyEvent::Battery { percent, charging } => {
                self.battery_percent = Some(*percent);
                self.charging = *charging;
            }
            NotifyEvent::Rssi(value) => self.rssi = Some(*value),
            NotifyEvent::OnboardIndex(index) => self.onboard_index = *index,
            NotifyEvent::Info(text) => {
                self.info_text.push_str(text);
                if let Some(info) = self.take_info() {
                    self.accept_info(info);
                }
            }
            NotifyEvent::Other { .. } => {}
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
            firmware: self.firmware.clone(),
            battery_percent: self.battery_percent,
            charging: self.charging,
            rssi: self.rssi,
            dpi_x: self.param.cpi_x,
            dpi_y: self.param.cpi_y,
            polling_rate: self.param.polling_rate,
            onboard_index: self.onboard_index,
            connected: true,
        }
    }

    /// Returns the raw byte stream accumulated while waiting for the query
    /// answer. Used by `--probe` to diagnose a device that answers partially.
    #[must_use]
    pub fn raw_stream(&self) -> &str {
        &self.info_text
    }
}
