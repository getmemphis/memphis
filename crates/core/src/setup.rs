//! What setup decides and does to files: where memphis may go, what belongs to it, and what is on
//! each page. All sizes are pixels at 100% scaling.

use std::{
	fs, io,
	path::{Path, PathBuf},
};

use crate::{quick::Area, retry::retry_in_use, version::Version};

/// What uninstalling may delete from the folder. Anything else was put there by
/// someone else and stays.
const FILES: [&str; 11] = [
	"memphis.exe",
	"uninstall.exe",
	"current",
	"next",
	"previous",
	"bad",
	"stub",
	"update.log",
	"autostart.log",
	"versions",
	"memphis.ico",
];

/// Whether something in the memphis folder is ours. Also what an interrupted
/// write left behind.
pub fn is_ours(name: &str) -> bool {
	let name = name.to_lowercase();
	let whole = name.strip_suffix(".tmp").or(name.strip_suffix(".new"));
	FILES.contains(&whole.unwrap_or(&name))
}

/// What is in the folder someone chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
	/// Or it doesn't exist yet.
	Nothing,
	Memphis,
	SomethingElse,
}

pub fn inside<'a>(names: impl IntoIterator<Item = &'a str>) -> Inside {
	let names: Vec<_> = names.into_iter().collect();
	if names.is_empty() {
		Inside::Nothing
	} else if names.iter().any(|n| n.eq_ignore_ascii_case("memphis.exe"))
		// A restore point only takes the programs away.
		|| names.iter().all(|n| is_ours(n))
	{
		Inside::Memphis
	} else {
		Inside::SomethingElse
	}
}

/// Why memphis can't go there. `folder` has no variables like
/// `%LOCALAPPDATA%` in it anymore.
pub fn folder_problem(folder: &str, inside: Inside) -> Option<&'static str> {
	let bytes = folder.as_bytes();
	let on_a_drive =
		bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
	if !on_a_drive || folder.contains('%') {
		return Some("Choose a folder on a drive, like C:\\memphis.");
	}
	if folder[2..].contains([',', '"', ':', '<', '>', '|', '?', '*', '/']) {
		return Some("The name of the folder can't contain any of , \" : < > | ? * /");
	}
	if folder.split('\\').any(|part| part == ".." || part == ".") {
		return Some("Choose a folder on a drive, like C:\\memphis.");
	}
	match inside {
		Inside::SomethingElse => {
			Some("There is something else in that folder. Choose an empty one.")
		}
		_ => None,
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
	RestorePoint,
	Files,
	StartMenu,
	SignIn,
	Shell,
	/// In Windows' list of apps.
	Register,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
	pub as_shell: bool,
	pub start_menu: bool,
	pub sign_in: bool,
	pub restore_point: bool,
}

impl Default for Options {
	fn default() -> Self {
		Self {
			as_shell: false,
			start_menu: true,
			sign_in: true,
			restore_point: true,
		}
	}
}

impl Options {
	/// In this order, and whether it is wanted. The shell comes last, so nobody
	/// signs in to half a memphis.
	pub fn steps(&self) -> [(Step, bool); 6] {
		[
			(Step::RestorePoint, self.restore_point),
			(Step::Files, true),
			(Step::Register, true),
			(Step::StartMenu, self.start_menu),
			// The shell starts by itself.
			(Step::SignIn, self.sign_in && !self.as_shell),
			(Step::Shell, self.as_shell),
		]
	}
}

/// Why there is no restore point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPoint {
	TurnedOff,
	/// The permission prompt was answered with no.
	Refused,
	Failed,
}

impl NoPoint {
	/// The elevated process can only answer with a number.
	pub fn exit_code(self) -> i32 {
		match self {
			Self::TurnedOff => 10,
			Self::Refused => 11,
			Self::Failed => 12,
		}
	}

	/// `Ok` if there is one. Anything unknown means there is none.
	pub fn from_exit_code(code: Option<i32>) -> Result<(), Self> {
		match code {
			Some(0) => Ok(()),
			Some(10) => Err(Self::TurnedOff),
			Some(11) => Err(Self::Refused),
			_ => Err(Self::Failed),
		}
	}
}

/// How far down each part of the picture is. 0 is where it belongs, `GONE` is
/// below the street.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct City {
	pub sun: f32,
	pub tower: f32,
	pub block: f32,
	pub arch: f32,
	pub lights: Lights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lights {
	/// Day or night, after the theme.
	On,
	Off,
}

pub const GONE: f32 = 320.0;

