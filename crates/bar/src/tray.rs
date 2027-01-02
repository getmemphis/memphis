//! Gets the tray icons of apps like explorer's taskbar would, and passes
//! clicks on to them.

use std::{cell::OnceCell, path::Path};

use memphis_core::tray::{Click, Icon, label, messages};
use memphis_ui::{Image, icon_image, program_name};
use windows::{
	Win32::{
		Foundation::*,
		System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
		UI::WindowsAndMessaging::*,
	},
	core::w,
};

use crate::clock::file_name;

/// What apps mark their messages about icons with.
const ICON: usize = 1;

/// The window apps look for. Never shown.
pub struct Receiver(HWND);

impl Receiver {
	/// Apps that already run send their icons again.
	pub fn new(handler: WNDPROC) -> Option<Self> {
		let class = w!("Shell_TrayWnd");
		// SAFETY: plain Win32 calls with static strings.
		unsafe {
			let instance = GetModuleHandleW(None).ok()?.into();
			RegisterClassW(&WNDCLASSW {
				lpfnWndProc: handler,
				hInstance: instance,
				lpszClassName: class,
				..Default::default()
			});
			let window = CreateWindowExW(
				WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
				class,
				None,
				WS_POPUP,
				0,
				0,
				0,
				0,
				None,
				None,
				Some(instance),
				None,
			)
			.ok()?;
			let created = RegisterWindowMessageW(w!("TaskbarCreated"));
			let _ = SendNotifyMessageW(HWND_BROADCAST, created, WPARAM(0), LPARAM(0));
			Some(Self(window))
		}
	}
}

impl Drop for Receiver {
	fn drop(&mut self) {
		// SAFETY: our own window.
		let _ = unsafe { DestroyWindow(self.0) };
	}
}

/// What a WM_COPYDATA says about an icon.
///
/// # Safety
/// `lparam` has to be from the message, which has to be handled still.
pub unsafe fn data<'a>(lparam: LPARAM) -> Option<&'a [u8]> {
	// SAFETY: Windows copied both into our process.
	unsafe {
		let data = (lparam.0 as *const COPYDATASTRUCT).as_ref()?;
		if data.dwData != ICON || data.lpData.is_null() {
			return None;
		}
		Some(std::slice::from_raw_parts(
			data.lpData.cast(),
			data.cbData as usize,
		))
	}
}

/// What is shown for an icon.
pub struct Look {
	pub image: Option<Image>,
	program: String,
	/// Once somebody asks.
	name: OnceCell<String>,
}

impl Look {
	/// `program` is the whole path.
	pub fn new(program: String) -> Self {
		Self {
			image: None,
			program,
			name: OnceCell::new(),
		}
	}

	/// Copies the picture, which the app may delete afterwards.
	pub fn set_picture(&mut self, icon: isize) {
		self.image = icon_image(HICON(icon as *mut _)).ok();
	}

	pub fn name(&self) -> &str {
		self.name.get_or_init(|| {
			program_name(Path::new(&self.program))
				.unwrap_or_else(|| file_name(&self.program).to_string())
		})
	}

	/// The name, and what the app says.
	pub fn label(&self, tip: &str) -> (String, String) {
		match (self.name(), tip) {
			("", "") => ("Unknown app".into(), String::new()),
			("", tip) => (tip.into(), String::new()),
			(name, tip) => label(name, tip),
		}
	}
}

pub fn exists(window: isize) -> bool {
	// SAFETY: accepts any handle.
	unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool()
}

/// Apps open their menu at the mouse, or at `at`.
pub fn click(icon: &Icon, click: Click, at: (i32, i32)) {
	let window = HWND(icon.id.window as *mut _);
	// SAFETY: accepts any handle, and posting doesn't wait for the app.
	unsafe {
		let mut process = 0;
		GetWindowThreadProcessId(window, Some(&mut process));
		// Without this, menus stay open when clicking elsewhere.
		let _ = AllowSetForegroundWindow(process);
		for (message, wparam, lparam) in messages(icon, click, at) {
			let _ = PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam));
		}
	}
}
