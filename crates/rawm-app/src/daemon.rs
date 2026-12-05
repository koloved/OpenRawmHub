//! The background service: tray, HID sessions, IPC and the auto-profile engine.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use rawm_hid::{HidApiTransport, HidTransport, HotplugEvent, HotplugWatcher, MockTransport};
use rawm_platform::{AppPaths, InstanceLock, Tray, TrayCommand, WatchEvent, Watcher};
use rawm_profiles::{AppConfig, Engine, EngineInput, Profile, ProfileStore, SwitchDecision};

use crate::cli::Args;
use crate::device::{DeviceSession, FLASH_DEBOUNCE};
use crate::error::{Error, Result};
use crate::ipc::{DaemonState, Request, Response, Server, Stream};

/// How often the daemon wakes up to poll the tray and the devices.
const TICK: Duration = Duration::from_millis(250);

/// Name of the single-instance lock.
const LOCK_NAME: &str = "openrawmhub-daemon";

enum DaemonEvent {
    Ipc(Request, Sender<Response>),
}

/// The running daemon.
pub struct Daemon {
    args: Args,
    store: ProfileStore,
    config: AppConfig,
    engine: Engine,
    transport: Box<dyn HidTransport>,
    sessions: Vec<DeviceSession>,
    tray: Option<Tray>,
    watcher: Option<Watcher>,
    hotplug: Option<HotplugWatcher>,
    events_tx: Sender<DaemonEvent>,
    events_rx: Receiver<DaemonEvent>,
    state: DaemonState,
    shutdown: bool,
}

impl Daemon {
    /// Prepares the daemon.
    ///
    /// # Errors
    ///
    /// Returns an error when the application directory, the profile store or
    /// the HID backend cannot be initialised.
    pub fn new(args: Args) -> Result<Self> {
        let paths = AppPaths::discover()?;
        paths.ensure()?;
        let store = ProfileStore::new(paths.root());
        store.ensure_dirs()?;
        let config = store.load_config()?;
        let engine = Engine::new(config.clone());
        let transport: Box<dyn HidTransport> = if args.mock {
            Box::new(MockTransport::with_default_devices())
        } else {
            Box::new(HidApiTransport::new()?)
        };
        let (events_tx, events_rx) = channel();
        Ok(Self {
            args,
            store,
            config,
            engine,
            transport,
            sessions: Vec::new(),
            tray: None,
            watcher: None,
            hotplug: None,
            events_tx,
            events_rx,
            state: DaemonState {
                mock: args.mock,
                ..DaemonState::default()
            },
            shutdown: false,
        })
    }

