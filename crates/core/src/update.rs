use std::{
	fmt,
	fs::{self, File},
	io::{self, Write},
	path::Path,
};

use crate::{
	Version,
	manifest::{FileEntry, ManifestError, open_manifest},
	retry::retry_in_use,
	state::State,
};

const MAX_MANIFEST_SIZE: u64 = 64 * 1024;
const TEMP_PREFIX: &str = ".tmp-";

#[derive(Debug)]
pub enum FetchError {
	Offline,
	Status(u16),
	TooLarge,
	Other(String),
}

pub trait Fetch {
	/// Downloads `url`, failing if the body is longer than `max` bytes.
	fn get(&self, url: &str, max: u64) -> Result<Vec<u8>, FetchError>;
}

/// Where releases come from and who has to have signed them.
pub struct Channel<'a> {
	pub base_url: &'a str,
	pub public_key: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
	UpToDate,
	Staged(Version),
	StubTooOld { needed: u32 },
}

#[derive(Debug)]
pub enum UpdateError {
	Fetch(FetchError),
	Manifest(ManifestError),
	BadFile(String),
	NotInstalled,
	Io(io::Error),
}

impl From<FetchError> for UpdateError {
	fn from(e: FetchError) -> Self {
		Self::Fetch(e)
	}
}

impl From<ManifestError> for UpdateError {
	fn from(e: ManifestError) -> Self {
		Self::Manifest(e)
	}
}

impl From<io::Error> for UpdateError {
	fn from(e: io::Error) -> Self {
		Self::Io(e)
	}
}

impl fmt::Display for FetchError {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Offline => write!(f, "offline"),
			Self::Status(code) => write!(f, "server answered {code}"),
			Self::TooLarge => write!(f, "download is larger than expected"),
			Self::Other(why) => write!(f, "download failed: {why}"),
		}
	}
}

impl fmt::Display for UpdateError {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Fetch(e) => write!(f, "{e}"),
			Self::Manifest(e) => write!(f, "{e}"),
			Self::BadFile(name) => write!(f, "{name} doesn't match the manifest"),
			Self::NotInstalled => write!(f, "no installed version found"),
			Self::Io(e) => write!(f, "{e}"),
		}
	}
}

impl fmt::Display for Outcome {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::UpToDate => write!(f, "up to date"),
			Self::Staged(v) => write!(f, "{v} is ready for the next start"),
			Self::StubTooOld { needed } => {
				write!(f, "update needs a newer memphis.exe (stub {needed})")
			}
		}
	}
}

/// Stages the latest release if it is newer than anything seen so far.
/// The running version is never touched.
pub fn run_update(
	state: &State,
	fetch: &dyn Fetch,
	channel: &Channel,
) -> Result<Outcome, UpdateError> {
	remove_temp_folders(&state.versions_dir())?;
	let current = state.current().ok_or(UpdateError::NotInstalled)?;

	let url = format!("{}/latest/download/manifest", channel.base_url);
	let bytes = fetch.get(&url, MAX_MANIFEST_SIZE)?;
	let sig = fetch.get(&format!("{url}.minisig"), MAX_MANIFEST_SIZE)?;
	let sig = String::from_utf8_lossy(&sig);
	let manifest = open_manifest(&bytes, &sig, channel.public_key)?;

	let offered = manifest.version;
	let seen = state.bad().into_iter().chain(state.next());
	if seen.fold(current, Version::max) >= offered {
		return Ok(Outcome::UpToDate);
	}
	if state.stub_version().unwrap_or(0) < manifest.min_stub {
		return Ok(Outcome::StubTooOld {
			needed: manifest.min_stub,
		});
	}

	let target = state.version_dir(offered);
	if !is_intact(&target, &manifest.files) {
		let temp = state.versions_dir().join(format!("{TEMP_PREFIX}{offered}"));
		let base = format!("{}/download/v{offered}", channel.base_url);
		let result = download(fetch, &base, &manifest.files, &temp).and_then(|()| {
			remove_folder(&target)?;
			Ok(retry_in_use(|| fs::rename(&temp, &target))?)
		});
		if result.is_err() {
			let _ = remove_folder(&temp);
		}
		result?;
	}
	state.set_next(offered)?;
	Ok(Outcome::Staged(offered))
}

fn download(
	fetch: &dyn Fetch,
	base: &str,
	files: &[FileEntry],
	dir: &Path,
) -> Result<(), UpdateError> {
	fs::create_dir(dir)?;
	for entry in files {
		let data = fetch.get(&format!("{base}/{}", entry.name), entry.size)?;
		if !entry.matches(&data) {
			return Err(UpdateError::BadFile(entry.name.clone()));
		}
		let mut file = File::create_new(dir.join(&entry.name))?;
		file.write_all(&data)?;
		file.sync_all()?;
	}
	Ok(())
}

