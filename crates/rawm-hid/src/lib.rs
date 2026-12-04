//! HID transport abstraction, native hot-plug notifications and mock devices.
//!
//! The crate exposes a small [`HidTransport`] trait so the rest of the
//! application never talks to `hidapi` directly. Two implementations ship:
//!
//! * [`HidApiTransport`] — the real backend, `hidraw`-based on Linux.
//! * [`MockTransport`] — virtual `SA-MH01` and keyboard devices used by tests
//!   and by `--mock`.

#![deny(unsafe_code)]

pub mod backend;
pub mod error;
pub mod hotplug;
pub mod mock;
pub mod transport;

pub use backend::HidApiTransport;
pub use error::{Error, Result};
pub use hotplug::{HotplugEvent, HotplugWatcher};
pub use mock::{MockDeviceState, MockTransport};
pub use transport::{HidDevice, HidDeviceInfo, HidTransport};
