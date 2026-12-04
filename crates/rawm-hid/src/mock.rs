//! Virtual RAWM devices used by unit tests and by `--mock`.
//!
//! A mock device implements the same request/response cycle as real hardware:
//! `QUERY` returns a configuration block, `CONFIG` applies one, `ACTION`
//! performs a device action and `NOTIFY` frames are queued for the host.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use rawm_protocol::buttons::MouseKeyMap;
use rawm_protocol::cmd::{CfgId, Cmd};
use rawm_protocol::color::Rgb;
use rawm_protocol::device::{DeviceModel, MODELS, Transport};
use rawm_protocol::frame::Frame;
use rawm_protocol::keyboard::{FirmwareVersion, HsFrame};
use rawm_protocol::mouse::MouseParam;
use rawm_protocol::notify::{self, NotifyEvent};

use crate::error::{Error, Result};
use crate::transport::{HidDevice, HidDeviceInfo, HidTransport};

/// Mutable state of a virtual device.
#[derive(Debug)]
pub struct MockDeviceState {
    /// Device descriptor.
    pub model: &'static DeviceModel,
    /// Current mouse parameters.
    pub param: MouseParam,
    /// Current button map.
    pub keys: MouseKeyMap,
    /// Reported firmware version.
    pub firmware: FirmwareVersion,
    /// Simulated battery voltage.
    pub battery_millivolts: u16,
    /// Simulated charging state.
    pub charging: bool,
    /// Simulated RSSI.
    pub rssi: i8,
    /// Active onboard slot.
    pub onboard_index: u8,
    /// Number of `SAVE_CONFIG_TO_FDS` actions received.
    pub flash_writes: u32,
    /// Number of `CONFIG` writes received.
    pub ram_writes: u32,
    /// Lighting mode.
    pub light_mode: u8,
    /// Lighting colour.
    pub light_color: Rgb,
    /// LED brightness.
    pub brightness: u8,
    /// Sleep timer in seconds.
    pub sleep_time: u16,
    pending: VecDeque<Vec<u8>>,
}

impl MockDeviceState {
    /// Creates the state of a virtual device for `model`.
    #[must_use]
    pub fn new(model: &'static DeviceModel) -> Self {
        Self {
            model,
            param: MouseParam::default(),
            keys: MouseKeyMap::default(),
            firmware: FirmwareVersion {
                major: 1,
                minor: 7,
                patch: 2,
            },
            battery_millivolts: 3996,
            charging: false,
            rssi: -42,
            onboard_index: 0,
            flash_writes: 0,
            ram_writes: 0,
            light_mode: 1,
            light_color: Rgb::new(0x1E, 0x90, 0xFF),
            brightness: 80,
            sleep_time: 300,
            pending: VecDeque::new(),
        }
    }

    /// Queues a `NOTIFY` frame for the host.
    pub fn push_notify(&mut self, event: &NotifyEvent) {
        let payload = encode_notify(event);
        self.enqueue(Cmd::Notify, payload);
    }

    /// Handles one inbound report from the host.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Protocol`] when the report is not a valid frame.
    pub fn handle_report(&mut self, report: &[u8]) -> Result<()> {
        // Keyboards speak the raw 32-byte `HS` protocol, not the `CMD`
        // envelope, so the handshake is answered before frame decoding.
        if report.first() == Some(&rawm_protocol::keyboard::HS_HANDSHAKE) {
            let reply = keyboard_handshake_reply(self.firmware);
            self.pending.push_back(reply.to_vec());
            return Ok(());
        }
        let frame = Frame::decode(report)?;
        match frame.cmd {
            Cmd::Query => {
                let cfg = frame
                    .cfg_id()
                    .ok_or(rawm_protocol::Error::PayloadTooShort {
                        expected: 1,
                        actual: 0,
                    })?;
                let payload = self.query_payload(cfg);
                self.enqueue(Cmd::QueryResult, payload);
            }
            Cmd::Config => {
                let cfg = frame
                    .cfg_id()
                    .ok_or(rawm_protocol::Error::PayloadTooShort {
                        expected: 1,
                        actual: 0,
                    })?;
                self.apply_config(cfg, &frame.payload[1..])?;
                self.ram_writes += 1;
                self.enqueue(Cmd::QueryResult, frame.payload.clone());
            }
            Cmd::Action => {
                let cfg = frame
                    .cfg_id()
                    .ok_or(rawm_protocol::Error::PayloadTooShort {
                        expected: 1,
                        actual: 0,
                    })?;
                self.apply_action(cfg);
                self.enqueue(Cmd::QueryResult, frame.payload.clone());
            }
            Cmd::Ping => self.enqueue(Cmd::Ping, Vec::new()),
            Cmd::QueryResult | Cmd::Notify => {}
        }
        Ok(())
    }

