use std::{
	collections::HashSet,
	sync::{
		Arc, Mutex,
		atomic::{AtomicBool, Ordering},
	},
	thread,
};

use memphis_core::{
	config::LauncherConfig,
	launcher::{Entry, Mode, apps::App, finder::Finder},
};
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
		Storage::{EnhancedStorage::*, Packaging::Appx::GetApplicationUserModelId},
		System::{Com::*, Threading::*},
		UI::{
			Shell::{PropertiesSystem::*, *},
			WindowsAndMessaging::*,
		},
	},
	core::{BOOL, PWSTR, Result},
};

use super::{Source, changed};
use crate::open::{Action, How};

/// Everything in the Start menu.
pub struct Apps {
	window: HWND,
	all: Arc<Mutex<Vec<App>>>,
	listing: Arc<AtomicBool>,
	running: HashSet<String>,
}

impl Apps {
	pub fn new(window: HWND) -> Self {
		Self {
			window,
			all: Arc::default(),
			listing: Arc::default(),
			running: HashSet::new(),
		}
	}
}

impl Source for Apps {
	fn mode(&self) -> Mode {
		Mode::Search
	}

	fn refresh(&mut self, _: &LauncherConfig) {
		self.running = running();
		if self.listing.swap(true, Ordering::Relaxed) {
			return;
		}
		let (all, listing) = (self.all.clone(), self.listing.clone());
		let window = self.window.0 as isize;
		thread::spawn(move || {
			// Without a new list the old one stays.
			let new = list().unwrap_or_default();
			let mut all = all.lock().unwrap();
			listing.store(false, Ordering::Relaxed);
			if !new.is_empty() && *all != new {
				*all = new;
				drop(all);
				changed(window);
			}
		});
	}

	fn find(&mut self, finder: &Finder) -> Vec<Entry> {
		let all = self.all.lock().unwrap();
		let entries = all.iter().filter_map(|a| a.entry(finder, &self.running));
		entries.collect()
	}

	fn open(&self, id: &str, how: How) -> Option<Action> {
		let id = id.strip_prefix("app:")?;
		let all = self.all.lock().unwrap();
		let app = all.iter().find(|a| a.id == id)?;
		let link = |s: &str| s.contains("://");
		if how == How::Folder {
			let file = app.target.contains('\\') && !link(&app.target);
			return file.then(|| Action::Show(app.target.clone()));
		}
		Some(Action::Start {
			name: app.name.clone(),
			file: match link(id) {
				true => id.into(),
				false => format!("shell:AppsFolder\\{id}"),
			},
			args: String::new(),
			admin: how == How::Admin,
		})
	}

	fn busy(&self) -> bool {
		self.listing.load(Ordering::Relaxed) && self.all.lock().unwrap().is_empty()
	}
}

/// Takes ownership of a string from the shell.
fn text(text: PWSTR) -> String {
	// SAFETY: the shell gave us a string that ends, and leaves freeing to us.
	unsafe {
		let owned = text.to_string().unwrap_or_default();
		CoTaskMemFree(Some(text.0.cast()));
		owned
	}
}

fn list() -> Result<Vec<App>> {
	// SAFETY: COM calls on one thread, and all objects are gone before it is
	// closed.
	unsafe {
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let result = list_with_com();
		CoUninitialize();
		result
	}
}

fn list_with_com() -> Result<Vec<App>> {
	let mut apps = Vec::new();
	// SAFETY: plain COM calls.
	unsafe {
		let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
		let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
		loop {
			let mut next = [None];
			let _ = items.Next(&mut next, None);
			let [Some(item)] = next else { break };
			let (Ok(name), Ok(id)) = (
				item.GetDisplayName(SIGDN_NORMALDISPLAY),
				item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING),
			) else {
				continue;
			};
			let target = windows::core::Interface::cast::<IShellItem2>(&item)
				.and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath));
			let app = App {
				id: text(id),
				name: text(name),
				target: target.map(text).unwrap_or_default(),
			};
			if app.is_wanted() {
				apps.push(app);
			}
		}
	}
	Ok(apps)
}

/// The ids and programs of everything with a window, in lower case.
fn running() -> HashSet<String> {
	unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
		// SAFETY: `found` is the set below, which outlives the enumeration.
		let found = unsafe { &mut *(found.0 as *mut HashSet<String>) };
		add_program(window, found);
		true.into()
	}
	let mut found = HashSet::new();
	// SAFETY: the callback only uses `found`, during this call.
	let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut found as isize)) };
	found
}

fn add_program(window: HWND, found: &mut HashSet<String>) {
	// SAFETY: pointers to locals of the given sizes.
	unsafe {
		let mut cloaked = 0u32;
		let size = size_of_val(&cloaked) as u32;
		let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size);
		if !IsWindowVisible(window).as_bool() || cloaked != 0 {
			return;
		}
		let mut class = [0; 64];
		let length = GetClassNameW(window, &mut class) as usize;
		match String::from_utf16_lossy(&class[..length]).as_str() {
			"CabinetWClass" => {
				found.insert("microsoft.windows.explorer".into());
				return;
			}
			// Belongs to Windows and not to the app inside of it.
			"ApplicationFrameWindow" => {
				let id = SHGetPropertyStoreForWindow::<IPropertyStore>(window)
					.and_then(|store| store.GetValue(&PKEY_AppUserModel_ID));
				found.extend(id.map(|id| id.to_string().to_lowercase()));
				return;
			}
			_ => (),
		}
		let mut process = 0;
		GetWindowThreadProcessId(window, Some(&mut process));
		let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
			return;
		};
		let mut buffer = [0; 1024];
		let start = PWSTR(buffer.as_mut_ptr());
		let mut length = buffer.len() as u32;
		if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, start, &mut length).is_ok() {
			found.insert(start.to_string().unwrap_or_default().to_lowercase());
		}
		let mut length = buffer.len() as u32;
		if GetApplicationUserModelId(process, &mut length, Some(start)) == ERROR_SUCCESS {
			found.insert(start.to_string().unwrap_or_default().to_lowercase());
		}
		let _ = CloseHandle(process);
	}
}