impl City {
	pub const EMPTY: Self = Self {
		sun: 26.0,
		tower: GONE,
		block: GONE,
		arch: GONE,
		lights: Lights::On,
	};
	pub const WHOLE: Self = Self {
		sun: 0.0,
		tower: 0.0,
		block: 0.0,
		arch: 0.0,
		lights: Lights::On,
	};

	/// The tower grows with the progress, 0 to 1.
	fn building(progress: f32) -> Self {
		Self {
			tower: GONE * (1.0 - progress.clamp(0.0, 1.0)),
			..Self::WHOLE
		}
	}

	/// First the tower goes, then the arch, then the block.
	fn removing(progress: f32) -> Self {
		let part = |from: f32, to: f32| GONE * ((progress - from) / (to - from)).clamp(0.0, 1.0);
		Self {
			sun: 0.0,
			tower: part(0.0, 0.4),
			arch: part(0.3, 0.8),
			block: part(0.5, 1.0),
			lights: Lights::Off,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
	Welcome,
	License,
	Options,
	StillOpen,
	NoPoint(NoPoint),
	Working,
	Failed,
	Done,
	Confirm,
	Removing,
	Gone,
}

impl Page {
	pub fn city(self, progress: f32) -> City {
		match self {
			Self::Welcome | Self::Gone => City::EMPTY,
			Self::License => City {
				tower: GONE,
				arch: GONE,
				..City::WHOLE
			},
			Self::Options | Self::NoPoint(_) | Self::Failed => City::building(0.0),
			Self::Working => City::building(progress),
			Self::StillOpen | Self::Done => City::WHOLE,
			Self::Confirm | Self::Removing => City::removing(progress),
		}
	}
}

/// Everything that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	Minimize,
	Close,
	NextToWindows,
	AsShell,
	Folder,
	StartMenu,
	SignIn,
	RestorePoint,
	Details,
	/// Open memphis or sign out now.
	Now,
	KeepSettings,
	Cancel,
	/// The button left of the main one.
	Other,
	Main,
}

/// The texts of the buttons at the bottom: left, other and main.
pub type Buttons = (
	Option<&'static str>,
	Option<&'static str>,
	Option<&'static str>,
);

pub fn buttons(page: Page) -> Buttons {
	let cancel = Some("Cancel");
	match page {
		Page::Welcome => (cancel, None, Some("Next")),
		Page::License => (cancel, Some("Back"), Some("Next")),
		Page::Options => (cancel, Some("Back"), Some("Install")),
		Page::StillOpen => (cancel, Some("Try again"), Some("Close it for me")),
		Page::NoPoint(NoPoint::TurnedOff) => (cancel, Some("Go on without"), Some("Turn it on")),
		Page::NoPoint(_) => (cancel, Some("Go on without"), Some("Try again")),
		Page::Working => (cancel, None, None),
		Page::Failed => (None, Some("Close"), Some("Try again")),
		Page::Done => (None, None, Some("Finish")),
		Page::Confirm => (None, Some("Keep it"), Some("Remove memphis")),
		Page::Removing => (None, None, None),
		Page::Gone => (None, None, Some("Close")),
	}
}

pub const SIZE: (f32, f32) = (720.0, 480.0);
/// Where the texts begin and end.
pub const LEFT: f32 = 292.0;
pub const RIGHT: f32 = 692.0;

/// Everything on a page that can be pressed, in reading order. `width` says how
/// wide the text of a button is.
pub fn places(page: Page, options: &Options, width: impl Fn(&str) -> f32) -> Vec<(Target, Area)> {
	let area = |x, y, w, h| Area { x, y, w, h };
	let check = |y| area(LEFT, y, RIGHT - LEFT, 20.0);
	let mut places = Vec::new();
	match page {
		Page::Options => {
			places.push((Target::NextToWindows, area(LEFT, 116.0, 400.0, 60.0)));
			places.push((Target::AsShell, area(LEFT, 184.0, 400.0, 60.0)));
			places.push((Target::Folder, area(604.0, 286.0, 88.0, 36.0)));
			let mut y = 336.0;
			for (shown, target) in [
				(true, Target::StartMenu),
				(!options.as_shell, Target::SignIn),
				(true, Target::RestorePoint),
			] {
				if shown {
					places.push((target, check(y)));
					y += 28.0;
				}
			}
		}
		Page::Working => places.push((Target::Details, area(LEFT, 194.0, 100.0, 24.0))),
		Page::Done => places.push((Target::Now, check(176.0))),
		Page::Confirm => places.push((Target::KeepSettings, check(176.0))),
		_ => (),
	}
	let (cancel, other, main) = buttons(page);
	if let Some(text) = cancel {
		places.push((
			Target::Cancel,
			area(LEFT - 8.0, 424.0, width(text) + 16.0, 36.0),
		));
	}
	let wide = |text: &str| (width(text) + 32.0).max(88.0);
	let main_width = main.map(wide);
	let main_left = RIGHT - main_width.unwrap_or(0.0);
	if let Some(text) = other {
		let w = wide(text);
		places.push((Target::Other, area(main_left - 8.0 - w, 424.0, w, 36.0)));
	}
	if let Some(w) = main_width {
		places.push((Target::Main, area(main_left, 424.0, w, 36.0)));
	}
	places.push((Target::Minimize, area(618.0, 0.0, 46.0, 35.0)));
	places.push((Target::Close, area(674.0, 0.0, 46.0, 35.0)));
	places
}

/// Breaks long lines between words. Lines that belong together are joined
/// first, so the text fills the width.
pub fn wrap(text: &str, columns: usize) -> Vec<String> {
	let mut lines: Vec<String> = Vec::new();
	// Centered lines are titles and stay on their own.
	let mut separate = String::new();
	for line in text.lines() {
		let title = line.starts_with("          ");
		if title && !separate.is_empty() && !separate.ends_with("\n\n") {
			separate.push('\n');
		}
		separate.push_str(line);
		separate.push_str(if title { "\n\n" } else { "\n" });
	}
	let paragraphs = separate.trim_end().split("\n\n");
	for paragraph in paragraphs.filter(|p| !p.trim().is_empty()) {
		if !lines.is_empty() {
			lines.push(String::new());
		}
		let mut line = String::new();
		for word in paragraph.split_whitespace() {
			let room = line.chars().count() + 1 + word.chars().count() <= columns;
			if !line.is_empty() && !room {
				lines.push(std::mem::take(&mut line));
			}
			if !line.is_empty() {
				line.push(' ');
			}
			line.push_str(word);
		}
		lines.push(line);
	}
	lines
}

/// Told what happens and how much of it is done, 0 to 1. Returns false to stop.
pub type Report<'a> = &'a mut dyn FnMut(&str, f32) -> bool;

const STATE_FILES: [&str; 4] = ["current", "next", "previous", "bad"];
const OLD_EXES: [(&str, &str); 2] = [
	("memphis.exe", "memphis.exe.tmp"),
	("uninstall.exe", "uninstall.exe.tmp"),
];

/// Files that were just installed. Goes back to how it was before, unless
/// `keep` is called.
#[derive(Debug)]
pub struct Installed {
	root: PathBuf,
	version_dir: PathBuf,
	/// Where the new version is put together.
	new: PathBuf,
	/// The same version, if it was there already.
	old_version_dir: PathBuf,
	/// The folders that had to be made, outermost last.
	made: Vec<PathBuf>,
	state: Vec<(&'static str, Option<Vec<u8>>)>,
	/// The new version is in place.
	switched: bool,
	new_exes: Vec<&'static str>,
	kept: bool,
}

/// Puts memphis into `root`. `stub` is memphis.exe, `uninstall` a copy of
/// setup and `files` belong to the version.
pub fn install_files(
	root: &Path,
	version: Version,
	stub: &[u8],
	uninstall: &[u8],
	files: &[(&str, &[u8])],
	report: Report,
) -> io::Result<Installed> {
	let versions = root.join("versions");
	let version_dir = versions.join(version.to_string());
	let mut installed = Installed {
		root: root.to_path_buf(),
		old_version_dir: versions.join(format!(".tmp-old-{version}")),
		made: missing(&versions),
		state: (STATE_FILES.iter())
			.map(|name| (*name, fs::read(root.join(name)).ok()))
			.collect(),
		version_dir,
		new: versions.join(format!(".tmp-{version}")),
		switched: false,
		new_exes: Vec::new(),
		kept: false,
	};
	let all = (files.len() + 2) as f32;
	let mut done = 0.0;
	let mut say = |text: &str| -> io::Result<()> {
		let go_on = report(text, done / all);
		done += 1.0;
		match go_on {
			true => Ok(()),
			false => Err(io::ErrorKind::Interrupted.into()),
		}
	};

	fs::create_dir_all(&versions)?;
	remove_dir(&installed.new)?;
	remove_dir(&installed.old_version_dir)?;
	fs::create_dir(&installed.new)?;
	for (name, data) in files {
		say(&format!("copy {name}"))?;
		write(&installed.new.join(name), data)?;
	}
	if installed.version_dir.exists() {
		retry_in_use(|| fs::rename(&installed.version_dir, &installed.old_version_dir))?;
	}
	installed.switched = true;
	retry_in_use(|| fs::rename(&installed.new, &installed.version_dir))?;
	for ((name, old), data) in OLD_EXES.into_iter().zip([stub, uninstall]) {
		say(&format!("copy {name}"))?;
		if root.join(name).exists() {
			retry_in_use(|| fs::rename(root.join(name), root.join(old)))?;
		}
		installed.new_exes.push(name);
		write(&root.join(name), data)?;
	}
	// An update that was waiting may be older than this.
	for name in ["next", "bad"] {
		remove_file(&root.join(name))?;
	}
	write(&root.join("current"), version.to_string().as_bytes())?;
	Ok(installed)
}

impl Installed {
	pub fn keep(mut self) {
		self.kept = true;
		let _ = remove_dir(&self.old_version_dir);
		for (_, old) in OLD_EXES {
			let _ = remove_file(&self.root.join(old));
		}
	}
}

impl Drop for Installed {
	fn drop(&mut self) {
		if self.kept {
			return;
		}
		let _ = remove_dir(&self.new);
		for (name, old) in OLD_EXES {
			if self.new_exes.contains(&name) {
				let _ = remove_file(&self.root.join(name));
			}
			let (name, old) = (self.root.join(name), self.root.join(old));
			if old.exists() && !name.exists() {
				let _ = retry_in_use(|| fs::rename(&old, &name));
			}
		}
		if self.switched {
			let _ = remove_dir(&self.version_dir);
			if self.old_version_dir.exists() {
				let _ = retry_in_use(|| fs::rename(&self.old_version_dir, &self.version_dir));
			}
		}
		for (name, data) in &self.state {
			let _ = match data {
				Some(data) => write(&self.root.join(name), data),
				None => remove_file(&self.root.join(name)),
			};
		}
		for folder in &self.made {
			// Only works if it is empty.
			let _ = fs::remove_dir(folder);
		}
	}
}

/// Deletes memphis from `root`, and `root` too if nothing else is in it.
pub fn remove_files(root: &Path, report: Report) -> io::Result<()> {
	let versions = root.join("versions");
	let is_version = |name: &str| name.starts_with(".tmp-") || name.parse::<Version>().is_ok();
	let mut all: Vec<PathBuf> = names(&versions)?
		.iter()
		.filter(|name| is_version(name))
		.map(|name| versions.join(name))
		.collect();
	let own = names(root)?;
	let own = own
		.iter()
		.filter(|name| is_ours(name) && *name != "versions");
	all.extend(own.map(|name| root.join(name)));
	// Needed to try again if something can't be deleted.
	all.sort_by_key(|path| path.ends_with("uninstall.exe"));
	let count = all.len() as f32;
	for (at, path) in all.iter().enumerate() {
		let name = path.file_name().unwrap_or_default().to_string_lossy();
		report(&format!("delete {name}"), at as f32 / count);
		// Never follows links to other places.
		if fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
			remove_dir(path)?;
		} else {
			remove_file(path)?;
		}
	}
	let _ = fs::remove_dir(&versions);
	let _ = fs::remove_dir(root);
	Ok(())
}

/// Empty if there is no such folder.
pub fn names(folder: &Path) -> io::Result<Vec<String>> {
	match fs::read_dir(folder) {
		Ok(entries) => entries
			.map(|e| Ok(e?.file_name().to_string_lossy().into_owned()))
			.collect(),
		Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
		Err(e) => Err(e),
	}
}

/// The folders on the way to `folder` that don't exist, innermost first.
fn missing(folder: &Path) -> Vec<PathBuf> {
	let missing = folder.ancestors().take_while(|f| !f.exists());
	missing.map(Path::to_path_buf).collect()
}

fn write(path: &Path, data: &[u8]) -> io::Result<()> {
	retry_in_use(|| fs::write(path, data))
}

fn remove_file(path: &Path) -> io::Result<()> {
	match retry_in_use(|| fs::remove_file(path)) {
		Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
		_ => Ok(()),
	}
}

fn remove_dir(path: &Path) -> io::Result<()> {
	match retry_in_use(|| fs::remove_dir_all(path)) {
		Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
		_ => Ok(()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::testutil::TempDir;

	const FILES: [(&str, &[u8]); 2] = [("memphis-wm.exe", b"wm"), ("memphis-bar.exe", b"bar")];

	fn put(root: &Path, version: &str, report: Report) -> io::Result<Installed> {
		let version = version.parse().unwrap();
		install_files(root, version, b"stub", b"setup", &FILES, report)
	}

	/// Every file with what is in it.
	fn everything(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
		let mut all = Vec::new();
		for name in names(folder).unwrap() {
			let path = folder.join(name);
			match path.is_dir() {
				true => all.extend(everything(&path)),
				false => all.push((path.clone(), fs::read(&path).unwrap())),
			}
		}
		all.sort();
		all
	}

	#[test]
	fn installs_and_removes_everything() {
		let dir = TempDir::new();
		let root = dir.0.join("some/where/memphis");
		put(&root, "0.5.0", &mut |_, _| true).unwrap().keep();
		assert_eq!(
			fs::read(root.join("versions/0.5.0/memphis-wm.exe")).unwrap(),
			b"wm"
		);
		assert_eq!(fs::read(root.join("current")).unwrap(), b"0.5.0");
		assert_eq!(fs::read(root.join("uninstall.exe")).unwrap(), b"setup");
		assert_eq!(everything(&root).len(), 5);
		remove_files(&root, &mut |_, _| true).unwrap();
		assert!(!root.exists());
	}

	#[test]
	fn stopping_anywhere_leaves_nothing_behind() {
		for stop in 0..4 {
			let dir = TempDir::new();
			let root = dir.0.join("new/memphis");
			let mut calls = 0;
			let result = put(&root, "0.5.0", &mut |_, _| {
				calls += 1;
				calls <= stop
			});
			assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
			assert!(names(&dir.0).unwrap().is_empty(), "stopped at {stop}");
		}
	}

	#[test]
	fn stopping_anywhere_keeps_what_was_there() {
		// Once with another version there, once with the same one.
		for old in ["0.4.0", "0.5.0"] {
			for stop in 0..5 {
				let dir = TempDir::new();
				let root = dir.0.join("memphis");
				put(&root, old, &mut |_, _| true).unwrap().keep();
				let wm = root.join("versions").join(old).join("memphis-wm.exe");
				fs::write(wm, "old").unwrap();
				fs::write(root.join("memphis.exe"), "old stub").unwrap();
				fs::write(root.join("next"), "0.4.1").unwrap();
				let before = everything(&root);
				let mut calls = 0;
				let result = put(&root, "0.5.0", &mut |_, _| {
					calls += 1;
					calls <= stop
				});
				// With enough calls it worked, and a later step failed.
				drop(result);
				assert_eq!(everything(&root), before, "{old} stopped at {stop}");
			}
		}
	}

	#[test]
	fn installs_over_an_older_version() {
		let dir = TempDir::new();
		put(&dir.0, "0.4.0", &mut |_, _| true).unwrap().keep();
		fs::write(dir.0.join("next"), "0.4.1").unwrap();
		put(&dir.0, "0.5.0", &mut |_, _| true).unwrap().keep();
		assert_eq!(fs::read(dir.0.join("current")).unwrap(), b"0.5.0");
		assert!(!dir.0.join("next").exists());
		assert!(names(&dir.0).unwrap().iter().all(|n| !n.ends_with(".tmp")));
		assert!(dir.0.join("versions/0.4.0").exists());
	}

	#[test]
	fn leaves_files_of_others_alone() {
		let dir = TempDir::new();
		put(&dir.0, "0.5.0", &mut |_, _| true).unwrap().keep();
		fs::write(dir.0.join("diary.txt"), "mine").unwrap();
		fs::create_dir(dir.0.join("versions/photos")).unwrap();
		fs::write(dir.0.join("versions/photos/cat.png"), "cat").unwrap();
		remove_files(&dir.0, &mut |_, _| true).unwrap();
		let left: Vec<_> = everything(&dir.0).into_iter().map(|(p, _)| p).collect();
		assert_eq!(
			left,
			[
				dir.0.join("diary.txt"),
				dir.0.join("versions/photos/cat.png")
			]
		);
	}

	#[test]
	fn only_deletes_what_is_ours() {
		for ours in [
			"memphis.exe",
			"Versions",
			"current",
			"next.tmp",
			"update.log",
		] {
			assert!(is_ours(ours), "{ours}");
		}
		for other in [
			"save.dat",
			"memphis.exe.bak",
			"versions.zip",
			".tmp",
			"",
			"my.new",
		] {
			assert!(!is_ours(other), "{other}");
		}
	}

	#[test]
	fn knows_what_is_in_a_folder() {
		assert_eq!(inside([]), Inside::Nothing);
		assert_eq!(inside(["versions", "Memphis.exe"]), Inside::Memphis);
		assert_eq!(inside(["current", "stub", "update.log"]), Inside::Memphis);
		assert_eq!(inside(["steam.exe"]), Inside::SomethingElse);
		assert_eq!(inside(["current", "steam.exe"]), Inside::SomethingElse);
	}

	#[test]
	fn refuses_bad_folders() {
		let fine = |f| folder_problem(f, Inside::Nothing).is_none();
		assert!(fine(r"C:\Users\chloë\AppData\Local\memphis"));
		assert!(fine(r"D:\my games\memphis"));
		for bad in [
			"",
			"C:",
			r"C:\",
			"memphis",
			r"\\server\share\memphis",
			r"%LOCALAPPDATA%\memphis",
			r"C:\a,b",
			"C:\\a\"b",
			r"C:\a\..\Windows",
			"C:/memphis",
		] {
			assert!(!fine(bad), "{bad}");
		}
		assert!(folder_problem(r"C:\Windows", Inside::SomethingElse).is_some());
		assert!(folder_problem(r"C:\memphis", Inside::Memphis).is_none());
	}

	#[test]
	fn restore_point_first_and_shell_last() {
		let all = Options {
			as_shell: true,
			..Options::default()
		};
		let steps = all.steps();
		assert_eq!(steps[0], (Step::RestorePoint, true));
		assert_eq!(steps[5], (Step::Shell, true));
		assert!(steps.contains(&(Step::SignIn, false)));
		let beside = Options::default().steps();
		assert!(beside.contains(&(Step::SignIn, true)));
		assert!(beside.contains(&(Step::Shell, false)));
	}

	#[test]
	fn never_claims_a_restore_point_that_is_not_there() {
		for problem in [NoPoint::TurnedOff, NoPoint::Refused, NoPoint::Failed] {
			let code = Some(problem.exit_code());
			assert_eq!(NoPoint::from_exit_code(code), Err(problem));
		}
		assert_eq!(NoPoint::from_exit_code(Some(0)), Ok(()));
		assert_eq!(NoPoint::from_exit_code(None), Err(NoPoint::Failed));
		assert_eq!(NoPoint::from_exit_code(Some(1)), Err(NoPoint::Failed));
	}

	const PAGES: [Page; 13] = [
		Page::Welcome,
		Page::License,
		Page::Options,
		Page::StillOpen,
		Page::NoPoint(NoPoint::TurnedOff),
		Page::NoPoint(NoPoint::Refused),
		Page::NoPoint(NoPoint::Failed),
		Page::Working,
		Page::Failed,
		Page::Done,
		Page::Confirm,
		Page::Removing,
		Page::Gone,
	];

	#[test]
	fn nothing_overlaps() {
		for page in PAGES {
			for as_shell in [false, true] {
				let options = Options {
					as_shell,
					..Options::default()
				};
				let places = places(page, &options, |text| text.len() as f32 * 8.0);
				for (i, (_, a)) in places.iter().enumerate() {
					assert!(a.x + a.w <= SIZE.0 && a.y + a.h <= SIZE.1, "{page:?}");
					for (_, b) in &places[i + 1..] {
						let apart = a.x + a.w <= b.x
							|| b.x + b.w <= a.x
							|| a.y + a.h <= b.y
							|| b.y + b.h <= a.y;
						assert!(apart, "{page:?} {a:?} {b:?}");
					}
				}
			}
		}
	}

	#[test]
	fn the_city_matches_the_mockups() {
		let near = |a: f32, b: f32| (a - b).abs() < 1.0;
		assert!(near(Page::Working.city(0.62).tower, 122.0));
		let removing = Page::Removing.city(0.62);
		assert!(near(removing.arch, 205.0) && near(removing.block, 77.0));
		assert_eq!(removing.tower, GONE);
		assert_eq!(Page::Working.city(1.0), City::WHOLE);
	}

	#[test]
	fn wraps_between_words() {
		let text = "one two\nthree\n\nfour averyverylongword";
		let lines = ["one two", "three", "", "four", "averyverylongword"];
		assert_eq!(wrap(text, 9), lines);
		let license = wrap(include_str!("../../../LICENSE"), 50);
		assert!(license.iter().all(|l| l.chars().count() <= 60));
	}
}
