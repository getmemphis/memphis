//! Everything memphis decides without talking to Windows.

pub mod autostart;
pub mod bar;
pub mod bluetooth;
pub mod command;
pub mod config;
pub mod crash;
pub mod desktop;
pub mod geometry;
pub mod launcher;
pub mod manifest;
pub mod page;
pub mod parking;
pub mod quick;
pub mod rainbow;
mod retry;
pub mod setup;
pub mod shell;
pub mod state;
pub mod strip;
pub mod sunrise;
pub mod svg;
pub mod theme;
pub mod tray;
pub mod update;
pub mod version;
pub mod wallpaper;
pub mod wifi;

#[cfg(test)]
mod testutil;

pub use version::Version;

/// Version of this build. Test builds override it.
pub const VERSION: &str = match option_env!("MEMPHIS_VERSION") {
	Some(v) => v,
	None => env!("CARGO_PKG_VERSION"),
};