    /// Pops the next queued report.
    pub fn pop_report(&mut self) -> Option<Vec<u8>> {
        self.pending.pop_front()
    }

    fn enqueue(&mut self, cmd: Cmd, payload: Vec<u8>) {
        let frame = if self.model.transport.is_wireless() {
            Frame::routed(0, cmd, payload)
        } else {
            Frame::new(cmd, payload)
        };
        if let Ok(bytes) = frame.encode() {
            self.pending.push_back(bytes);
        }
    }

    fn query_payload(&self, cfg: CfgId) -> Vec<u8> {
        match cfg {
            CfgId::MouseParam => {
                let mut payload = vec![CfgId::MouseParam.as_u8()];
                payload.extend_from_slice(&self.param.to_bytes());
                payload
            }
            CfgId::MouseKey => {
                let mut payload = vec![CfgId::MouseKey.as_u8()];
                payload.extend_from_slice(&self.keys.to_bytes());
                payload
            }
            CfgId::Light => vec![
                CfgId::Light.as_u8(),
                self.light_mode,
                self.light_color.r,
                self.light_color.g,
                self.light_color.b,
            ],
            CfgId::Brightness => vec![CfgId::Brightness.as_u8(), self.brightness],
            CfgId::SleepTime => {
                let mut payload = vec![CfgId::SleepTime.as_u8()];
                payload.extend_from_slice(&self.sleep_time.to_le_bytes());
                payload
            }
            CfgId::Crc => {
                let crc = rawm_protocol::crc::crc16_ccitt_false(&self.param.to_bytes());
                let mut payload = vec![CfgId::Crc.as_u8()];
                payload.extend_from_slice(&crc.to_be_bytes());
                payload
            }
            other => vec![other.as_u8()],
        }
    }