    /// Runs the daemon until it is asked to stop.
    ///
    /// # Errors
    ///
    /// Returns an error when the IPC endpoint cannot be bound.
    pub fn run(mut self) -> Result<()> {
        let Some(_lock) = InstanceLock::acquire(LOCK_NAME)? else {
            log::info!("another daemon instance is already running");
            return Ok(());
        };

        // Bind the IPC endpoint before scanning devices: the launcher and the
        // UI poll it, and a slow HID scan must not look like a dead daemon.
        self.start_ipc()?;
        self.tray = match Tray::new() {
            Ok(tray) => Some(tray),
            Err(error) => {
                log::warn!("system tray unavailable: {error}");
                None
            }
        };
        self.scan_devices();
        self.start_hotplug();
        self.restart_watcher();
        self.refresh_state();

        log::info!(
            "daemon started (mock={}, devices={})",
            self.args.mock,
            self.sessions.len()
        );

        while !self.shutdown {
            match self.events_rx.recv_timeout(TICK) {
                Ok(event) => self.handle(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.tick();
        }

        log::info!("daemon stopped");
        Ok(())
    }

    fn start_ipc(&mut self) -> Result<()> {
        let endpoint = crate::ipc::endpoint()?;
        let sender = self.events_tx.clone();
        std::thread::Builder::new()
            .name("rawm-ipc".to_owned())
            .spawn(move || serve(endpoint, sender))
            .map_err(|error| Error::Ipc(error.to_string()))?;
        Ok(())
    }

    fn start_hotplug(&mut self) {
        match HotplugWatcher::spawn() {
            Ok(watcher) => self.hotplug = Some(watcher),
            Err(error) => log::warn!("hot-plug listener unavailable: {error}"),
        }
    }

    fn restart_watcher(&mut self) {
        self.watcher = None;
        if !self.config.engine_active() {
            return;
        }
        match Watcher::spawn() {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => log::warn!("auto-profile watcher unavailable: {error}"),
        }
    }

    fn scan_devices(&mut self) {
        let devices = match self.transport.enumerate() {
            Ok(devices) => devices,
            Err(error) => {
                log::warn!("device enumeration failed: {error}");
                return;
            }
        };
        for info in devices {
            if !info.is_rawm() || !info.is_vendor_collection() || info.model().is_none() {
                continue;
            }
            if self
                .sessions
                .iter()
                .any(|session| session.info.stable_id() == info.stable_id())
            {
                continue;
            }
            match DeviceSession::open(self.transport.as_mut(), info) {
                Ok(session) => {
                    log::info!("connected {}", session.model.name);
                    self.sessions.push(session);
                }
                Err(error) => log::warn!("cannot open device: {error}"),
            }
        }
    }

    fn tick(&mut self) {
        rawm_platform::pump_messages();

        let mut tray_commands = Vec::new();
        if let Some(tray) = &self.tray {
            while let Some(command) = tray.poll() {
                tray_commands.push(command);
            }
        }
        for command in tray_commands {
            self.handle_tray(command);
        }

        let mut watch_events = Vec::new();
        if let Some(watcher) = &self.watcher {
            while let Some(event) = watcher.try_recv() {
                watch_events.push(event);
            }
        }
        for event in watch_events {
            self.handle_watch(event);
        }

        let mut hotplug_events = Vec::new();
        if let Some(hotplug) = &self.hotplug {
            while let Some(event) = hotplug.try_recv() {
                hotplug_events.push(event);
            }
        }
        for event in hotplug_events {
            self.handle_hotplug(event);
        }

        for session in &mut self.sessions {
            if let Err(error) = session.poll() {
                log::debug!("device poll failed: {error}");
            }
        }
        self.flush_pending_flash();
        self.refresh_state();
    }

    fn flush_pending_flash(&mut self) {
        let now = Instant::now();
        for session in &mut self.sessions {
            let Some(deadline) = session.flash_deadline else {
                continue;
            };
            if now < deadline {
                continue;
            }
            // Flash is only written when no auto-profile is active; the
            // deadline is never set while one is.
            if self.engine.active_rule().is_some() {
                session.flash_deadline = None;
                continue;
            }
            match session.save_to_flash() {
                Ok(()) => log::debug!("configuration saved to flash"),
                Err(error) => log::warn!("flash save failed: {error}"),
            }
        }
    }

    fn handle(&mut self, event: DaemonEvent) {
        match event {
            DaemonEvent::Ipc(request, reply) => {
                let response = self.handle_request(request);
                let _ = reply.send(response);
            }
        }
    }

    fn handle_watch(&mut self, event: WatchEvent) {
        let input = match event {
            WatchEvent::FocusChanged(identity) => EngineInput::FocusChanged(identity),
            WatchEvent::ProcessStarted(identity) => EngineInput::ProcessStarted(identity),
            WatchEvent::ProcessExited(identity) => EngineInput::ProcessExited(identity),
        };
        if let Some(decision) = self.engine.evaluate(input) {
            self.apply_decision(decision);
        }
    }

    fn handle_hotplug(&mut self, event: HotplugEvent) {
        match event {
            HotplugEvent::Arrived(info) => {
                if info.is_rawm()
                    && info.model().is_some()
                    && let Ok(session) = DeviceSession::open(self.transport.as_mut(), info)
                {
                    self.sessions.push(session);
                }
            }
            HotplugEvent::Removed(info) => {
                let id = info.stable_id();
                self.sessions
                    .retain(|session| session.info.stable_id() != id);
            }
        }
    }

    fn handle_tray(&mut self, command: TrayCommand) {
        match command {
            TrayCommand::Open => self.open_ui(),
            TrayCommand::Exit => self.shutdown = true,
            TrayCommand::TogglePause => {
                self.config.auto_profiles_paused = !self.config.auto_profiles_paused;
                self.persist_config();
                self.restart_watcher();
            }
            TrayCommand::SwitchProfile(id) => {
                if let Ok(profile) = self.store.load(&id) {
                    self.apply_profile(&profile);
                }
            }
            TrayCommand::SwitchDpi(stage) => {
                if let Some(session) = self.sessions.first_mut() {
                    let mut param = session.param.clone();
                    let index = usize::from(stage).min(param.dpi_levels.len() - 1);
                    let cpi = u16::try_from(param.dpi_levels[index]).unwrap_or(param.cpi_x);
                    param.cpi_x = cpi;
                    param.cpi_y = cpi;
                    if let Err(error) = session.write_param(param) {
                        log::warn!("DPI switch failed: {error}");
                    }
                }
            }
        }
    }

    fn apply_decision(&mut self, decision: SwitchDecision) {
        log::info!(
            "auto-profile decision: {:?} -> {:?}",
            decision.rule_id,
            decision.profile_ids
        );
        for id in &decision.profile_ids {
            match self.store.load(id) {
                Ok(profile) => self.apply_profile(&profile),
                Err(error) => log::warn!("cannot load profile {id}: {error}"),
            }
        }
        self.state.active_rule = decision.rule_id;
        self.state.active_profile = decision.profile_ids.first().cloned();
    }

    fn apply_profile(&mut self, profile: &Profile) {
        for session in &mut self.sessions {
            if session.model.id != profile.model_id {
                continue;
            }
            // Auto-profile switches write to device RAM only: `0x34` is never
            // sent here, so the onboard flash profile is preserved.
            if let Some(param) = profile.mouse.clone()
                && let Err(error) = session.write_param(param)
            {
                log::warn!("cannot apply parameters: {error}");
            }
            if let Some(keys) = profile.buttons
                && let Err(error) = session.write_keys(keys)
            {
                log::warn!("cannot apply buttons: {error}");
            }
        }
        self.state.active_profile = Some(profile.id.clone());
    }

    fn handle_request(&mut self, request: Request) -> Response {
        match request {
            Request::Ping => Response::Ok,
            Request::OpenUi => {
                self.open_ui();
                Response::Ok
            }
            Request::GetState => {
                self.refresh_state();
                Response::State(Box::new(self.state.clone()))
            }
            Request::ListProfiles => match self.store.list() {
                Ok(profiles) => Response::Profiles(profiles),
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::ApplyProfile { id } => match self.store.load(&id) {
                Ok(profile) => {
                    self.apply_profile(&profile);
                    Response::Ok
                }
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::SaveProfile { profile } => match self.store.save(&profile) {
                Ok(()) => Response::Ok,
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::DeleteProfile { id } => match self.store.delete(&id) {
                Ok(()) => Response::Ok,
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::SetConfig { config } => {
                self.config = *config;
                self.persist_config();
                self.restart_watcher();
                Response::Config(Box::new(self.config.clone()))
            }
            Request::SetDpi {
                device,
                dpi_x,
                dpi_y,
            } => self.with_session(&device, |session| {
                let mut param = session.param.clone();
                param.cpi_x = dpi_x;
                param.cpi_y = dpi_y;
                session.write_param(param)
            }),
            Request::SetPollingRate { device, rate } => self.with_session(&device, |session| {
                let mut param = session.param.clone();
                param.polling_rate = rate;
                session.write_param(param)
            }),
            Request::SaveToOnboard { device } => {
                self.with_session(&device, |session| session.save_to_flash())
            }
            Request::Restore { device } => self.with_session(&device, |session| session.restore()),
            Request::Reboot { device } => self.with_session(&device, |session| session.reboot()),
            Request::Shutdown => {
                self.shutdown = true;
                Response::Ok
            }
        }
    }

    fn with_session(
        &mut self,
        device: &str,
        action: impl FnOnce(&mut DeviceSession) -> Result<()>,
    ) -> Response {
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.info.stable_id() == device)
        else {
            return Response::Error {
                message: format!("unknown device: {device}"),
            };
        };
        match action(session) {
            Ok(()) => {
                // A manual edit schedules a debounced flash write, but only
                // when no auto-profile is active.
                if self.engine.active_rule().is_none() {
                    session.flash_deadline = Some(Instant::now() + FLASH_DEBOUNCE);
                }
                Response::Ok
            }
            Err(error) => Response::Error {
                message: error.to_string(),
            },
        }
    }

    fn persist_config(&mut self) {
        if let Err(error) = self.store.save_config(&self.config) {
            log::warn!("cannot persist configuration: {error}");
        }
    }

    fn refresh_state(&mut self) {
        self.state.devices = self.sessions.iter().map(DeviceSession::snapshot).collect();
        self.state.paused = self.config.auto_profiles_paused;
        self.state.mock = self.args.mock;
        self.state.running = true;
        if let Some(tray) = &self.tray {
            let device = self
                .sessions
                .first()
                .map(|session| session.model.name)
                .unwrap_or("No device");
            let battery = self
                .sessions
                .first()
                .and_then(|session| session.battery_percent)
                .map(|percent| format!("{percent}%"))
                .unwrap_or_else(|| "—".to_owned());
            let profile = self
                .state
                .active_profile
                .clone()
                .unwrap_or_else(|| "Default".to_owned());
            tray.set_tooltip(&format!("{device} · {profile} · {battery}"));
        }
    }

    fn open_ui(&self) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut command = std::process::Command::new(exe);
        command.arg("--ui");
        if self.args.mock {
            command.arg("--mock");
        }
        if self.args.debug {
            command.arg("--debug");
        }
        if let Err(error) = command.spawn() {
            log::warn!("cannot start the UI: {error}");
        }
    }
}

fn serve(endpoint: String, sender: Sender<DaemonEvent>) {
    let mut server = match Server::bind(&endpoint) {
        Ok(server) => server,
        Err(error) => {
            log::error!("cannot bind the IPC endpoint: {error}");
            return;
        }
    };
    loop {
        match server.accept() {
            Ok(stream) => {
                let sender = sender.clone();
                std::thread::spawn(move || handle_connection(stream, sender));
            }
            Err(error) => {
                log::warn!("IPC accept failed: {error}");
                return;
            }
        }
    }
}

fn handle_connection(mut stream: Box<dyn Stream>, sender: Sender<DaemonEvent>) {
    loop {
        let Ok(Some(line)) = stream.read_line() else {
            return;
        };
        let Ok(request) = serde_json::from_str::<Request>(&line) else {
            continue;
        };
        let (reply_tx, reply_rx) = channel();
        if sender.send(DaemonEvent::Ipc(request, reply_tx)).is_err() {
            return;
        }
        let Ok(response) = reply_rx.recv() else {
            return;
        };
        let Ok(payload) = serde_json::to_string(&response) else {
            return;
        };
        if stream.write_line(&payload).is_err() {
            return;
        }
    }
}
