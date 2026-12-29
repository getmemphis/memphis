use std::{
	fmt,
	fs::{self, File},
	io::{self, Write},
	path::{Path, PathBuf},
	str::FromStr,
};

use crate::{Version, retry::retry_in_use};

/// The small files in the install folder that say which version runs.
///
/// Every write is atomic, and `prepare_start` finishes whatever a crash or
/// power loss interrupted.
pub struct State {
	root: PathBuf,
}

#[derive(Debug)]
pub enum StateError {
	NothingInstalled,
	Io(io::Error),
}

impl From<io::Error> for StateError {
	fn from(e: io::Error) -> Self {
		Self::Io(e)
	}
}

impl fmt::Display for StateError {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::NothingInstalled => write!(f, "no installed version found"),
			Self::Io(e) => write!(f, "{e}"),
		}
	}
}

impl State {
	pub fn new(root: impl Into<PathBuf>) -> Self {
		Self { root: root.into() }
	}

	pub fn root(&self) -> &Path {
		&self.root
	}

	pub fn versions_dir(&self) -> PathBuf {
		self.root.join("versions")
	}

	pub fn version_dir(&self, v: Version) -> PathBuf {
		self.versions_dir().join(v.to_string())
	}

	pub fn current(&self) -> Option<Version> {
		self.read("current")
	}

	pub fn next(&self) -> Option<Version> {
		self.read("next")
	}

	pub fn previous(&self) -> Option<Version> {
		self.read("previous")
	}

	pub fn bad(&self) -> Vec<Version> {
		let text = fs::read_to_string(self.root.join("bad")).unwrap_or_default();
		text.lines().filter_map(|l| l.trim().parse().ok()).collect()
	}

	pub fn stub_version(&self) -> Option<u32> {
		self.read("stub")
	}

	pub fn set_stub_version(&self, v: u32) -> io::Result<()> {
		if self.stub_version() == Some(v) {
			return Ok(());
		}
		self.write("stub", &v.to_string())
	}

	pub fn set_next(&self, v: Version) -> io::Result<()> {
		self.write("next", &v.to_string())
	}

	/// Switches to a staged version if there is one and returns what to run.
	/// If that can't be saved, whatever is installed still runs.
	pub fn prepare_start(&self) -> Result<Version, StateError> {
		self.advance().or_else(|e| {
			self.current()
				.filter(|v| self.is_installed(*v))
				.or_else(|| self.rollback_target())
				.ok_or(e)
		})
	}

	fn advance(&self) -> Result<Version, StateError> {
		let mut current = self.current().filter(|v| self.is_installed(*v));

		let working = current.filter(|v| self.is_usable(*v));
		if let Some(next) = self.next()
			&& working.is_none_or(|v| next > v)
			&& self.is_usable(next)
		{
			if let Some(old) = working {
				self.write("previous", &old.to_string())?;
			}
			self.write("current", &next.to_string())?;
			current = Some(next);
		}
		self.remove("next")?;

		// Broken `current`, or a rollback that didn't finish.
		if current.is_none_or(|v| !self.is_usable(v))
			&& let Some(previous) = self.rollback_target()
		{
			self.write("current", &previous.to_string())?;
			self.remove("previous")?;
			current = Some(previous);
		}
		current.ok_or(StateError::NothingInstalled)
	}

	/// Marks the current version bad and returns the one to use instead.
	/// With nothing to go back to it changes nothing, so a later start can
	/// try again and still fetch a fix.
	pub fn roll_back(&self) -> io::Result<Option<Version>> {
		let Some(previous) = self.rollback_target() else {
			return Ok(None);
		};
		if let Some(current) = self.current() {
			let mut bad = self.bad();
			bad.push(current);
			let lines: Vec<_> = bad.iter().map(Version::to_string).collect();
			self.write("bad", &lines.join("\n"))?;
		}
		self.write("current", &previous.to_string())?;
		self.remove("previous")?;
		Ok(Some(previous))
	}

	fn rollback_target(&self) -> Option<Version> {
		self.previous()
			.filter(|v| self.is_usable(*v) && Some(*v) != self.current())
	}

	fn is_installed(&self, v: Version) -> bool {
		self.version_dir(v).is_dir()
	}

	fn is_usable(&self, v: Version) -> bool {
		self.is_installed(v) && !self.bad().contains(&v)
	}

	fn read<T: FromStr>(&self, name: &str) -> Option<T> {
		let text = fs::read_to_string(self.root.join(name)).ok()?;
		text.trim().parse().ok()
	}

	fn write(&self, name: &str, text: &str) -> io::Result<()> {
		let temp = self.root.join(format!("{name}.tmp"));
		let mut file = File::create(&temp)?;
		file.write_all(text.as_bytes())?;
		file.sync_all()?;
		drop(file);
		retry_in_use(|| fs::rename(&temp, self.root.join(name)))
	}