    fn apply_config(&mut self, cfg: CfgId, data: &[u8]) -> Result<()> {
        match cfg {
            CfgId::MouseParam => self.param = MouseParam::from_bytes(data)?,
            CfgId::MouseKey => self.keys = MouseKeyMap::from_bytes(data)?,
            CfgId::Light => {
                if data.len() >= 4 {
                    self.light_mode = data[0];
                    self.light_color = Rgb::new(data[1], data[2], data[3]);
                }
            }
            CfgId::Brightness => {
                if let Some(level) = data.first() {
                    self.brightness = *level;
                }
            }
            CfgId::SleepTime => {
                if let [low, high, ..] = data {
                    self.sleep_time = u16::from_le_bytes([*low, *high]);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_action(&mut self, cfg: CfgId) {
        match cfg {
            CfgId::SaveConfigToFds => self.flash_writes += 1,
            CfgId::Restore => {
                self.param = MouseParam::default();
                self.keys = MouseKeyMap::default();
            }
            CfgId::ReadRssi => {
                let event = NotifyEvent::Rssi(self.rssi);
                self.push_notify(&event);
            }
            _ => {}
        }
    }
}

fn encode_notify(event: &NotifyEvent) -> Vec<u8> {
    match event {
        NotifyEvent::Cpi { x, y } => {
            let mut payload = vec![notify::NOTIFY_CPI];
            payload.extend_from_slice(&x.to_le_bytes());
            payload.extend_from_slice(&y.to_le_bytes());
            payload
        }
        NotifyEvent::PollingRate(rate) => {
            let mut payload = vec![notify::NOTIFY_POLLING];
            payload.extend_from_slice(&rate.to_le_bytes());
            payload
        }
        NotifyEvent::JsonInfo(text) => {
            let mut payload = vec![notify::NOTIFY_JSON_INFO];
            payload.extend_from_slice(text.as_bytes());
            payload
        }
        NotifyEvent::Battery {
            millivolts,
            charging,
        } => {
            let mut payload = vec![notify::NOTIFY_BATTERY];
            payload.extend_from_slice(&millivolts.to_le_bytes());
            payload.push(u8::from(*charging));
            payload
        }
        NotifyEvent::Rssi(value) => vec![notify::NOTIFY_RSSI, *value as u8],
        NotifyEvent::GlassMode(enabled) => vec![notify::NOTIFY_GLASS_MODE, u8::from(*enabled)],
        NotifyEvent::OnboardIndex(index) => vec![notify::NOTIFY_ONBOARD_INDEX, *index],
        NotifyEvent::Unknown { kind, data } => {
            let mut payload = vec![*kind];
            payload.extend_from_slice(data);
            payload
        }
    }
}

/// A transport backed by virtual devices.
pub struct MockTransport {
    devices: Vec<(HidDeviceInfo, Arc<Mutex<MockDeviceState>>)>,
}

impl MockTransport {
    /// Creates an empty transport.
    #[must_use]
    pub fn new() -> Self {
        Self {
            devices: Vec::new(),
        }
    }

    /// Creates a transport with one virtual device per known model.
    #[must_use]
    pub fn with_default_devices() -> Self {
        let mut transport = Self::new();
        for model in MODELS {
            transport.add_model(model);
        }
        transport
    }

    /// Adds a virtual device for `model`.
    pub fn add_model(&mut self, model: &'static DeviceModel) -> &mut Self {
        let info = HidDeviceInfo {
            path: format!("mock://{}", model.id),
            vendor_id: model.vid,
            product_id: model.pid,
            serial: Some(format!("MOCK-{}", model.id.to_uppercase())),
            manufacturer: Some("RAWM".to_owned()),
            product: Some(model.name.to_owned()),
            interface_number: model.itf_num,
            usage_page: 0xFF00,
            usage: 0x0001,
        };
        self.devices
            .push((info, Arc::new(Mutex::new(MockDeviceState::new(model)))));
        self
    }

    /// Returns the shared state of the device at `path`.
    #[must_use]
    pub fn state(&self, path: &str) -> Option<Arc<Mutex<MockDeviceState>>> {
        self.devices
            .iter()
            .find(|(info, _)| info.path == path)
            .map(|(_, state)| Arc::clone(state))
    }

    /// Queues a `NOTIFY` event on the device at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when no device matches `path`.
    pub fn push_notify(&self, path: &str, event: &NotifyEvent) -> Result<()> {
        let state = self
            .state(path)
            .ok_or_else(|| Error::NotFound(path.to_owned()))?;
        let mut guard = state
            .lock()
            .map_err(|_| Error::Hid("mock lock poisoned".to_owned()))?;
        guard.push_notify(event);
        Ok(())
    }
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::with_default_devices()
    }
}

impl HidTransport for MockTransport {
    fn enumerate(&mut self) -> Result<Vec<HidDeviceInfo>> {
        Ok(self.devices.iter().map(|(info, _)| info.clone()).collect())
    }

    fn open(&mut self, info: &HidDeviceInfo) -> Result<Box<dyn HidDevice>> {
        let state = self
            .state(&info.path)
            .ok_or_else(|| Error::NotFound(info.path.clone()))?;
        Ok(Box::new(MockDeviceHandle {
            info: info.clone(),
            state,
        }))
    }
}

struct MockDeviceHandle {
    info: HidDeviceInfo,
    state: Arc<Mutex<MockDeviceState>>,
}

impl HidDevice for MockDeviceHandle {
    fn info(&self) -> &HidDeviceInfo {
        &self.info
    }

    fn write_report(&mut self, report: &[u8]) -> Result<usize> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| Error::Hid("mock lock poisoned".to_owned()))?;
        guard.handle_report(report)?;
        Ok(report.len())
    }

    fn read_report(&mut self, buffer: &mut [u8], _timeout_ms: i32) -> Result<usize> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| Error::Hid("mock lock poisoned".to_owned()))?;
        match guard.pop_report() {
            Some(report) => {
                let len = report.len().min(buffer.len());
                buffer[..len].copy_from_slice(&report[..len]);
                Ok(len)
            }
            None => Ok(0),
        }
    }

    fn set_nonblocking(&mut self, _enabled: bool) -> Result<()> {
        Ok(())
    }
}

/// Builds the `HS` handshake reply of a virtual keyboard.
#[must_use]
pub fn keyboard_handshake_reply(version: FirmwareVersion) -> [u8; 32] {
    let mut frame = HsFrame::handshake();
    frame.bytes[1] = version.major;
    frame.bytes[2] = version.minor;
    frame.bytes[3] = version.patch;
    frame.bytes
}

/// Returns `true` when `model` is attached over a 2.4G receiver.
#[must_use]
pub fn is_wireless(model: &DeviceModel) -> bool {
    model.transport == Transport::Wireless24G
}

#[cfg(test)]
mod tests {
    use super::*;
    use rawm_protocol::device::find_model_by_id;

    fn open_mock(id: &str) -> (MockTransport, Box<dyn HidDevice>) {
        let model = find_model_by_id(id).expect("model");
        let mut transport = MockTransport::new();
        transport.add_model(model);
        let info = transport.enumerate().expect("enumerate").remove(0);
        let device = transport.open(&info).expect("open");
        (transport, device)
    }

