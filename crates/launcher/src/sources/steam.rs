use std::{
	collections::HashSet,
	fs,
	path::{Path, PathBuf},
};

use memphis_core::{
	config::LauncherConfig,
	launcher::{
		Entry, Group, Icon, Mode,
		finder::Finder,
		steam::{self, Game},
	},
};
use windows::{
	Win32::{Foundation::*, System::Registry::*},
	core::{PCWSTR, w},
};

use super::{Listed, Source};
use crate::open::{Action, How};

/// The installed games of all Steam libraries.
pub struct Steam {
	all: Listed<Installed>,
	running: u32,
}

#[derive(PartialEq)]
struct Installed {
	game: Game,
	folder: PathBuf,
	icon: Option<PathBuf>,
}

impl Steam {
	pub fn new(window: HWND) -> Self {
		Self {
			all: Listed::new(window),
			running: 0,
		}
	}
}

impl Source for Steam {
	fn mode(&self) -> Mode {
		Mode::Search
	}

	fn refresh(&mut self, _: &LauncherConfig) {
		self.running = running();
		self.all
			.read(|| Some(folder().map(|f| list(&f)).unwrap_or_default()));
	}

	fn find(&mut self, finder: &Finder) -> Vec<Entry> {
		let entry = |installed: &Installed| {
			let game = &installed.game;
			let id = id(game);
			let found = finder.find(&id, &game.name)?;
			let detail = match () {
				() if found.last => "Last opened",
				() if game.id == self.running => "Running",
				() => "",
			};
			let icon = installed.icon.clone().map(Icon::Picture);
			Some(Entry {
				id,
				name: game.name.clone(),
				detail: detail.into(),
				icon: icon.unwrap_or(Icon::Tile("gamepad")),
				group: Group::Apps,
				matched: found.matched,
				score: found.score,
			})
		};
		self.all.get().iter().filter_map(entry).collect()
	}

	fn open(&self, wanted: &str, how: How) -> Option<Action> {
		let all = self.all.get();
		let installed = all.iter().find(|i| id(&i.game) == wanted)?;
		if how == How::Folder {
			return Some(Action::Show(installed.folder.display().to_string()));
		}
		Some(Action::Start {
			name: installed.game.name.clone(),
			file: format!("steam://rungameid/{}", installed.game.id),
			args: String::new(),
			// Steam decides how a game runs.
			admin: false,
		})
	}
}

fn id(game: &Game) -> String {
	format!("steam:{}", game.id)
}

fn list(steam: &Path) -> Vec<Installed> {
	let file = steam.join(r"steamapps\libraryfolders.vdf");
	let mut libraries = steam::libraries(&fs::read_to_string(file).unwrap_or_default());
	libraries.push(steam.into());
	let mut seen = HashSet::new();
	let mut all = Vec::new();
	for library in libraries {
		let apps = library.join("steamapps");
		// Can be on a drive that isn't plugged in.
		for file in fs::read_dir(&apps).into_iter().flatten().flatten() {
			let name = file.file_name();
			let name = name.to_string_lossy();
			if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
				continue;
			}
			let game = fs::read_to_string(file.path()).ok();
			if let Some(game) = game.and_then(|g| steam::game(&g))
				&& seen.insert(game.id)
			{
				all.push(Installed {
					folder: apps.join("common").join(&game.folder),
					icon: icon(steam, game.id),
					game,
				});
			}
		}
	}
	all
}

fn icon(steam: &Path, game: u32) -> Option<PathBuf> {
	let cache = steam.join(r"appcache\librarycache");
	// Where older versions of Steam put it.
	let old = cache.join(format!("{game}_icon.jpg"));
	if old.exists() {
		return Some(old);
	}
	let files = fs::read_dir(cache.join(game.to_string())).ok()?;
	let mut files = files.flatten();
	let icon = files.find(|f| steam::is_icon(&f.file_name().to_string_lossy()));
	Some(icon?.path())
}

const KEY: PCWSTR = w!(r"Software\Valve\Steam");

fn folder() -> Option<PathBuf> {
	let mut buffer = [0u16; 1024];
	let mut size = size_of_val(&buffer) as u32;
	// SAFETY: writes no more than `size` bytes, and always ends the text.
	let result = unsafe {
		RegGetValueW(
			HKEY_CURRENT_USER,
			KEY,
			w!("SteamPath"),
			RRF_RT_REG_SZ,
			None,
			Some(buffer.as_mut_ptr().cast()),
			Some(&mut size),
		)
	};
	let length = (size as usize / 2).checked_sub(1)?;
	let folder = String::from_utf16_lossy(&buffer[..length]);
	(result == ERROR_SUCCESS && !folder.is_empty()).then(|| folder.replace('/', "\\").into())
}

/// The game Steam says is running, or 0.
fn running() -> u32 {
	let mut game = 0u32;
	let mut size = 4;
	// SAFETY: writes no more than the 4 bytes of `game`.
	let _ = unsafe {
		RegGetValueW(
			HKEY_CURRENT_USER,
			KEY,
			w!("RunningAppID"),
			RRF_RT_REG_DWORD,
			None,
			Some((&raw mut game).cast()),
			Some(&mut size),
		)
	};
	game
}