fn is_intact(dir: &Path, files: &[FileEntry]) -> bool {
	files
		.iter()
		.all(|f| fs::read(dir.join(&f.name)).is_ok_and(|data| f.matches(&data)))
}

fn remove_temp_folders(versions: &Path) -> io::Result<()> {
	for entry in fs::read_dir(versions)? {
		let entry = entry?;
		if entry.file_name().to_string_lossy().starts_with(TEMP_PREFIX) {
			remove_folder(&entry.path())?;
		}
	}
	Ok(())
}

fn remove_folder(dir: &Path) -> io::Result<()> {
	match retry_in_use(|| fs::remove_dir_all(dir)) {
		Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
		_ => Ok(()),
	}
}

#[cfg(test)]
mod tests {
	use std::{cell::RefCell, collections::HashMap};

	use sha2::{Digest, Sha256};

	use super::*;
	use crate::testutil::{Signer, TempDir};

	const BASE: &str = "https://example.test/releases";
	const WM: &str = "memphis-wm.exe";
	const UPDATE: &str = "memphis-update.exe";

	#[derive(Default)]
	struct FakeWeb {
		pages: HashMap<String, Vec<u8>>,
		everything: Option<Vec<u8>>,
		requested: RefCell<Vec<String>>,
	}

	impl Fetch for FakeWeb {
		fn get(&self, url: &str, max: u64) -> Result<Vec<u8>, FetchError> {
			self.requested.borrow_mut().push(url.into());
			let body = self.everything.as_ref().or(self.pages.get(url));
			let body = body.ok_or(FetchError::Status(404))?;
			if body.len() as u64 > max {
				return Err(FetchError::TooLarge);
			}
			Ok(body.clone())
		}
	}

	struct Setup {
		_dir: TempDir,
		state: State,
		web: FakeWeb,
		signer: Signer,
	}

	impl Setup {
		/// 0.1.0 is installed, `offered` is the latest release.
		fn new(offered: &str) -> Self {
			Self::with_stub(offered, 1)
		}

		fn with_stub(offered: &str, min_stub: u32) -> Self {
			let dir = TempDir::new();
			fs::create_dir_all(dir.0.join("versions/0.1.0")).unwrap();
			fs::write(dir.0.join("current"), "0.1.0").unwrap();
			fs::write(dir.0.join("stub"), "1").unwrap();

			let signer = Signer::new();
			let mut web = FakeWeb::default();
			let mut manifest =
				format!("memphis-manifest 1\nversion {offered}\nmin-stub {min_stub}\n");
			for name in [WM, UPDATE] {
				let body = format!("{name} {offered}").into_bytes();
				let hash: String = Sha256::digest(&body)
					.iter()
					.map(|b| format!("{b:02x}"))
					.collect();
				manifest += &format!("file {hash} {} {name}\n", body.len());
				web.pages
					.insert(format!("{BASE}/download/v{offered}/{name}"), body);
			}
			let latest = format!("{BASE}/latest/download/manifest");
			let sig = signer.sign(manifest.as_bytes()).into_bytes();
			web.pages.insert(format!("{latest}.minisig"), sig);
			web.pages.insert(latest, manifest.into_bytes());
			Self {
				state: State::new(&dir.0),
				_dir: dir,
				web,
				signer,
			}
		}

		fn write(&self, name: &str, text: &str) {
			fs::write(self.state.root().join(name), text).unwrap();
		}

		fn run(&self) -> Result<Outcome, UpdateError> {
			let channel = Channel {
				base_url: BASE,
				public_key: &self.signer.public_key(),
			};
			run_update(&self.state, &self.web, &channel)
		}

		fn file_requests(&self) -> usize {
			let requested = self.web.requested.borrow();
			requested.iter().filter(|u| u.ends_with(".exe")).count()
		}

		fn assert_untouched(&self) {
			assert_eq!(self.state.current(), Some(v("0.1.0")));
			assert_eq!(self.state.next(), None);
			let left: Vec<_> = fs::read_dir(self.state.versions_dir())
				.unwrap()
				.map(|e| e.unwrap().file_name())
				.collect();
			assert_eq!(left, ["0.1.0"]);
		}
	}

	fn v(s: &str) -> Version {
		s.parse().unwrap()
	}

