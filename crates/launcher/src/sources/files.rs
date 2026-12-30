use std::{
	collections::{HashMap, VecDeque},
	fs,
	os::windows::fs::MetadataExt,
	path::{Path, PathBuf},
	sync::{Arc, Condvar, Mutex},
	thread,
	time::{SystemTime, UNIX_EPOCH},
};

use memphis_core::{
	config::LauncherConfig,
	launcher::{
		Entry, Group, Icon, Mode,
		files::{self, Files},
		finder::Finder,
		history::History,
	},
};
use windows::{
	Win32::{Foundation::HWND, Storage::FileSystem::*, UI::Shell::*},
	core::HSTRING,
};

use super::{Source, apps, changed};
use crate::open::{Action, How};

/// Enough for a home folder. More would make searching slow.
const MAX: usize = 50_000;
/// Shorter texts fit nearly everything.
const LETTERS: usize = 2;

/// Files and folders of the user.
pub struct Documents {
	window: isize,
	/// While the panel is open.
	session: Option<Arc<Session>>,
	/// Folders that are being read, and who wants them next. One that doesn't
	/// answer is only asked once at a time.
	reading: Arc<Mutex<HashMap<PathBuf, Option<Arc<Session>>>>>,
	history: Arc<History>,
}

#[derive(Default)]
struct Session {
	state: Mutex<State>,
	/// There is something to search for, or it closed.
	wake: Condvar,
}

#[derive(Default)]
struct State {
	closed: bool,
	/// The folders that are read completely.
	folders: Vec<Arc<Files>>,
	/// How many are still being read.
	reading: usize,
	count: usize,
	full: bool,
	wanted: Option<String>,
	/// `found` is for something else, or for fewer folders.
	outdated: bool,
	found: Option<(String, Vec<Entry>)>,
}

impl Session {
	/// Nothing more has to be read.
	fn is_done(&self) -> bool {
		let state = self.state.lock().unwrap();
		state.closed || state.full
	}

	fn add(&self, files: Files) {
		let mut state = self.state.lock().unwrap();
		state.folders.push(Arc::new(files));
		state.reading -= 1;
		state.outdated = true;
		self.wake.notify_one();
	}
}

impl Documents {
	pub fn new(window: HWND) -> Self {
		Self {
			window: window.0 as isize,
			session: None,
			reading: Arc::default(),
			history: Arc::default(),
		}
	}
}

impl Source for Documents {
	fn mode(&self) -> Mode {
		Mode::Search
	}

	fn opened(&mut self, config: &LauncherConfig, history: &History) {
		self.history = Arc::new(history.clone());
		let session = Arc::new(Session::default());
		for folder in roots(&config.folders) {
			session.state.lock().unwrap().reading += 1;
			if let Some(next) = self.reading.lock().unwrap().get_mut(&folder) {
				*next = Some(session.clone());
				continue;
			}
			self.reading.lock().unwrap().insert(folder.clone(), None);
			let (mut session, reading) = (session.clone(), self.reading.clone());
			thread::spawn(move || {
				loop {
					let files = read(&folder, &session);
					session.add(files);
					let mut reading = reading.lock().unwrap();
					let Some(next) = reading.get_mut(&folder).and_then(Option::take) else {
						reading.remove(&folder);
						return;
					};
					session = next;
				}
			});
		}
		let (window, history) = (self.window, self.history.clone());
		let searched = session.clone();
		thread::spawn(move || search(window, &searched, &history));
		self.session = Some(session);
	}

	fn close(&mut self) {
		if let Some(session) = self.session.take() {
			session.state.lock().unwrap().closed = true;
			session.wake.notify_one();
		}
	}

	fn find(&mut self, finder: &Finder) -> Vec<Entry> {
		let Some(session) = &self.session else {
			return Vec::new();
		};
		let text = finder.text();
		let mut state = session.state.lock().unwrap();
		if text.chars().count() < LETTERS {
			state.wanted = None;
			drop(state);
			return recent(finder);
		}
		if state.wanted.as_deref() != Some(text) {
			state.wanted = Some(text.into());
			state.outdated = true;
			session.wake.notify_one();
		}
		let found = state.found.as_ref().filter(|(t, _)| t == text);
		found
			.map(|(_, entries)| entries.clone())
			.unwrap_or_default()
	}

	fn open(&self, id: &str, how: How) -> Option<Action> {
		let file = id.strip_prefix("file:")?.to_string();
		Some(match how {
			How::Folder => Action::Show(file),
			_ => Action::Start {
				name: file.clone(),
				file,
				args: String::new(),
				admin: how == How::Admin,
			},
		})
	}

