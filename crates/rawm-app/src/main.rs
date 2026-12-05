//! OpenRawmHub entry point.
//!
//! A single binary serves three roles, selected by the command line:
//!
//! * no flags — focus an existing window, or start the daemon and open one;
//! * `--daemon` — the background service (tray, HID, auto-profiles);
//! * `--ui` — the settings window.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod daemon;
mod device;
mod error;
mod i18n;
mod ipc;
mod probe;
mod ui;

use std::time::Duration;

use cli::{Args, Mode};
use ipc::Request;

pub use error::{Error, Result};

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        println!("{}", cli::help_text());
        return;
    }
    if raw
        .iter()
        .any(|argument| argument == "--version" || argument == "-V")
    {
        println!("{}", cli::version_text());
        return;
    }

    let args = match Args::parse(&raw) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };

    if let Err(error) = run(args) {
        eprintln!("openrawmhub: {error}");
        std::process::exit(1);
    }
}

fn run(args: Args) -> error::Result<()> {
    init_logging(args.debug);
    if args.status {
        return print_status();
    }
    if args.probe {
        return probe::run(args.mock, args.pid);
    }
    if args.write_test {
        return probe::write_test(args.mock, args.pid);
    }
    if args.remap_test {
        return probe::remap_test(args.mock, args.pid);
    }
    match args.mode {
        Mode::Daemon => daemon::Daemon::new(args)?.run(),
        Mode::Ui => ui::run(args.mock, args.debug),
        Mode::Launch => launch(args),
    }
}

fn print_status() -> error::Result<()> {
    match ipc::call(&Request::GetState) {
        Ok(response) => {
            println!("{}", serde_json::to_string_pretty(&response)?);
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn launch(args: Args) -> error::Result<()> {
    if ipc::is_running() {
        let same_build = matches!(
            ipc::call(&Request::GetState),
            Ok(ipc::Response::State(state)) if state.build_id == env!("OPENRAWMHUB_BUILD_ID")
        );
        if same_build {
            let _ = ipc::call(&Request::OpenUi);
            return Ok(());
        }
        // An older daemon binary is still hanging in background: ask it to shut
        // down cleanly before starting this build's daemon.
        let _ = ipc::call(&Request::Shutdown);
        for _ in 0..25 {
            if !ipc::is_running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    let exe = std::env::current_exe()?;
    let mut command = std::process::Command::new(exe);
    command.arg("--daemon");
    if args.mock {
        command.arg("--mock");
    }
    if args.debug {
        command.arg("--debug");
    }
    let mut child = command.spawn()?;

    for _ in 0..50 {
        if ipc::is_running() {
            break;
        }
        // If the daemon died, waiting the full five seconds only makes the
        // window feel slow; open it and let it report the failure.
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    if args.minimized {
        return Ok(());
    }
    ui::run(args.mock, args.debug)
}

fn init_logging(debug: bool) {
    let Ok(paths) = rawm_platform::AppPaths::discover() else {
        return;
    };
    let level = if debug {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Warn
    };
    let _ = rawm_platform::logging::init(&paths.log_file(), level);
}
