//! Which program a window belongs to, and the icon of that.

use std::{
	collections::{HashMap, HashSet},
	sync::{
		Arc, Mutex,
		mpsc::{self, Receiver, Sender},
	},
	thread,
};

use memphis_core::geometry::WindowId;
use memphis_ui::{Image, load_icon};
use windows::{
	Win32::{
		Foundation::*,
		System::{Com::*, Threading::*},
		UI::WindowsAndMessaging::*,
	},
	core::PWSTR,
};

use crate::ICONS;

type Arrived = Arc<Mutex<Vec<(String, Image)>>>;

#[derive(Default)]
pub struct Icons {
	loaded: HashMap<String, Image>,
	/// With the size.
	asked: HashSet<(String, i32)>,
	/// Loaded, but not picked up yet.
	arrived: Arrived,
	worker: Option<Sender<(String, i32)>>,
}

impl Icons {
	/// Posts `ICONS` to the window when it is there.
	pub fn want(&mut self, window: HWND, program: &str, pixels: i32) {
		if program.is_empty() || !self.asked.insert((program.into(), pixels)) {
			return;
		}
		let worker = self.worker.get_or_insert_with(|| {
			let (sender, receiver) = mpsc::channel();
			let (window, arrived) = (window.0 as isize, self.arrived.clone());
			thread::spawn(move || work(window, &receiver, &arrived));
			sender
		});
		let _ = worker.send((program.into(), pixels));
	}

	pub fn arrived(&mut self) {
		for (program, image) in self.arrived.lock().unwrap().drain(..) {
			// With two scalings, the sharper one is good for both.
			let old = self.loaded.get(&program).map_or(0, |i| i.width);
			if image.width >= old {
				self.loaded.insert(program, image);
			}
		}
	}

	pub fn get(&self, program: &str) -> Option<&Image> {
		self.loaded.get(program)
	}
}

fn work(window: isize, wanted: &Receiver<(String, i32)>, arrived: &Mutex<Vec<(String, Image)>>) {
	// SAFETY: closed below, on the same thread.
	let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
	for (program, pixels) in wanted {
		if let Ok(image) = load_icon(&program.as_str().into(), pixels) {
			arrived.lock().unwrap().push((program, image));
			let window = HWND(window as *mut _);
			// SAFETY: accepts any handle.
			let _ = unsafe { PostMessageW(Some(window), ICONS, WPARAM(0), LPARAM(0)) };
		}
	}
	// SAFETY: see above.
	unsafe { CoUninitialize() };
}

/// The path of the program, or nothing if Windows doesn't tell. Never waits
/// for the program itself.
pub fn program(window: WindowId) -> String {
	let mut path = [0; 1024];
	let mut length = path.len() as u32;
	// SAFETY: the buffer is as long as said, and the handle is closed.
	unsafe {
		let mut id = 0;
		GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut id));
		let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
			return String::new();
		};
		let buffer = PWSTR(path.as_mut_ptr());
		let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer, &mut length);
		let _ = CloseHandle(process);
		match found {
			Ok(()) => String::from_utf16_lossy(&path[..length as usize]),
			Err(_) => String::new(),
		}
	}
}
