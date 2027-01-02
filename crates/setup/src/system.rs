//! What setup asks Windows, and the places outside of the memphis folder.

use std::{
	env, fs, io,
	path::{Path, PathBuf},
	process, thread,
	time::{Duration, Instant},
};

use memphis_core::shell::memphis_in;
use memphis_win::{
	registry::{self, Root},
	shell,
};
use windows::{
	Win32::{
		Foundation::*,
		System::{Com::*, Diagnostics::ToolHelp::*, Threading::*},
		UI::{Shell::*, WindowsAndMessaging::*},
	},
	core::{HSTRING, Interface, PWSTR, Result, w},
};

pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\memphis";
pub const LOCATION: &str = "InstallLocation";
pub const NAME: &str = "memphis";

/// Memphis puts all windows back first, and as the shell it opens explorer.
const CLOSE_TIME: Duration = Duration::from_secs(40);

pub fn default_folder() -> PathBuf {
	PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join(NAME)
}

pub fn settings_folder() -> PathBuf {
	PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(NAME)
}

/// Where setup put memphis before.
pub fn installed_in() -> Option<PathBuf> {
	let folder = registry::read_text(Root::User, APPS, LOCATION)?;
	Some(PathBuf::from(folder))
}

pub fn same(a: &Path, b: &Path) -> bool {
	let lower = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
	lower(a) == lower(b)
}

/// Whether the memphis in `folder` is the shell of this account.
pub fn is_shell(folder: &Path) -> bool {
	let exe = shell::read().and_then(|value| memphis_in(&value));
	exe.is_some_and(|exe| same(Path::new(&exe), &folder.join("memphis.exe")))
}

/// Memphis is running, or something in its folder is.
pub fn in_use(folder: &Path) -> bool {
	// SAFETY: plain Win32 calls. The handle is closed only here.
	unsafe {
		if let Ok(claimed) = OpenMutexW(
			SYNCHRONIZATION_SYNCHRONIZE,
			false,
			w!("Local\\memphis-stub"),
		) {
			let _ = CloseHandle(claimed);
			return true;
		}
		window().is_some() || runs_from(folder).unwrap_or(false)
	}
}

fn window() -> Option<HWND> {
	// SAFETY: a plain Win32 call.
	unsafe { FindWindowW(w!("memphis"), w!("memphis")) }.ok()
}

fn runs_from(folder: &Path) -> Result<bool> {
	let folder = format!("{}\\", folder.to_string_lossy()).to_lowercase();
	// SAFETY: plain Win32 calls with pointers to locals.
	unsafe {
		let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
		let mut entry = PROCESSENTRY32W {
			dwSize: size_of::<PROCESSENTRY32W>() as u32,
			..Default::default()
		};
		let mut found = false;
		let mut next = Process32FirstW(all, &mut entry);
		while next.is_ok() && !found {
			let id = entry.th32ProcessID;
			found = id != process::id()
				&& image(id).is_some_and(|path| path.to_lowercase().starts_with(&folder));
			next = Process32NextW(all, &mut entry);
		}
		let _ = CloseHandle(all);
		Ok(found)
	}
}

/// The program a process runs. None if we may not know.
fn image(process: u32) -> Option<String> {
	// SAFETY: `length` is that of `path`, and the handle is closed only here.
	unsafe {
		let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
		let mut path = [0u16; 1024];
		let mut length = path.len() as u32;
		let name = PWSTR(path.as_mut_ptr());
		let result = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, name, &mut length);
		let _ = CloseHandle(handle);
		result.ok()?;
		Some(String::from_utf16_lossy(&path[..length as usize]))
	}
}

/// Asks memphis to close and waits. Never ends it by force, since other
/// windows could stay hidden then.
pub fn close(folder: &Path) -> bool {
	let started = Instant::now();
	while in_use(folder) {
		if started.elapsed() > CLOSE_TIME {
			return false;
		}
		if let Some(window) = window() {
			// SAFETY: fine with windows that are gone.
			let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
		}
		thread::sleep(Duration::from_millis(500));
	}
	true
}

pub fn shortcut() -> Option<PathBuf> {
	// SAFETY: the text is freed only here.
	unsafe {
		let path = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None).ok()?;
		let folder = path.to_string().ok();
		CoTaskMemFree(Some(path.0.cast()));
		Some(PathBuf::from(folder?).join("memphis.lnk"))
	}
}

/// COM has to be ready on this thread.
pub fn make_shortcut(at: &Path, folder: &Path) -> Result<()> {
	let exe = HSTRING::from(folder.join("memphis.exe").as_os_str());
	// SAFETY: plain COM calls, every string outlives its call.
	unsafe {
		let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
		link.SetPath(&exe)?;
		link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
		link.SetIconLocation(&exe, 0)?;
		let file: IPersistFile = link.cast()?;
		file.Save(&HSTRING::from(at.as_os_str()), true)
	}
}

/// Shows a window to choose a folder. None if it was closed.
pub fn choose_folder(owner: HWND) -> Option<PathBuf> {
	// SAFETY: plain COM calls. The text is freed only here.
	unsafe {
		let dialog: IFileOpenDialog =
			CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
		let options = dialog.GetOptions().ok()?;
		let _ = dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
		dialog.Show(Some(owner)).ok()?;
		let path = dialog
			.GetResult()
			.ok()?
			.GetDisplayName(SIGDN_FILESYSPATH)
			.ok()?;
		let folder = path.to_string().ok();
		CoTaskMemFree(Some(path.0.cast()));
		folder.map(PathBuf::from)
	}
}

/// Deletes what memphis itself saves there.
pub fn remove_settings() -> io::Result<()> {
	let folder = settings_folder();
	for name in ["config.kdl", "history", "history.new", "tray", "tray.new"] {
		match fs::remove_file(folder.join(name)) {
			Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
			_ => (),
		}
	}
	// Only works if it is empty.
	let _ = fs::remove_dir(folder);
	Ok(())
}

/// Whether people want things to move.
pub fn animations() -> bool {
	let mut on = windows::core::BOOL(1);
	// SAFETY: writes to a local.
	let _ = unsafe {
		SystemParametersInfoW(
			SPI_GETCLIENTAREAANIMATION,
			0,
			Some((&raw mut on).cast()),
			SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
		)
	};
	on.as_bool()
}