	fn busy(&self) -> bool {
		self.session.as_ref().is_some_and(|session| {
			let state = session.state.lock().unwrap();
			let found = state.found.as_ref().map(|(text, _)| text);
			state.wanted.is_some()
				&& (state.reading > 0 || state.outdated || found != state.wanted.as_ref())
		})
	}

	fn hint(&self) -> Option<String> {
		let state = self.session.as_ref()?.state.lock().unwrap();
		(state.full && state.wanted.is_some()).then(|| "Searching the first 50 000 files".into())
	}
}

/// Files that were opened before, among the apps.
fn recent(finder: &Finder) -> Vec<Entry> {
	let entry = |path: &str| {
		let id = format!("file:{path}");
		let path = Path::new(path);
		// Any other drive can take long to answer.
		let root = path.ancestors().last()?;
		// SAFETY: the string outlives the call.
		let kind = unsafe { GetDriveTypeW(&HSTRING::from(root)) };
		if kind != DRIVE_FIXED || !path.exists() {
			return None;
		}
		let name = path.file_name()?.to_string_lossy().into_owned();
		let found = finder.find(&id, &name)?;
		Some(Entry {
			detail: match found.last {
				true => "Last opened".into(),
				false => files::folder_name(path),
			},
			id,
			name,
			icon: Icon::File(path.into()),
			group: Group::Apps,
			matched: found.matched,
			score: found.score,
		})
	};
	finder.opened("file:").filter_map(entry).take(20).collect()
}

const DRIVE_FIXED: u32 = 3;

/// The user's own folders and the ones from the config, without those that
/// are inside of another one.
fn roots(more: &[PathBuf]) -> Vec<PathBuf> {
	let own = [
		FOLDERID_Desktop,
		FOLDERID_Documents,
		FOLDERID_Downloads,
		FOLDERID_Pictures,
		FOLDERID_Videos,
		FOLDERID_Music,
	];
	// SAFETY: a plain call. The string is ours afterwards.
	let own = own.iter().filter_map(|id| unsafe {
		let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
		Some(PathBuf::from(apps::text(path)))
	});
	let all: Vec<_> = own.chain(more.iter().cloned()).collect();
	let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
	let mut roots: Vec<PathBuf> = Vec::new();
	for (at, folder) in all.iter().enumerate() {
		let inside = |(other, parent): (usize, &PathBuf)| {
			let (folder, parent) = (lower(folder), lower(parent));
			other != at && folder.starts_with(&parent) && (folder != parent || other < at)
		};
		if !all.iter().enumerate().any(inside) {
			roots.push(folder.clone());
		}
	}
	roots
}

/// Folders near the top first, in case there is too much.
fn read(root: &Path, session: &Session) -> Files {
	let mut files = Files::default();
	let mut next = VecDeque::from([root.to_path_buf()]);
	while let Some(folder) = next.pop_front() {
		if session.is_done() {
			break;
		}
		let Ok(entries) = fs::read_dir(&folder) else {
			continue;
		};
		let at = files.add_folder(folder);
		let mut added = 0;
		for entry in entries.flatten() {
			let Ok(data) = entry.metadata() else { continue };
			let hidden = (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0;
			if data.file_type().is_symlink() || data.file_attributes() & hidden != 0 {
				continue;
			}
			if let Some(name) = entry.file_name().to_str() {
				files.add(at, name);
				added += 1;
			}
			if data.is_dir() {
				next.push_back(entry.path());
			}
		}
		let mut state = session.state.lock().unwrap();
		state.count += added;
		state.full |= state.count >= MAX;
	}
	files
}

fn search(window: isize, session: &Session, history: &History) {
	loop {
		let (text, folders) = {
			let idle = |s: &mut State| !s.closed && !(s.outdated && s.wanted.is_some());
			let state = session.state.lock().unwrap();
			let mut state = session.wake.wait_while(state, idle).unwrap();
			if state.closed {
				return;
			}
			state.outdated = false;
			(
				state.wanted.clone().unwrap_or_default(),
				state.folders.clone(),
			)
		};
		let now = SystemTime::now().duration_since(UNIX_EPOCH);
		let finder = Finder::new(&text, history, now.map_or(0, |t| t.as_secs()));
		let folders: Vec<_> = folders.iter().map(|f| &**f).collect();
		let changed_mind = || {
			let state = session.state.lock().unwrap();
			state.closed || state.wanted.as_deref() != Some(&text)
		};
		if let Some(entries) = files::search(&folders, &finder, changed_mind) {
			session.state.lock().unwrap().found = Some((text.clone(), entries));
			changed(window);
		}
	}
}
