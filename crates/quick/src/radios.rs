//! Switches Wi-Fi and bluetooth. Drivers can be slow, so everything happens on
//! a thread of its own.

use std::{sync::mpsc, thread};

use memphis_core::quick::Tile;
use windows::{
	Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
	Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
	Win32::{
		Foundation::*,
		System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
		UI::WindowsAndMessaging::PostMessageW,
	},
	core::Result,
};

use crate::RADIOS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
	pub tile: Tile,
	pub on: bool,
	pub detail: String,
}

/// Posts `RADIOS` with a `Vec<State>` whenever something was read. Returns
/// where to send what should be switched.
pub fn watch(window: HWND) -> mpsc::Sender<(Tile, bool)> {
	let (sender, wishes) = mpsc::channel();
	let window = window.0 as isize;
	thread::spawn(move || {
		// SAFETY: this thread is only used for this.
		let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
		post(window, None);
		while let Ok((tile, on)) = wishes.recv() {
			let refused = !matches!(switch(tile, on), Ok(true));
			post(window, refused.then_some(tile));
		}
	});
	sender
}

fn post(window: isize, refused: Option<Tile>) {
	let mut states = read().unwrap_or_default();
	for state in &mut states {
		if refused == Some(state.tile) {
			state.detail = "Windows won't allow it".into();
		}
	}
	let states = Box::into_raw(Box::new(states));
	// SAFETY: accepts any handle. Whoever gets the message frees the list.
	unsafe {
		let window = HWND(window as *mut _);
		let sent = PostMessageW(Some(window), RADIOS, WPARAM(0), LPARAM(states as isize));
		if sent.is_err() {
			drop(Box::from_raw(states));
		}
	}
}

fn radios() -> Result<Vec<(Tile, Radio)>> {
	let mut found: Vec<(Tile, Radio)> = Vec::new();
	for radio in Radio::GetRadiosAsync()?.join()? {
		let tile = match radio.Kind()? {
			RadioKind::WiFi => Tile::Wifi,
			RadioKind::Bluetooth => Tile::Bluetooth,
			_ => continue,
		};
		if found.iter().all(|(t, _)| *t != tile) {
			found.push((tile, radio));
		}
	}
	found.sort_by_key(|(tile, _)| *tile != Tile::Wifi);
	Ok(found)
}

fn read() -> Result<Vec<State>> {
	let states = radios()?.into_iter().map(|(tile, radio)| {
		let on = radio.State()? == RadioState::On;
		let network = (on && tile == Tile::Wifi).then(network_name).flatten();
		let detail = network.unwrap_or_else(|| if on { "On" } else { "Off" }.into());
		Ok(State { tile, on, detail })
	});
	states.collect()
}

/// Returns whether Windows agreed.
fn switch(tile: Tile, on: bool) -> Result<bool> {
	Radio::RequestAccessAsync()?.join()?;
	let state = if on { RadioState::On } else { RadioState::Off };
	for (found, radio) in radios()? {
		if found == tile {
			return Ok(radio.SetStateAsync(state)?.join()? == RadioAccessStatus::Allowed);
		}
	}
	Ok(false)
}

/// Of the Wi-Fi in use.
fn network_name() -> Option<String> {
	let profiles = NetworkInformation::GetConnectionProfiles().ok()?;
	let used = profiles.into_iter().find(|p| {
		let level = p.GetNetworkConnectivityLevel();
		p.IsWlanConnectionProfile().unwrap_or(false)
			&& level.is_ok_and(|l| l != NetworkConnectivityLevel::None)
	});
	Some(used?.ProfileName().ok()?.to_string_lossy())
}
