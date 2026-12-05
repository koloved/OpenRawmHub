//! Virtual RAWM devices used by unit tests and by `--mock`.
//!
//! A mock device speaks the confirmed `CMD` protocol: it reassembles inbound
//! frames from the chunked report envelope, answers `QUERY` with the device
//! information JSON, applies `CONFIG` blocks and counts `ACTION` requests.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use rawm_protocol::buttons::{MouseKeyMap, decode_key_config_payload};
use rawm_protocol::cmd::{CfgId, Cmd};
use rawm_protocol::device::{DeviceKind, DeviceModel, MODELS, Transport};
use rawm_protocol::frame::{Frame, Reassembler, chunk_reports};
use rawm_protocol::info::DeviceInfo;
use rawm_protocol::keyboard::{FirmwareVersion, HsFrame};
use rawm_protocol::mouse::MouseParam;
use rawm_protocol::notify::{self, NotifyEvent};
use rawm_protocol::report::{Inbound, parse_report};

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
    /// Simulated battery percentage.
    pub battery_percent: u8,
    /// Simulated charging state.
    pub charging: bool,
    /// Simulated RSSI.
    pub rssi: u8,
    /// Active onboard slot.
    pub onboard_index: u8,
    /// Per-slot stored keymaps when `0x34` Start/Commit writes to flash.
    pub flash_slots: [MouseKeyMap; 4],
    /// Pending `0x34` flash transaction slot, if started.
    pub flash_tx_slot: Option<u8>,
    /// Whether `info_json` advertises `crc: 1` and verifies `0x24` wrappers.
    pub crc_required: bool,
    /// Number of `SAVE_CONFIG_TO_FDS` commits received.
    pub flash_writes: u32,
    /// Number of `CONFIG` writes received.
    pub ram_writes: u32,
    /// Lighting byte.
    pub light_byte: u8,
    /// LED brightness.
    pub brightness: u8,
    /// Sleep timer in seconds.
    pub sleep_time: u16,
    pending: VecDeque<Vec<u8>>,
    reassembler: Reassembler,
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
            battery_percent: 85,
            charging: false,
            rssi: 0xD8,
            onboard_index: 0,
            flash_slots: [MouseKeyMap::default(); 4],
            flash_tx_slot: None,
            crc_required: false,
            flash_writes: 0,
            ram_writes: 0,
            light_byte: 0,
            brightness: 80,
            sleep_time: 300,
            pending: VecDeque::new(),
            reassembler: Reassembler::lenient(),
        }
    }

    /// Queues a `NOTIFY` frame for the host.
    pub fn push_notify(&mut self, event: &NotifyEvent) {
        let payload = encode_notify(event);
        self.respond(Cmd::Notify, payload);
    }

    /// Handles one inbound report from the host.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Protocol`] when a frame cannot be decoded.
    pub fn handle_report(&mut self, report: &[u8]) -> Result<()> {
        // Keyboards speak the raw 32-byte `HS` protocol, not the `CMD`
        // envelope, so the handshake is answered before frame decoding.
        if report.first() == Some(&rawm_protocol::keyboard::HS_HANDSHAKE) {
            let reply = keyboard_handshake_reply(self.firmware);
            self.pending.push_back(reply.to_vec());
            return Ok(());
        }
        match parse_report(report) {
            Inbound::Chunk { data, .. } | Inbound::Wired(data) => self.reassembler.push(data),
            Inbound::BufferSize | Inbound::Unknown(_) => return Ok(()),
        }
        while let Some(frame) = self.reassembler.next_frame() {
            self.handle_frame(frame)?;
        }
        Ok(())
    }

    /// Pops the next queued report.
    pub fn pop_report(&mut self) -> Option<Vec<u8>> {
        self.pending.pop_front()
    }

    fn handle_frame(&mut self, frame: Frame) -> Result<()> {
        let frame = if frame.cmd == Cmd::Config && frame.cfg_id() == Some(CfgId::Crc) {
            Frame::unwrap_crc_payload(&frame.payload[1..])?
        } else {
            frame
        };
        match frame.cmd {
            Cmd::Query => {
                let text = self.info_json();
                self.respond(Cmd::QueryResult, text.into_bytes());
                if self.model.kind == DeviceKind::Mouse {
                    self.push_mouse_config_stream();
                }
            }
            Cmd::Config => {
                if let Some(cfg) = frame.cfg_id() {
                    self.apply_config(cfg, &frame.payload[1..])?;
                    self.ram_writes += 1;
                    // Acknowledge with the configuration identifier; echoing the
                    // whole block would look like a malformed query result to
                    // the frame scanner.
                    self.respond(Cmd::Config, vec![cfg.as_u8()]);
                }
            }
            Cmd::Action => {
                if let Some(cfg) = frame.cfg_id() {
                    self.respond(Cmd::Action, vec![cfg.as_u8()]);
                    self.apply_action(cfg, &frame.payload[1..]);
                }
            }
            Cmd::Ping => self.respond(Cmd::Ping, Vec::new()),
            Cmd::QueryResult | Cmd::Notify | Cmd::Other(_) => {}
        }
        Ok(())
    }

    fn push_mouse_config_stream(&mut self) {
        let slot = self.onboard_index;
        self.push_notify(&NotifyEvent::MouseConfigStart { slot });
        let count = usize::from(self.model.caps.buttons).min(rawm_protocol::buttons::MAX_BUTTONS);
        for key_frame in self.keys.to_config_frames(count, 50, false) {
            if let Ok(raw_frame) = key_frame.encode() {
                self.push_notify(&NotifyEvent::MouseConfigEntry { raw_frame });
            }
        }
        self.push_notify(&NotifyEvent::MouseConfigEnd);
    }

    fn respond(&mut self, cmd: Cmd, payload: Vec<u8>) {
        let frame = Frame::new(cmd, payload);
        let Ok(body) = frame.encode() else {
            return;
        };
        let channel = if self.model.transport.is_wireless() {
            Some(0)
        } else {
            None
        };
        for report in chunk_reports(&body, channel, self.model.report_len) {
            self.pending.push_back(report);
        }
    }

    fn info_json(&self) -> String {
        let info = DeviceInfo {
            revision: Some(self.firmware.to_string()),
            revision_code: Some(
                u32::from(self.firmware.major) * 100 + u32::from(self.firmware.minor),
            ),
            device_name: Some(self.model.name.to_owned()),
            product_id: Some(u32::from(self.model.pid)),
            vendor_id: Some(u32::from(self.model.vid)),
            battery: Some(u32::from(self.battery_percent)),
            charging: Some(u32::from(self.charging)),
            cpi: Some(u32::from(self.param.cpi_x)),
            cpi_levels: Some(self.param.dpi_levels.to_vec()),
            cpi_level_colors: Some(
                self.param
                    .level_colors
                    .iter()
                    .map(|c| u32::from(*c))
                    .collect(),
            ),
            polling: Some(u32::from(self.param.polling_rate)),
            light: Some(u32::from(self.light_byte)),
            lod: Some(u32::from(self.param.lod)),
            ms: Some(u32::from(self.param.motion_sync)),
            at: Some(i32::from(self.param.angle_tuning)),
            pm: Some(u32::from(self.param.power_mode)),
            kd: Some(
                self.param
                    .key_delays
                    .iter()
                    .map(|d| u32::from(*d))
                    .collect(),
            ),
            ocn: Some(u32::from(self.model.caps.onboard_slots)),
            oci: Some(u32::from(self.onboard_index)),
            ocs: Some(
                self.param
                    .onboard_status
                    .iter()
                    .map(|s| u32::from(*s))
                    .collect(),
            ),
            st: Some(u32::from(self.sleep_time)),
            rctrl: Some(u32::from(self.param.ripple_control)),
            as_: Some(u32::from(self.param.angle_snapping)),
            top: Some(u32::from(self.param.tx_output_power)),
            atp: Some(u32::from(self.param.auto_tx_power)),
            sst: Some("PAW3395".to_owned()),
            ob: Some(u32::from(self.param.onboard)),
            crc: Some(u32::from(self.crc_required)),
            ..DeviceInfo::default()
        };
        serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_owned())
    }

    fn apply_config(&mut self, cfg: CfgId, data: &[u8]) -> Result<()> {
        match cfg {
            CfgId::Reset => self.keys = MouseKeyMap::default(),
            CfgId::MouseParam => self.param = MouseParam::from_bytes(data)?,
            CfgId::MouseKey | CfgId::MouseFunction => {
                if let Some((triggers, action)) = decode_key_config_payload(cfg, data, 50)? {
                    self.keys.apply_wire_binding(&triggers, action);
                }
            }
            CfgId::Macro | CfgId::MacroAppend => {
                let _ = rawm_protocol::macros::decode_macro_payload(data)?;
            }
            CfgId::Light => {
                if let Some(value) = data.first() {
                    self.light_byte = *value;
                }
            }
            CfgId::Brightness => {
                if let Some(value) = data.first() {
                    self.brightness = *value;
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

    fn apply_action(&mut self, cfg: CfgId, data: &[u8]) {
        match cfg {
            CfgId::SaveConfigToFds => {
                let value = if data.len() >= 4 {
                    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
                } else {
                    0
                };
                let op = (value & 0xFF) as u8;
                let arg = ((value >> 8) & 0xFF) as u8;
                if op == 1 {
                    self.flash_tx_slot = Some(arg);
                } else {
                    let slot = self.flash_tx_slot.take().unwrap_or(self.onboard_index);
                    if let Some(target) = self.flash_slots.get_mut(usize::from(slot)) {
                        *target = self.keys;
                    }
                    self.flash_writes += 1;
                    if arg == 0 {
                        self.onboard_index = slot;
                        self.push_notify(&NotifyEvent::OnboardIndex(slot));
                        self.push_mouse_config_stream();
                    }
                }
            }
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
        NotifyEvent::Cpi(value) => {
            let mut payload = vec![notify::NOTIFY_CPI];
            payload.extend_from_slice(&value.to_le_bytes());
            payload
        }
        NotifyEvent::Polling(rate) => {
            let mut payload = vec![notify::NOTIFY_POLLING];
            payload.extend_from_slice(&rate.to_le_bytes());
            payload
        }
        NotifyEvent::Info(text) => {
            let mut payload = vec![notify::NOTIFY_INFO];
            payload.extend_from_slice(text.as_bytes());
            payload
        }
        NotifyEvent::Battery { percent, charging } => {
            vec![notify::NOTIFY_BATTERY, *percent, u8::from(*charging)]
        }
        NotifyEvent::Rssi(value) => vec![notify::NOTIFY_RSSI, *value],
        NotifyEvent::MouseConfigStart { slot } => vec![notify::NOTIFY_MOUSE_CONFIG, *slot],
        NotifyEvent::MouseConfigEntry { raw_frame } => {
            let mut payload = vec![notify::NOTIFY_MOUSE_CONFIG];
            payload.extend_from_slice(raw_frame);
            payload
        }
        NotifyEvent::MouseConfigEnd => vec![notify::NOTIFY_MOUSE_CONFIG, 0xFF],
        NotifyEvent::OnboardIndex(index) => vec![notify::NOTIFY_ONBOARD_INDEX, *index],
        NotifyEvent::OnboardStatus(bytes) => {
            let mut payload = vec![notify::NOTIFY_ONBOARD_STATUS];
            payload.extend_from_slice(bytes);
            payload
        }
        NotifyEvent::Other { kind, data } => {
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
            usage_page: model.usage_page,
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
        let body = frame.encode().expect("encode");
        for report in chunk_reports(&body, None, 64) {
            device.write_report(&report).expect("write");
        }
        let mut reassembler = Reassembler::new();
        for _ in 0..8 {
            let mut buffer = [0u8; 64];
            let len = device.read_report(&mut buffer, 10).expect("read");
            if len == 0 {
                break;
            }
            if let Inbound::Chunk { data, .. } = parse_report(&buffer[..len]) {
                reassembler.push(data);
            }
            if let Some(frame) = reassembler.next_frame() {
                return frame;
            }
        }
        panic!("device produced no complete frame");
    }

    #[test]
    fn query_returns_the_device_info() {
        let (_transport, mut device) = open_mock("sa-mh01-wired");
        let reply = round_trip(&mut device, &Frame::query(0));
        assert_eq!(reply.cmd, Cmd::QueryResult);
        let text = String::from_utf8(reply.payload).expect("utf8");
        let info = DeviceInfo::parse(&text).expect("json");
        assert_eq!(info.firmware(), Some("1.7.2"));
        assert_eq!(info.cpi, Some(800));
        assert_eq!(info.polling, Some(1000));
    }

    #[test]
    fn config_is_applied_and_echoed() {
        let (transport, mut device) = open_mock("sa-mh01-wired");
        let param = MouseParam {
            cpi_x: 3200,
            ..MouseParam::default()
        };
        let reply = round_trip(
            &mut device,
            &Frame::config(CfgId::MouseParam, &param.to_bytes()),
        );
        assert_eq!(reply.cmd, Cmd::Config);
        assert_eq!(reply.payload, vec![CfgId::MouseParam.as_u8()]);
        let state = transport.state("mock://sa-mh01-wired").expect("state");
        assert_eq!(state.lock().expect("lock").param.cpi_x, 3200);
    }

    #[test]
    fn flash_writes_are_counted_separately_from_ram_writes() {
        let (transport, mut device) = open_mock("sa-mh01-wired");
        round_trip(
            &mut device,
            &Frame::config(CfgId::MouseParam, &MouseParam::default().to_bytes()),
        );
        round_trip(&mut device, &Frame::action(CfgId::SaveConfigToFds, 0));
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
                    percent: 85,
                    charging: true,
                },
            )
            .expect("push");
        let mut buffer = [0u8; 64];
        let len = device.read_report(&mut buffer, 10).expect("read");
        let mut reassembler = Reassembler::new();
        if let Inbound::Chunk { data, .. } = parse_report(&buffer[..len]) {
            reassembler.push(data);
        }
        let frame = reassembler.next_frame().expect("frame");
        assert_eq!(frame.cmd, Cmd::Notify);
        assert_eq!(
            notify::parse(&frame.payload).expect("parse"),
            NotifyEvent::Battery {
                percent: 85,
                charging: true
            }
        );
    }

    #[test]
    fn restore_resets_the_parameters() {
        let (transport, mut device) = open_mock("sa-mh01-wired");
        let param = MouseParam {
            cpi_x: 6400,
            ..MouseParam::default()
        };
        round_trip(
            &mut device,
            &Frame::config(CfgId::MouseParam, &param.to_bytes()),
        );
        round_trip(&mut device, &Frame::action(CfgId::Restore, 0));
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
    fn mouse_key_0x16_and_function_0x18_with_crc_and_fds_commit() {
        use rawm_protocol::buttons::{Action, MouseButton};

        let (transport, mut device) = open_mock("sa-mh01-wired");
        {
            let state = transport.state("mock://sa-mh01-wired").expect("state");
            state.lock().expect("lock").crc_required = true;
        }
        // Send CRC-wrapped 0x03 Reset + 0x16 Middle on M6 + 0x18 NextCpi on M7 + 0x34 Start/Commit for slot 1.
        let mut target = MouseKeyMap::default();
        target.buttons[5] = Action::Mouse(MouseButton::Middle);
        target.buttons[6] = Action::DpiUp;

        let mut frames = vec![Frame::reset_keys(), Frame::save_config_start(1)];
        frames.extend(target.to_config_frames(7, 50, false));
        frames.push(Frame::save_config_commit(false));

        for frame in &frames {
            let body = frame.wrap_crc().expect("wrap");
            for report in chunk_reports(&body, None, 64) {
                device.write_report(&report).expect("write");
            }
        }
        // Drain responses and verify Notify 0x14 + Notify 0x22.
        let mut reassembler = Reassembler::new();
        let mut decoded_keys = MouseKeyMap::default();
        let mut seen_onboard = None;
        let mut seen_end = false;
        let mut buf = [0u8; 64];
        while let Ok(len) = device.read_report(&mut buf, 10) {
            if len == 0 {
                break;
            }
            if let Inbound::Chunk { data, .. } = parse_report(&buf[..len]) {
                reassembler.push(data);
            }
            while let Some(frame) = reassembler.next_frame() {
                if frame.cmd == Cmd::Notify
                    && let Ok(event) = notify::parse(&frame.payload)
                {
                    match event {
                        NotifyEvent::OnboardIndex(slot) => seen_onboard = Some(slot),
                        NotifyEvent::MouseConfigEntry { raw_frame } => {
                            if let Ok(Some((t, a))) =
                                rawm_protocol::buttons::decode_notify_entry(&raw_frame, 50)
                            {
                                decoded_keys.apply_wire_binding(&t, a);
                            }
                        }
                        NotifyEvent::MouseConfigEnd => seen_end = true,
                        _ => {}
                    }
                }
            }
        }

        let state = transport.state("mock://sa-mh01-wired").expect("state");
        let guard = state.lock().expect("lock");
        assert_eq!(guard.flash_writes, 1);
        assert_eq!(guard.onboard_index, 1);
        assert_eq!(guard.flash_slots[1].buttons[..7], target.buttons[..7]);
        assert_eq!(seen_onboard, Some(1));
        assert!(seen_end);
        assert_eq!(decoded_keys.buttons[..7], target.buttons[..7]);
    }

    #[test]
    fn wireless_helper_matches_the_model() {
        assert!(is_wireless(find_model_by_id("sa-mh01-24g").expect("model")));
        assert!(!is_wireless(
            find_model_by_id("sa-mh01-wired").expect("model")
        ));
    }
}
