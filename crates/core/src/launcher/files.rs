//! Searching a lot of files by name.

use std::{
	cmp::Reverse,
	path::{Path, PathBuf},
};

use super::{
	Entry, Group, Icon,
	finder::{Finder, Found},
	matching,
};

/// More than this many results help nobody.
const RESULTS: usize = 50;

/// Everything in one of the searched folders. Small, since there can be
/// many thousands.
#[derive(Default)]
pub struct Files {
	folders: Vec<PathBuf>,
	/// The place of its folder, and its name.
	files: Vec<(u32, Box<str>)>,
}

impl Files {
	/// Returns what `add` needs.
	pub fn add_folder(&mut self, path: PathBuf) -> u32 {
		self.folders.push(path);
		(self.folders.len() - 1) as u32
	}

	pub fn add(&mut self, folder: u32, name: &str) {
		self.files.push((folder, name.into()));
	}
}

/// The best ones. None if `stop` said so before it was done.
pub fn search(all: &[&Files], finder: &Finder, stop: impl Fn() -> bool) -> Option<Vec<Entry>> {
	let mut found = Vec::new();
	let everything = all.iter().flat_map(|a| a.files.iter().map(move |f| (a, f)));
	for (at, (files, (folder, name))) in everything.enumerate() {
		if at % 1024 == 0 && stop() {
			return None;
		}
		// Making a path for each would take most of the time.
		if matching::find(finder.text(), name).is_none() {
			continue;
		}
		let path = files.folders[*folder as usize].join(&**name);
		if let Some(fits) = finder.find(&id(&path), name) {
			found.push((fits, path, &**name));
		}
	}
	found.sort_by_key(|(fits, _, _)| Reverse(fits.score));
	found.truncate(RESULTS);
	let entry = |(fits, path, name): (Found, PathBuf, &str)| Entry {
		id: id(&path),
		name: name.to_string(),
		detail: folder_name(&path),
		icon: Icon::File(path),
		group: Group::Files,
		matched: fits.matched,
		score: fits.score,
	};
	Some(found.into_iter().map(entry).collect())
}

/// Of the folder it is in.
pub fn folder_name(path: &Path) -> String {
	let name = path.parent().and_then(Path::file_name);
	name.unwrap_or_default().to_string_lossy().into_owned()
}

pub fn id(path: &Path) -> String {
	format!("file:{}", path.display())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::launcher::history::History;

	fn files() -> Files {
		let mut files = Files::default();
		let documents = files.add_folder("/home/Documents".into());
		let taxes = files.add_folder("/home/Documents/taxes".into());
		files.add(documents, "my notes.txt");
		files.add(taxes, "notes 2026.txt");
		files.add(taxes, "other.pdf");
		files
	}

	fn find(text: &str, history: &str) -> Vec<Entry> {
		let history = History::parse(history);
		let finder = Finder::new(text, &history, 10);
		search(&[&files(), &Files::default()], &finder, || false).unwrap()
	}

	#[test]
	fn finds_files_best_first() {
		let found = find("notes", "");
		let names: Vec<_> = found.iter().map(|e| e.name.as_str()).collect();
		assert_eq!(names, ["notes 2026.txt", "my notes.txt"]);
		assert_eq!(found[0].detail, "taxes");
		assert_eq!(found[0].group, Group::Files);
		let path = Path::new("/home/Documents/taxes/notes 2026.txt");
		assert_eq!(found[0].icon, Icon::File(path.into()));
		assert_eq!(found[0].id, id(path));
	}

	#[test]
	fn often_opened_ones_move_up() {
		let mut files = Files::default();
		let folder = files.add_folder("/f".into());
		for n in 0..200 {
			files.add(folder, &format!("a{n:03}"));
		}
		let history = History::parse("9 5 file:/f/a180\n");
		let finder = Finder::new("a", &history, 10);
		let found = search(&[&files], &finder, || false).unwrap();
		assert_eq!(found.len(), RESULTS);
		assert_eq!(
			(found[0].name.as_str(), found[1].name.as_str()),
			("a180", "a000")
		);
	}

	#[test]
	fn can_be_stopped() {
		let history = History::default();
		assert!(search(&[&files()], &Finder::new("o", &history, 0), || true).is_none());
	}
}
