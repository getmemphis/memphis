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
use memphis_ui::{Image, load_icon};
use windows::{
	Win32::{
		Foundation::*, Graphics::Imaging::*, System::Com::*, UI::WindowsAndMessaging::PostMessageW,
	},
	core::{HSTRING, Result},
};

use crate::ICONS;

struct Wanted {
	entry: String,
	icon: Icon,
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
			if matches!(entry.icon, Icon::Tile(_)) {
				continue;
			}
			if !self.asked.insert(entry.id.clone()) {
				continue;
			}
			let worker = self.worker.get_or_insert_with(|| {
				let (sender, receiver) = mpsc::channel();
				let (window, arrived) = (window.0 as isize, self.arrived.clone());
				thread::spawn(move || work(window, receiver, &arrived));
				sender
			});
			let (entry, icon) = (entry.id.clone(), &entry.icon);
			let _ = worker.send(Wanted {
				entry,
				icon: icon.clone(),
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
		if let Ok(image) = load(&wanted.icon, wanted.pixels) {
			arrived.lock().unwrap().push((wanted.entry, image));
			// SAFETY: accepts any handle.
			let _ =
				unsafe { PostMessageW(Some(HWND(window as *mut _)), ICONS, WPARAM(0), LPARAM(0)) };
		}
	}
	// SAFETY: see above.
	unsafe { CoUninitialize() };
}

fn load(icon: &Icon, pixels: i32) -> Result<Image> {
	match icon {
		Icon::Tile(_) => Err(E_INVALIDARG.into()),
		Icon::App(id) => load_icon(&format!("shell:AppsFolder\\{id}").into(), pixels),
		Icon::File(path) => load_icon(&path.as_path().into(), pixels),
		Icon::Picture(path) => load_picture(&path.as_path().into()),
	}
}

fn load_picture(path: &HSTRING) -> Result<Image> {
	// SAFETY: COM calls on one thread, and the buffer is as big as the picture.
	unsafe {
		let factory: IWICImagingFactory =
			CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
		let decoder = factory.CreateDecoderFromFilename(
			path,
			None,
			GENERIC_READ,
			WICDecodeMetadataCacheOnDemand,
		)?;
		let frame = decoder.GetFrame(0)?;
		let picture = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame)?;
		let (mut width, mut height) = (0, 0);
		picture.GetSize(&mut width, &mut height)?;
		if width > 256 || height > 256 {
			// Not an icon, whatever it is.
			return Err(E_FAIL.into());
		}
		let mut pixels = vec![0; (width * height * 4) as usize];
		picture.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
		Ok(Image {
			width,
			height,
			pixels,
		})
	}
}
