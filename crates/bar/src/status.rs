//! Network and battery, together with the sound. Windows says when something changed, so there
//! is nothing to do in between.

use std::ffi::c_void;

use memphis_core::bar::{Battery, Network, Status};
use memphis_ui::sound::Sound;
use windows::Win32::{
	Foundation::*,
	NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
	Networking::WinSock::AF_UNSPEC,
	System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
	UI::WindowsAndMessaging::PostMessageW,
};

use crate::STATUS;

pub struct Watcher {
	pub sound: Sound,
	network: Option<HANDLE>,
}

fn post(window: isize) {
	let window = HWND(window as *mut _);
	// SAFETY: accepts any handle.
	let _ = unsafe { PostMessageW(Some(window), STATUS, WPARAM(0), LPARAM(0)) };
}

unsafe extern "system" fn network_changed(
	window: *const c_void,
	_: *const MIB_IPINTERFACE_ROW,
	_: MIB_NOTIFICATION_TYPE,
) {
	post(window as isize);
}

impl Watcher {
	/// Posts `STATUS` to the window when `read` has something new. The
	/// battery comes as WM_POWERBROADCAST instead.
	pub fn new(window: HWND) -> Self {
		let mut network = HANDLE::default();
		// SAFETY: the callback only posts a message, and gets no pointer but
		// the window handle.
		let listens = unsafe {
			NotifyIpInterfaceChange(
				AF_UNSPEC,
				Some(network_changed),
				Some(window.0.cast_const()),
				0,
				&mut network,
			)
		};
		Self {
			sound: Sound::new(window, STATUS),
			network: (listens == NO_ERROR).then_some(network),
		}
	}

	pub fn read(&self) -> Status {
		Status {
			network: network(),
			volume: self.sound.volume(),
			battery: battery(),
		}
	}
}

impl Drop for Watcher {
	fn drop(&mut self) {
		// SAFETY: both were registered in `new`.
		unsafe {
			if let Some(network) = self.network {
				let _ = CancelMibChangeNotify2(network);
			}
		}
	}
}

/// Whatever leads out of this PC. A cable wins, as it does in Windows.
fn network() -> Network {
	let flags = GAA_FLAG_INCLUDE_GATEWAYS
		| GAA_FLAG_SKIP_ANYCAST
		| GAA_FLAG_SKIP_MULTICAST
		| GAA_FLAG_SKIP_DNS_SERVER;
	let mut size = 16 * 1024u32;
	let mut found = Network::None;
	// It can grow between two calls.
	for _ in 0..3 {
		// Aligned for the structs in it.
		let mut buffer = vec![0u64; size.div_ceil(8) as usize];
		let first: *mut IP_ADAPTER_ADDRESSES_LH = buffer.as_mut_ptr().cast();
		// SAFETY: the buffer is as big as said, and the list lives in it.
		unsafe {
			let result =
				GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(first), &mut size);
			if result == ERROR_BUFFER_OVERFLOW.0 {
				continue;
			}
			if result != NO_ERROR.0 {
				break;
			}
			let mut next = first.cast_const();
			while let Some(adapter) = next.as_ref() {
				let leads_out = !adapter.FirstGatewayAddress.is_null();
				if adapter.OperStatus == IfOperStatusUp && leads_out {
					match adapter.IfType {
						IF_TYPE_IEEE80211 if found == Network::None => found = Network::Wifi,
						IF_TYPE_ETHERNET_CSMACD => found = Network::Cable,
						_ => (),
					}
				}
				next = adapter.Next;
			}
		}
		break;
	}
	found
}

fn battery() -> Option<Battery> {
	const NO_BATTERY: u8 = 128;
	const UNKNOWN: u8 = 255;
	let mut power = SYSTEM_POWER_STATUS::default();
	// SAFETY: `power` is a local.
	unsafe { GetSystemPowerStatus(&mut power).ok()? };
	if power.BatteryFlag == UNKNOWN
		|| power.BatteryFlag & NO_BATTERY != 0
		|| power.BatteryLifePercent == UNKNOWN
	{
		return None;
	}
	Some(Battery {
		percent: power.BatteryLifePercent.min(100),
		charging: power.ACLineStatus == 1,
	})
}