    fn round_trip(device: &mut Box<dyn HidDevice>, frame: &Frame) -> Frame {
        let encoded = frame.encode().expect("encode");
        device.write_report(&encoded).expect("write");
        let mut buffer = [0u8; 64];
        let len = device.read_report(&mut buffer, 10).expect("read");
        assert!(len > 0, "device produced no reply");
        Frame::decode(&buffer[..len]).expect("decode")
    }

    #[test]
    fn query_returns_the_default_parameters() {
        let (_transport, mut device) = open_mock("sa-mh01-wired");
        let reply = round_trip(&mut device, &Frame::query(None, CfgId::MouseParam));
        assert_eq!(reply.cmd, Cmd::QueryResult);
        let param = MouseParam::from_bytes(&reply.payload[1..]).expect("parse");
        assert_eq!(param, MouseParam::default());
    }

    #[test]
    fn config_is_applied_and_echoed() {
        let (_transport, mut device) = open_mock("sa-mh01-wired");
        let param = MouseParam {
            dpi_x: 3200,
            dpi_y: 3200,
            ..MouseParam::default()
        };
        let frame = Frame::config(None, CfgId::MouseParam, &param.to_bytes());
        let reply = round_trip(&mut device, &frame);
        assert_eq!(reply.cmd, Cmd::QueryResult);
        let echoed = MouseParam::from_bytes(&reply.payload[1..]).expect("parse");
        assert_eq!(echoed.dpi_x, 3200);
    }

    #[test]
    fn wireless_device_routes_replies_through_channel_zero() {
        let (_transport, mut device) = open_mock("sa-mh01-24g");
        let reply = round_trip(&mut device, &Frame::query(None, CfgId::MouseParam));
        assert_eq!(reply.channel, Some(0));
    }

    #[test]
    fn flash_writes_are_counted_separately_from_ram_writes() {
        let (transport, mut device) = open_mock("sa-mh01-wired");
        let frame = Frame::config(None, CfgId::MouseParam, &MouseParam::default().to_bytes());
        round_trip(&mut device, &frame);
        round_trip(&mut device, &Frame::action(None, CfgId::SaveConfigToFds));
        let state = transport.state("mock://sa-mh01-wired").expect("state");
        let guard = state.lock().expect("lock");
        assert_eq!(guard.ram_writes, 1);
        assert_eq!(guard.flash_writes, 1);
    }

    #[test]
    fn notify_events_are_delivered() {
        let (transport, mut device) = open_mock("sa-mh01-wired");
        transport
            .push_notify(
                "mock://sa-mh01-wired",
                &NotifyEvent::Battery {
                    millivolts: 3996,
                    charging: true,
                },
            )
            .expect("push");
        let mut buffer = [0u8; 64];
        let len = device.read_report(&mut buffer, 10).expect("read");
        let frame = Frame::decode(&buffer[..len]).expect("decode");
        assert_eq!(frame.cmd, Cmd::Notify);
        assert_eq!(
            notify::parse(&frame.payload).expect("parse"),
            NotifyEvent::Battery {
                millivolts: 3996,
                charging: true
            }
        );
    }

    #[test]
    fn restore_resets_the_parameters() {
        let (transport, mut device) = open_mock("sa-mh01-wired");
        let param = MouseParam {
            dpi_x: 6400,
            ..MouseParam::default()
        };
        round_trip(
            &mut device,
            &Frame::config(None, CfgId::MouseParam, &param.to_bytes()),
        );
        round_trip(&mut device, &Frame::action(None, CfgId::Restore));
        let state = transport.state("mock://sa-mh01-wired").expect("state");
        assert_eq!(state.lock().expect("lock").param, MouseParam::default());
    }

    #[test]
    fn keyboard_handshake_reply_carries_the_version() {
        let reply = keyboard_handshake_reply(FirmwareVersion {
            major: 2,
            minor: 1,
            patch: 0,
        });
        let frame = HsFrame::from_slice(&reply).expect("frame");
        assert_eq!(
            frame.firmware_version(),
            Some(FirmwareVersion {
                major: 2,
                minor: 1,
                patch: 0
            })
        );
    }

    #[test]
    fn wireless_helper_matches_the_model() {
        assert!(is_wireless(find_model_by_id("sa-mh01-24g").expect("model")));
        assert!(!is_wireless(
            find_model_by_id("sa-mh01-wired").expect("model")
        ));
    }
}
