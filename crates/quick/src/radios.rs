//! Switches Wi-Fi and bluetooth. Drivers can be slow, so everything happens on
//! a thread of its own.

use std::{sync::mpsc, thread};

use memphis_core::quick::Tile;
use windows::{
	Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
	Win32::{
		Foundation::*,
		System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
		UI::WindowsAndMessaging::PostMessageW,
	},
	core::Result,
};

use crate::{RADIOS, bt, wlan};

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
		post(window, None, false);
		// Finding out what is connected can take longer.
		post(window, None, true);
		while let Ok((tile, on)) = wishes.recv() {
			let refused = !matches!(switch(tile, on), Ok(true));
			post(window, refused.then_some(tile), true);
		}
	});
	sender
}

fn post(window: isize, refused: Option<Tile>, devices: bool) {
	let mut states = read(devices).unwrap_or_default();
	#[cfg(feature = "pretend")]
	for tile in [Tile::Bluetooth, Tile::Wifi] {
		let state = State {
			tile,
			on: true,
			detail: "On".into(),
		};
		states.insert(0, state);
	}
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

/// What to say about these connected devices.
pub fn connected_name(mut names: Vec<String>) -> Option<String> {
	match names.len() {
		0 | 1 => names.pop(),
		count => Some(format!("{count} connected")),
	}
}

fn read(devices: bool) -> Result<Vec<State>> {
	let states = radios()?.into_iter().map(|(tile, radio)| {
		let on = radio.State()? == RadioState::On;
		let name = match tile {
			_ if !on => None,
			Tile::Wifi => wlan::used().map(|u| u.0),
			_ if !devices => None,
			_ => connected_name(bt::connected().unwrap_or_default()),
		};
		let detail = name.unwrap_or_else(|| if on { "On" } else { "Off" }.into());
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
