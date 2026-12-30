//! Has Windows tell a window about each change of the battery or the
//! brightness. On its own it only does so for the charger.

use windows::{
	Win32::{
		Foundation::*,
		System::{Power::*, SystemServices::*},
		UI::WindowsAndMessaging::*,
	},
	core::GUID,
};

pub const BATTERY: [GUID; 2] = [GUID_BATTERY_PERCENTAGE_REMAINING, GUID_ACDC_POWER_SOURCE];
pub const BRIGHTNESS: GUID = GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS;

/// The window gets WM_POWERBROADCAST until this is dropped, and one right away.
pub struct PowerEvents(Vec<HPOWERNOTIFY>);

impl PowerEvents {
	pub fn new(window: HWND, what: &[GUID]) -> Self {
		let listen = |what: &GUID| {
			// SAFETY: a window of ours. Undone in `drop`.
			unsafe {
				RegisterPowerSettingNotification(
					HANDLE(window.0),
					what,
					DEVICE_NOTIFY_WINDOW_HANDLE,
				)
			}
			.ok()
		};
		Self(what.iter().filter_map(listen).collect())
	}
}

impl Drop for PowerEvents {
	fn drop(&mut self) {
		for event in self.0.drain(..) {
			// SAFETY: registered in `new`.
			let _ = unsafe { UnregisterPowerSettingNotification(event) };
		}
	}
}

/// The new brightness in percent, if a WM_POWERBROADCAST is about that.
///
/// # Safety
/// Both have to come straight from the message.
pub unsafe fn brightness(wparam: WPARAM, lparam: LPARAM) -> Option<u8> {
	if wparam.0 != PBT_POWERSETTINGCHANGE as usize {
		return None;
	}
	// SAFETY: for this event Windows points to a setting with its data.
	unsafe {
		let setting = (lparam.0 as *const POWERBROADCAST_SETTING).as_ref()?;
		if setting.PowerSetting != BRIGHTNESS || setting.DataLength != 4 {
			return None;
		}
		let percent = (&raw const setting.Data).cast::<u32>().read_unaligned();
		Some(percent.min(100) as u8)
	}
}
