use std::{
	collections::{HashMap, HashSet},
	env, fs,
	path::Path,
};

use memphis_core::{
	config::LauncherConfig,
	launcher::{
		Entry, Mode,
		finder::Finder,
		run::{self, Program},
	},
};
use memphis_ui::program_name;
use windows::Win32::Foundation::HWND;

use super::{Listed, Source};
use crate::open::{Action, How};

/// Commands.
pub struct Run {
	all: Listed<Program>,
	/// Read again when somebody asks. Most of the time nobody does.
	old: bool,
	text: String,
}

impl Run {
	pub fn new(window: HWND) -> Self {
		let run = Self {
			all: Listed::new(window),
			old: false,
			text: String::new(),
		};
		// Late programs would be listed below the typed text.
		run.read();
		run
	}

	fn read(&self) {
		let known: HashMap<_, _> = (self.all.get().iter())
			.map(|p| (p.path.clone(), p.detail.clone()))
			.collect();
		self.all.read(move || Some(list(&known)));
	}
}

impl Source for Run {
	fn mode(&self) -> Mode {
		Mode::Run
	}

	fn refresh(&mut self, _: &LauncherConfig) {
		self.old = true;
	}

	fn find(&mut self, finder: &Finder) -> Vec<Entry> {
		if std::mem::take(&mut self.old) {
			self.read();
		}
		self.text = finder.text().into();
		run::entries(finder.text(), &self.all.get())
	}

	fn open(&self, id: &str, how: How) -> Option<Action> {
		let path = id.strip_prefix("run:")?;
		let expand = |text: &str| run::expand(text, |name| env::var(name).ok());
		let (program, args) = run::parse(&self.text);
		let (file, args) = match path {
			// A path with spaces and without quotes.
			"" if Path::new(&expand(&self.text)).exists() => (expand(&self.text), String::new()),
			"" => (expand(program), expand(args)),
			path => (path.into(), expand(args)),
		};
		if how == How::Folder {
			let file = Path::new(&file);
			let there = file.is_absolute() && file.exists();
			return there.then(|| Action::Show(file.display().to_string()));
		}
		Some(Action::Start {
			name: file.clone(),
			file,
			args,
			admin: how == How::Admin,
		})
	}

	fn busy(&self) -> bool {
		self.all.is_missing()
	}
}

/// The programs in the folders of the PATH. The first one with a name wins,
/// as everywhere in Windows.
fn list(known: &HashMap<std::path::PathBuf, String>) -> Vec<Program> {
	let mut seen = HashSet::new();
	let mut all = Vec::new();
	let folders = env::var_os("PATH").unwrap_or_default();
	for folder in env::split_paths(&folders).filter(|f| f.is_absolute()) {
		for file in fs::read_dir(folder).into_iter().flatten().flatten() {
			let path = file.path();
			let kind = path.extension().unwrap_or_default().to_ascii_lowercase();
			let kinds = ["exe", "com", "bat", "cmd", "msc"];
			let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
				continue;
			};
			if kinds.iter().any(|k| kind == *k) && seen.insert(name.to_lowercase()) {
				all.push(Program {
					name: name.into(),
					detail: known
						.get(&path)
						.cloned()
						.unwrap_or_else(|| program_name(&path).unwrap_or_default()),
					path,
				});
			}
		}
	}
	all
}
