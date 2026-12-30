//! Loads the icons of the visible entries, away from the main thread.

use std::{
	collections::{HashMap, HashSet},
	sync::{
		Arc, Mutex,
		mpsc::{self, Receiver, Sender},
	},
	thread,
};

use memphis_core::launcher::{Entry, Icon};
use memphis_ui::Image;
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::*,
		System::Com::*,
		UI::{Shell::*, WindowsAndMessaging::PostMessageW},
	},
	core::{HSTRING, Result},
};

use crate::ICONS;

struct Wanted {
	entry: String,
	/// What the shell calls it.
	path: String,
	pixels: i32,
}

#[derive(Default)]
pub struct Icons {
	loaded: HashMap<String, Image>,
	asked: HashSet<String>,
	/// Loaded, but not picked up yet.
	arrived: Arc<Mutex<Vec<(String, Image)>>>,
	/// Runs while the panel is open.
	worker: Option<Sender<Wanted>>,
}

impl Icons {
	/// Posts `ICONS` to the window whenever some of them are there.
	pub fn want(&mut self, window: HWND, entries: &[Entry], pixels: i32) {
		for entry in entries {
			let path = match &entry.icon {
				Icon::Tile(_) => continue,
				Icon::App(id) => format!("shell:AppsFolder\\{id}"),
				Icon::File(path) => path.to_string_lossy().into_owned(),
			};
			if !self.asked.insert(entry.id.clone()) {
				continue;
			}
			let worker = self.worker.get_or_insert_with(|| {
				let (sender, receiver) = mpsc::channel();
				let (window, arrived) = (window.0 as isize, self.arrived.clone());
				thread::spawn(move || work(window, receiver, &arrived));
				sender
			});
			let entry = entry.id.clone();
			let _ = worker.send(Wanted {
				entry,
				path,
				pixels,
			});
		}
	}

	pub fn arrived(&mut self) {
		self.loaded.extend(self.arrived.lock().unwrap().drain(..));
	}

	pub fn loaded(&self) -> &HashMap<String, Image> {
		&self.loaded
	}

	/// Frees them. A late one goes to a list nobody reads.
	pub fn close(&mut self) {
		*self = Self::default();
	}
}

fn work(window: isize, wanted: Receiver<Wanted>, arrived: &Mutex<Vec<(String, Image)>>) {
	// SAFETY: closed below, on the same thread.
	let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
	for wanted in wanted {
		if let Ok(image) = load(&wanted.path, wanted.pixels) {
			arrived.lock().unwrap().push((wanted.entry, image));
			// SAFETY: accepts any handle.
			let _ =
				unsafe { PostMessageW(Some(HWND(window as *mut _)), ICONS, WPARAM(0), LPARAM(0)) };
		}
	}
	// SAFETY: see above.
	unsafe { CoUninitialize() };
}

fn load(path: &str, pixels: i32) -> Result<Image> {
	// SAFETY: the buffer has the size the header says, and the bitmap is freed
	// after its last use.
	unsafe {
		let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
		let size = SIZE {
			cx: pixels,
			cy: pixels,
		};
		let bitmap = item.GetImage(size, SIIGBF_ICONONLY)?;
		let mut info = BITMAP::default();
		let known = GetObjectW(
			bitmap.into(),
			size_of_val(&info) as i32,
			Some((&raw mut info).cast()),
		);
		let (width, height) = (info.bmWidth, info.bmHeight.abs());
		let mut pixels = vec![0; (width * height * 4) as usize];
		let header = BITMAPINFOHEADER {
			biSize: size_of::<BITMAPINFOHEADER>() as u32,
			biWidth: width,
			// From top to bottom.
			biHeight: -height,
			biPlanes: 1,
			biBitCount: 32,
			biCompression: BI_RGB.0,
			..Default::default()
		};
		let screen = GetDC(None);
		let lines = GetDIBits(
			screen,
			bitmap,
			0,
			height as u32,
			Some(pixels.as_mut_ptr().cast()),
			&mut BITMAPINFO {
				bmiHeader: header,
				..Default::default()
			},
			DIB_RGB_COLORS,
		);
		ReleaseDC(None, screen);
		let _ = DeleteObject(bitmap.into());
		if known == 0 || lines == 0 {
			return Err(E_FAIL.into());
		}
		premultiply(&mut pixels);
		Ok(Image {
			width: width as u32,
			height: height as u32,
			pixels,
		})
	}
}

/// The shell doesn't say which kind of pixels it gives.
fn premultiply(pixels: &mut [u8]) {
	let (pixels, _) = pixels.as_chunks_mut::<4>();
	if pixels.iter().all(|p| p[3] == 0) {
		// Without transparency.
		pixels.iter_mut().for_each(|p| p[3] = 255);
	} else if pixels.iter().any(|p| p[..3].iter().any(|c| *c > p[3])) {
		for [b, g, r, a] in pixels {
			for color in [b, g, r] {
				*color = (u16::from(*color) * u16::from(*a) / 255) as u8;
			}
		}
	}
}
