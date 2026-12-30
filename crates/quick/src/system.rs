//! Dark mode, brightness and the battery.

use std::{ffi::c_void, mem::size_of_val, thread};

use memphis_core::bar::Battery;
use windows::{
	Win32::{
		Foundation::*,
		Storage::FileSystem::*,
		System::{IO::DeviceIoControl, Power::*, Registry::*},
		UI::WindowsAndMessaging::*,
	},
	core::w,
};

const PERSONALIZE: windows::core::PCWSTR =
	w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

pub fn is_dark() -> bool {
	let mut light = 1u32;
	let mut size = size_of::<u32>() as u32;
	// SAFETY: `light` is as big as `size` says.
	let _ = unsafe {
		RegGetValueW(
			HKEY_CURRENT_USER,
			PERSONALIZE,
			w!("AppsUseLightTheme"),
			RRF_RT_REG_DWORD,
			None,
			Some((&raw mut light).cast()),
			Some(&mut size),
		)
	};
	light == 0
}

/// For apps and for Windows itself. The thread tells all programs.
pub fn set_dark(dark: bool) -> thread::JoinHandle<()> {
	let light = u32::from(!dark);
	for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
		// SAFETY: `light` is as big as said.
		let _ = unsafe {
			RegSetKeyValueW(
				HKEY_CURRENT_USER,
				PERSONALIZE,
				name,
				REG_DWORD.0,
				Some((&raw const light).cast()),
				size_of_val(&light) as u32,
			)
		};
	}
	thread::spawn(|| {
		// SAFETY: the text is static.
		unsafe {
			SendMessageTimeoutW(
				HWND_BROADCAST,
				WM_SETTINGCHANGE,
				WPARAM(0),
				LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
				SMTO_ABORTIFHUNG,
				200,
				None,
			)
		};
	})
}

/// The battery, and how many seconds are left.
pub fn battery() -> Option<(Battery, Option<u32>)> {
	const NO_BATTERY: u8 = 128;
	const UNKNOWN: u8 = 255;
	let mut power = SYSTEM_POWER_STATUS::default();
	// SAFETY: `power` is a local.
	unsafe { GetSystemPowerStatus(&mut power).ok()? };
	if power.BatteryFlag & NO_BATTERY != 0 || power.BatteryLifePercent == UNKNOWN {
		return None;
	}
	let battery = Battery {
		percent: power.BatteryLifePercent.min(100),
		charging: power.ACLineStatus == 1,
	};
	Some((
		battery,
		(power.BatteryLifeTime != u32::MAX).then_some(power.BatteryLifeTime),
	))
}

/// Of the screen of a laptop.
pub struct Brightness {
	screen: HANDLE,
	/// What it can be set to, in percent.
	levels: Vec<u8>,
}

const QUERY_SUPPORTED: u32 = 0x23_0494;
const QUERY: u32 = 0x23_0498;
const SET: u32 = 0x23_049c;
/// On battery and on power.
const BOTH: u8 = 3;

impl Brightness {
	/// None if there is no such screen.
	pub fn open() -> Option<Self> {
		// SAFETY: plain Win32 calls. The handle is closed when this is dropped.
		unsafe {
			let screen = CreateFileW(
				w!("\\\\.\\LCD"),
				GENERIC_READ.0 | GENERIC_WRITE.0,
				FILE_SHARE_READ | FILE_SHARE_WRITE,
				None,
				OPEN_EXISTING,
				FILE_ATTRIBUTE_NORMAL,
				None,
			)
			.ok()?;
			let mut brightness = Self {
				screen,
				levels: Vec::new(),
			};
			let mut levels = [0u8; 256];
			let count = brightness.control(QUERY_SUPPORTED, &[], &mut levels)?;
			brightness.levels = levels[..count.min(levels.len())].to_vec();
			(!brightness.levels.is_empty()).then_some(brightness)
		}
	}

	/// Returns how much was written to `output`.
	fn control(&self, code: u32, input: &[u8], output: &mut [u8]) -> Option<usize> {
		let mut written = 0;
		let given = (!input.is_empty()).then_some(input.as_ptr().cast::<c_void>());
		let wanted = (!output.is_empty()).then_some(output.as_mut_ptr().cast::<c_void>());
		// SAFETY: both buffers are as big as said.
		unsafe {
			DeviceIoControl(
				self.screen,
				code,
				given,
				input.len() as u32,
				wanted,
				output.len() as u32,
				Some(&mut written),
				None,
			)
			.ok()?;
		}
		Some(written as usize)
	}

	pub fn get(&self) -> Option<u8> {
		// Which of the two counts, on power, on battery.
		let mut now = [0u8; 3];
		self.control(QUERY, &[], &mut now)?;
		Some(if now[0] == 1 { now[2] } else { now[1] })
	}

	pub fn set(&self, percent: u8) {
		let closest = self.levels.iter().min_by_key(|l| l.abs_diff(percent));
		if let Some(level) = closest {
			self.control(SET, &[BOTH, *level, *level], &mut []);
		}
	}
}

impl Drop for Brightness {
	fn drop(&mut self) {
		// SAFETY: opened in `open`.
		let _ = unsafe { CloseHandle(self.screen) };
	}
}
