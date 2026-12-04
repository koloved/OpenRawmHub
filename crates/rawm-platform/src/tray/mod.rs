//! System tray integration.
//!
//! The tray is created on the daemon's main thread, which also owns the OS
//! message loop. Menu clicks are delivered through the global `muda` channel
//! and polled by the daemon loop.

use crate::error::Result;

/// A command produced by the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayCommand {
    /// Open or focus the settings window.
    Open,
    /// Quit the daemon.
    Exit,
    /// Toggle the auto-profile pause flag.
    TogglePause,
    /// Switch to a named profile.
    SwitchProfile(String),
    /// Switch to a DPI stage.
    SwitchDpi(u8),
}

/// The tray icon and its menu.
pub struct Tray {
    inner: platform::Inner,
}

impl Tray {
    /// Creates the tray icon.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Tray`] when the platform refuses to create the
    /// icon.
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: platform::Inner::new()?,
        })
    }

    /// Updates the tooltip shown on hover.
    pub fn set_tooltip(&self, text: &str) {
        self.inner.set_tooltip(text);
    }

    /// Returns the next menu command, if any.
    #[must_use]
    pub fn poll(&self) -> Option<TrayCommand> {
        self.inner.poll()
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod platform {
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    use super::TrayCommand;
    use crate::error::{Error, Result};

    /// Side length of the generated tray icon.
    const ICON_SIZE: u32 = 16;

    pub(super) struct Inner {
        tray: TrayIcon,
        open_id: MenuId,
        pause_id: MenuId,
        exit_id: MenuId,
    }

    impl Inner {
        pub(super) fn new() -> Result<Self> {
            let menu = Menu::new();
            let open = MenuItem::new("Open", true, None);
            let pause = MenuItem::new("Pause auto-profiles", true, None);
            let separator = PredefinedMenuItem::separator();
            let exit = MenuItem::new("Exit", true, None);
            menu.append(&open)
                .map_err(|error| Error::Tray(error.to_string()))?;
            menu.append(&pause)
                .map_err(|error| Error::Tray(error.to_string()))?;
            menu.append(&separator)
                .map_err(|error| Error::Tray(error.to_string()))?;
            menu.append(&exit)
                .map_err(|error| Error::Tray(error.to_string()))?;

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("OpenRawmHub")
                .with_icon(build_icon()?)
                .build()
                .map_err(|error| Error::Tray(error.to_string()))?;

            Ok(Self {
                tray,
                open_id: open.id().clone(),
                pause_id: pause.id().clone(),
                exit_id: exit.id().clone(),
            })
        }

        pub(super) fn set_tooltip(&self, text: &str) {
            let _ = self.tray.set_tooltip(Some(text));
        }

        pub(super) fn poll(&self) -> Option<TrayCommand> {
            let event = MenuEvent::receiver().try_recv().ok()?;
            if event.id == self.open_id {
                Some(TrayCommand::Open)
            } else if event.id == self.pause_id {
                Some(TrayCommand::TogglePause)
            } else if event.id == self.exit_id {
                Some(TrayCommand::Exit)
            } else {
                None
            }
        }
    }

    fn build_icon() -> Result<Icon> {
        let mut rgba = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let index = ((y * ICON_SIZE + x) * 4) as usize;
                let inside = (2..ICON_SIZE - 2).contains(&x) && (2..ICON_SIZE - 2).contains(&y);
                if inside {
                    rgba[index] = 0x1E;
                    rgba[index + 1] = 0x90;
                    rgba[index + 2] = 0xFF;
                    rgba[index + 3] = 0xFF;
                }
            }
        }
        Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE).map_err(|error| Error::Tray(error.to_string()))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::TrayCommand;
    use crate::error::Result;

    pub(super) struct Inner;

    impl Inner {
        pub(super) fn new() -> Result<Self> {
            log::warn!("system tray is not implemented on this platform in v1");
            Ok(Self)
        }

        pub(super) fn set_tooltip(&self, _text: &str) {}

        pub(super) fn poll(&self) -> Option<TrayCommand> {
            None
        }
    }
}