	#[test]
	fn stages_newer_version() {
		let s = Setup::new("0.2.0");
		assert_eq!(s.run().unwrap(), Outcome::Staged(v("0.2.0")));
		assert_eq!(s.state.next(), Some(v("0.2.0")));
		assert_eq!(s.state.current(), Some(v("0.1.0")));
		let dir = s.state.version_dir(v("0.2.0"));
		assert_eq!(fs::read(dir.join(WM)).unwrap(), b"memphis-wm.exe 0.2.0");
		assert!(dir.join(UPDATE).exists());
	}

	#[test]
	fn same_older_staged_and_bad_versions_are_skipped() {
		for (offered, file, text) in [
			("0.1.0", "ignored", ""),
			("0.0.9", "ignored", ""),
			("0.2.0", "next", "0.2.0"),
			("0.2.0", "next", "0.3.0"),
			("0.2.0", "bad", "0.2.0"),
			("0.2.0", "bad", "0.3.0"),
		] {
			let s = Setup::new(offered);
			s.write(file, text);
			assert_eq!(s.run().unwrap(), Outcome::UpToDate, "{offered} {file}");
			assert_eq!(s.file_requests(), 0, "{offered} {file}");
		}
	}

	#[test]
	fn newer_than_bad_is_staged() {
		let s = Setup::new("0.2.1");
		s.write("bad", "0.2.0");
		assert_eq!(s.run().unwrap(), Outcome::Staged(v("0.2.1")));
	}

	#[test]
	fn stub_too_old_downloads_nothing() {
		let s = Setup::with_stub("0.2.0", 2);
		assert_eq!(s.run().unwrap(), Outcome::StubTooOld { needed: 2 });
		assert_eq!(s.file_requests(), 0);
		s.assert_untouched();
	}

	#[test]
	fn missing_install_is_an_error() {
		let s = Setup::new("0.2.0");
		fs::remove_file(s.state.root().join("current")).unwrap();
		assert!(matches!(s.run(), Err(UpdateError::NotInstalled)));
	}

	#[test]
	fn wrong_hash_leaves_nothing_behind() {
		let mut s = Setup::new("0.2.0");
		let url = format!("{BASE}/download/v0.2.0/{UPDATE}");
		s.web.pages.get_mut(&url).unwrap()[0] ^= 1;
		assert!(matches!(s.run(), Err(UpdateError::BadFile(n)) if n == UPDATE));
		s.assert_untouched();
	}

	#[test]
	fn wrong_size_leaves_nothing_behind() {
		for change in [|b: &mut Vec<u8>| b.push(0), |b: &mut Vec<u8>| b.truncate(3)] {
			let mut s = Setup::new("0.2.0");
			let url = format!("{BASE}/download/v0.2.0/{UPDATE}");
			change(s.web.pages.get_mut(&url).unwrap());
			assert!(s.run().is_err());
			s.assert_untouched();
		}
	}

	#[test]
	fn failed_second_download_leaves_nothing_behind() {
		let mut s = Setup::new("0.2.0");
		s.web
			.pages
			.remove(&format!("{BASE}/download/v0.2.0/{UPDATE}"));
		assert!(matches!(
			s.run(),
			Err(UpdateError::Fetch(FetchError::Status(404)))
		));
		s.assert_untouched();
	}

	#[test]
	fn captive_portal_changes_nothing() {
		let mut s = Setup::new("0.2.0");
		s.web.everything = Some(b"<html>please log in</html>".to_vec());
		assert!(matches!(
			s.run(),
			Err(UpdateError::Manifest(ManifestError::BadSignature))
		));
		s.assert_untouched();
	}

	#[test]
	fn leftover_temp_folder_is_cleaned() {
		let s = Setup::new("0.1.0");
		fs::create_dir_all(s.state.versions_dir().join(".tmp-0.0.5/x")).unwrap();
		s.run().unwrap();
		s.assert_untouched();
	}

	#[test]
	fn intact_existing_folder_is_staged_without_downloading() {
		let s = Setup::new("0.2.0");
		s.run().unwrap();
		fs::remove_file(s.state.root().join("next")).unwrap();
		let before = s.file_requests();
		assert_eq!(s.run().unwrap(), Outcome::Staged(v("0.2.0")));
		assert_eq!(s.file_requests(), before);
		assert_eq!(s.state.next(), Some(v("0.2.0")));
	}

	#[test]
	fn damaged_existing_folder_is_replaced() {
		let s = Setup::new("0.2.0");
		let wm = s.state.version_dir(v("0.2.0")).join(WM);
		s.run().unwrap();
		fs::remove_file(s.state.root().join("next")).unwrap();
		fs::write(&wm, "broken").unwrap();
		assert_eq!(s.run().unwrap(), Outcome::Staged(v("0.2.0")));
		assert_eq!(fs::read(&wm).unwrap(), b"memphis-wm.exe 0.2.0");
	}
}
