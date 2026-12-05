//! Command-line parsing.
//!
//! The binary is deliberately dependency-free here: the flag set is small and
//! stable, and avoiding `clap` keeps the release binary small.

/// The startup mode selected on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// No flags: focus an existing UI, or start the daemon and open the UI.
    Launch,
    /// `--daemon`: run the background service only.
    Daemon,
    /// `--ui`: run the settings window only.
    Ui,
}

/// Parsed command-line arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Args {
    /// Selected startup mode.
    pub mode: Mode,
    /// Start the daemon without opening the window.
    pub minimized: bool,
    /// Use virtual devices instead of real hardware.
    pub mock: bool,
    /// Enable debug logging and the debug tab.
    pub debug: bool,
    /// Print the daemon state as JSON and exit.
    pub status: bool,
    /// Enumerate HID interfaces and run a read-only query.
    pub probe: bool,
    /// Run the reversible RAM-only write test.
    pub write_test: bool,
    /// Run the reversible RAM-only M6 button remap test.
    pub remap_test: bool,
    /// Restrict the probe to a single product identifier.
    pub pid: Option<u16>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            mode: Mode::Launch,
            minimized: false,
            mock: false,
            debug: false,
            status: false,
            probe: false,
            write_test: false,
            remap_test: false,
            pid: None,
        }
    }
}

impl Args {
    /// Parses the process arguments.
    ///
    /// # Errors
    ///
    /// Returns a human-readable message for an unknown flag or a conflicting
    /// combination such as `--daemon --ui`.
    pub fn parse<I, S>(arguments: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut args = Self::default();
        let mut daemon = false;
        let mut ui = false;
        for argument in arguments {
            match argument.as_ref() {
                "--daemon" => daemon = true,
                "--ui" => ui = true,
                "--minimized" => args.minimized = true,
                "--mock" => args.mock = true,
                "--debug" => args.debug = true,
                "--status" => args.status = true,
                "--probe" => args.probe = true,
                "--write-test" => args.write_test = true,
                "--remap-test" => args.remap_test = true,
                other if other.starts_with("--pid=") => {
                    let value = &other["--pid=".len()..];
                    let parsed = u16::from_str_radix(value.trim_start_matches("0x"), 16)
                        .map_err(|_| format!("invalid --pid value: {value}"))?;
                    args.pid = Some(parsed);
                }
                "--help" | "-h" => return Err(help_text()),
                "--version" | "-V" => return Err(version_text()),
                other => return Err(format!("unknown argument: {other}\n\n{}", help_text())),
            }
        }
        if daemon && ui {
            return Err("--daemon and --ui are mutually exclusive".to_owned());
        }
        args.mode = if daemon {
            Mode::Daemon
        } else if ui {
            Mode::Ui
        } else {
            Mode::Launch
        };
        Ok(args)
    }
}

/// Returns the `--help` text.
#[must_use]
pub fn help_text() -> String {
    format!(
        "OpenRawmHub {}\n\
         \n\
         Usage: openrawmhub [OPTIONS]\n\
         \n\
         Options:\n\
           --daemon      Run the background service only\n\
           --ui          Run the settings window only\n\
           --minimized   Start the daemon without opening the window\n\
           --mock        Use virtual devices instead of real hardware\n\
           --debug       Enable debug logging and the debug tab\n\
           --status      Print the daemon state as JSON and exit\n\
           --probe       Enumerate HID interfaces and run a read-only query\n\
           --write-test  Run the reversible RAM-only write test\n\
           --remap-test  Run the reversible RAM-only M6 button test\n\
           --pid=HEX     Restrict the probe to one product id (e.g. --pid=232A)\n\
           -h, --help    Print this help\n\
           -V, --version Print the version\n",
        env!("CARGO_PKG_VERSION")
    )
}

/// Returns the `--version` text.
#[must_use]
pub fn version_text() -> String {
    format!("openrawmhub {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_flags_is_launch_mode() {
        let args = Args::parse(Vec::<String>::new()).expect("parses");
        assert_eq!(args.mode, Mode::Launch);
        assert!(!args.minimized);
    }

    #[test]
    fn modes_are_parsed() {
        assert_eq!(
            Args::parse(["--daemon"]).expect("parses").mode,
            Mode::Daemon
        );
        assert_eq!(Args::parse(["--ui"]).expect("parses").mode, Mode::Ui);
        assert!(Args::parse(["--minimized"]).expect("parses").minimized);
        assert!(Args::parse(["--mock", "--debug"]).expect("parses").mock);
    }

    #[test]
    fn conflicting_modes_are_rejected() {
        assert!(Args::parse(["--daemon", "--ui"]).is_err());
    }

    #[test]
    fn unknown_flags_are_rejected() {
        assert!(Args::parse(["--nope"]).is_err());
    }

    #[test]
    fn help_and_version_are_reported() {
        assert!(Args::parse(["--help"]).expect_err("help").contains("Usage"));
        assert!(
            Args::parse(["--version"])
                .expect_err("version")
                .contains("openrawmhub")
        );
    }
}