	fn remove(&self, name: &str) -> io::Result<()> {
		match retry_in_use(|| fs::remove_file(self.root.join(name))) {
			Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
			_ => Ok(()),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::testutil::TempDir;

	const OLD: &str = "0.1.0";
	const NEW: &str = "0.2.0";

	fn v(s: &str) -> Version {
		s.parse().unwrap()
	}

	/// An install with the given state files and both versions on disk.
	fn install(files: &[(&str, &str)]) -> (TempDir, State) {
		let dir = TempDir::new();
		for version in [OLD, NEW] {
			fs::create_dir_all(dir.0.join("versions").join(version)).unwrap();
		}
		for (name, content) in files {
			fs::write(dir.0.join(name), content).unwrap();
		}
		let state = State::new(&dir.0);
		(dir, state)
	}

	#[test]
	fn promotes_next() {
		let (_dir, s) = install(&[("current", OLD), ("next", NEW)]);
		assert_eq!(s.prepare_start().unwrap(), v(NEW));
		assert_eq!(s.current(), Some(v(NEW)));
		assert_eq!(s.previous(), Some(v(OLD)));
		assert_eq!(s.next(), None);
	}

	#[test]
	fn promotion_survives_interruption() {
		for files in [
			&[("current", OLD), ("next", NEW), ("previous", OLD)][..],
			&[("current", NEW), ("next", NEW), ("previous", OLD)],
			&[("current", NEW), ("previous", OLD)],
		] {
			let (_dir, s) = install(files);
			assert_eq!(s.prepare_start().unwrap(), v(NEW), "{files:?}");
			assert_eq!(s.previous(), Some(v(OLD)), "{files:?}");
			assert_eq!(s.next(), None, "{files:?}");
		}
	}

	#[test]
	fn rollback_survives_interruption() {
		for files in [
			&[("current", NEW), ("previous", OLD), ("bad", NEW)][..],
			&[("current", OLD), ("previous", OLD), ("bad", NEW)],
			&[("current", OLD), ("bad", NEW)],
		] {
			let (_dir, s) = install(files);
			assert_eq!(s.prepare_start().unwrap(), v(OLD), "{files:?}");
			assert_eq!(s.current(), Some(v(OLD)), "{files:?}");
			assert_eq!(s.roll_back().unwrap(), None, "{files:?}");
		}
	}

	#[test]
	fn older_next_is_ignored() {
		let (_dir, s) = install(&[("current", NEW), ("next", OLD)]);
		assert_eq!(s.prepare_start().unwrap(), v(NEW));
		assert_eq!(s.next(), None);
	}

	#[cfg(unix)]
	#[test]
	fn read_only_folder_still_starts() {
		use std::os::unix::fs::PermissionsExt;
		let (dir, s) = install(&[("current", OLD), ("next", NEW)]);
		let set = |mode| fs::set_permissions(&dir.0, fs::Permissions::from_mode(mode)).unwrap();
		set(0o555);
		let started = s.prepare_start();
		set(0o755);
		assert_eq!(started.unwrap(), v(OLD));
	}

	#[test]
	fn missing_next_folder_is_ignored() {
		let (_dir, s) = install(&[("current", OLD), ("next", "0.3.0")]);
		assert_eq!(s.prepare_start().unwrap(), v(OLD));
		assert_eq!(s.next(), None);
	}

	#[test]
	fn bad_next_is_ignored() {
		let (_dir, s) = install(&[("current", OLD), ("next", NEW), ("bad", NEW)]);
		assert_eq!(s.prepare_start().unwrap(), v(OLD));
		assert_eq!(s.next(), None);
	}

	#[test]
	fn broken_current_uses_previous() {
		for files in [
			&[("previous", OLD)][..],
			&[("previous", OLD), ("current", "")],
			&[("previous", OLD), ("current", "\0\0\0")],
			&[("previous", OLD), ("current", "0.9.0")],
		] {
			let (_dir, s) = install(files);
			assert_eq!(s.prepare_start().unwrap(), v(OLD), "{files:?}");
			assert_eq!(s.current(), Some(v(OLD)), "{files:?}");
		}
	}

	#[test]
	fn broken_current_still_takes_next() {
		let (_dir, s) = install(&[("current", ""), ("next", NEW)]);
		assert_eq!(s.prepare_start().unwrap(), v(NEW));
	}

	#[test]
	fn nothing_installed_is_an_error() {
		let (_dir, s) = install(&[]);
		assert!(matches!(
			s.prepare_start(),
			Err(StateError::NothingInstalled)
		));
	}

	#[test]
	fn rollback_marks_bad() {
		let (_dir, s) = install(&[("current", NEW), ("previous", OLD), ("bad", "0.0.9\n")]);
		assert_eq!(s.roll_back().unwrap(), Some(v(OLD)));
		assert_eq!(s.current(), Some(v(OLD)));
		assert_eq!(s.previous(), None);
		assert_eq!(s.bad(), [v("0.0.9"), v(NEW)]);
	}

	#[test]
	fn rollback_without_previous_changes_nothing() {
		let (_dir, s) = install(&[("current", OLD)]);
		assert_eq!(s.roll_back().unwrap(), None);
		assert_eq!(s.current(), Some(v(OLD)));
		assert!(s.bad().is_empty());
	}

	#[test]
	fn whitespace_and_crlf_are_tolerated() {
		let (_dir, s) = install(&[("current", " 0.1.0\r\n"), ("bad", "0.2.0\r\n\r\n")]);
		assert_eq!(s.current(), Some(v(OLD)));
		assert_eq!(s.bad(), [v(NEW)]);
	}

	#[test]
	fn stub_version_round_trips() {
		let (_dir, s) = install(&[]);
		assert_eq!(s.stub_version(), None);
		s.set_stub_version(3).unwrap();
		assert_eq!(s.stub_version(), Some(3));
	}
}
