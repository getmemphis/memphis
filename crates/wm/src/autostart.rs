//! Starts the apps that explorer starts when someone signs in.

use std::{
	fs, io,
	path::{Path, PathBuf},
	ptr, thread,
};

use memphis_core::autostart::{is_on, split};
use memphis_win::{shell::memphis_exe, wide};
use windows_sys::{
	Win32::{
		Foundation::ERROR_SUCCESS,
		System::{Com::CoTaskMemFree, Environment::ExpandEnvironmentStringsW, Registry::*},
		UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup, SHGetKnownFolderPath},
	},
	core::GUID,
};

use crate::shell;

const WINDOWS: &str = r"Software\Microsoft\Windows\CurrentVersion";
const WINDOWS_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion";

struct App {
	name: String,
	program: String,
	args: String,
}

/// Returns at once. What fails ends up in autostart.log.
pub fn start_all() {
	thread::spawn(|| {
		let log = memphis_exe().map(|exe| exe.with_file_name("autostart.log"));
		if let Some(log) = &log {
			let _ = fs::remove_file(log);
		}
		for app in all() {
			let log = log.clone();
			// Some take long, the others don't have to wait for that.
			thread::spawn(move || {
				if let (Err(e), Some(log)) = (shell::start(&app.program, &app.args), log) {
					let _ = note(&log, &format!("{}: {e}\n", app.name));
				}
			});
		}
	});
}

fn note(log: &Path, line: &str) -> io::Result<()> {
	use io::Write;
	let mut file = fs::OpenOptions::new().create(true).append(true).open(log)?;
	file.write_all(line.as_bytes())
}

fn all() -> Vec<App> {
	let (pc, account) = (HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER);
	let mut apps = from_registry(pc, WINDOWS, "Run");
	apps.extend(from_registry(pc, WINDOWS_32, "Run32"));
	apps.extend(from_registry(account, WINDOWS, "Run"));
	apps.extend(from_folder(pc, &FOLDERID_CommonStartup));
	apps.extend(from_folder(account, &FOLDERID_Startup));
	let own = memphis_exe()
		.unwrap_or_default()
		.to_string_lossy()
		.to_lowercase();
	apps.retain(|app| app.program.to_lowercase() != own);
	apps
}

fn from_registry(root: HKEY, windows: &str, switches: &str) -> Vec<App> {
	let switches = values(root, &switches_key(switches));
	let app = |value: Value| {
		if !matches!(value.kind, REG_SZ | REG_EXPAND_SZ) || !is_switched_on(&switches, &value.name)
		{
			return None;
		}
		let (program, args) = split(&expand(&value.text()))?;
		Some(App {
			name: value.name,
			program,
			args,
		})
	};
	values(root, &format!(r"{windows}\Run"))
		.into_iter()
		.filter_map(app)
		.collect()
}

fn from_folder(root: HKEY, id: &GUID) -> Vec<App> {
	let switches = values(root, &switches_key("StartupFolder"));
	let Some(files) = known_folder(id).and_then(|f| fs::read_dir(f).ok()) else {
		return Vec::new();
	};
	let app = |file: fs::DirEntry| {
		let name = file.file_name().to_string_lossy().into_owned();
		let wanted = !file.path().is_dir()
			&& !name.eq_ignore_ascii_case("desktop.ini")
			&& is_switched_on(&switches, &name);
		wanted.then(|| App {
			name,
			program: file.path().to_string_lossy().into_owned(),
			args: String::new(),
		})
	};
	files.flatten().filter_map(app).collect()
}

/// Where Task Manager keeps what was switched off.
fn switches_key(kind: &str) -> String {
	format!(r"{WINDOWS}\Explorer\StartupApproved\{kind}")
}

fn is_switched_on(switches: &[Value], name: &str) -> bool {
	let switch = switches
		.iter()
		.find(|s| s.name.to_lowercase() == name.to_lowercase());
	is_on(switch.map(|s| &s.data[..]))
}

struct Value {
	name: String,
	kind: REG_VALUE_TYPE,
	data: Vec<u8>,
}

impl Value {
	fn text(&self) -> String {
		let units = self
			.data
			.as_chunks()
			.0
			.iter()
			.map(|b| u16::from_le_bytes(*b));
		String::from_utf16_lossy(&units.take_while(|c| *c != 0).collect::<Vec<_>>())
	}
}

/// Every value of a registry key, or none if there is no such key.
fn values(root: HKEY, key: &str) -> Vec<Value> {
	let mut open = ptr::null_mut();
	// SAFETY: the name is NUL-terminated and `open` is a local.
	if unsafe { RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut open) } != ERROR_SUCCESS {
		return Vec::new();
	}
	// Nothing in these keys comes close to that.
	let (mut name, mut data) = (vec![0u16; 16384], vec![0u8; 65536]);
	let values = (0..)
		.map_while(|at| {
			let (mut name_len, mut size) = (name.len() as u32, data.len() as u32);
			let mut kind = 0;
			// SAFETY: both lengths are those of the buffers.
			let result = unsafe {
				RegEnumValueW(
					open,
					at,
					name.as_mut_ptr(),
					&mut name_len,
					ptr::null(),
					&mut kind,
					data.as_mut_ptr(),
					&mut size,
				)
			};
			(result == ERROR_SUCCESS).then(|| Value {
				name: String::from_utf16_lossy(&name[..name_len as usize]),
				kind,
				data: data[..size as usize].to_vec(),
			})
		})
		.collect();
	// SAFETY: closed only here.
	unsafe { RegCloseKey(open) };
	values
}

/// Fills in variables like `%ProgramFiles%`.
fn expand(text: &str) -> String {
	let source = wide(text);
	// SAFETY: `source` is NUL-terminated, and without a buffer only the length
	// comes back.
	let len = unsafe { ExpandEnvironmentStringsW(source.as_ptr(), ptr::null_mut(), 0) };
	let mut expanded = vec![0u16; len as usize];
	// SAFETY: as above, and `len` is that of the buffer.
	unsafe { ExpandEnvironmentStringsW(source.as_ptr(), expanded.as_mut_ptr(), len) };
	let end = expanded
		.iter()
		.position(|c| *c == 0)
		.unwrap_or(expanded.len());
	String::from_utf16_lossy(&expanded[..end])
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
	let mut path = ptr::null_mut();
	// SAFETY: Windows allocates a NUL-terminated string, which is freed here.
	unsafe {
		let result = SHGetKnownFolderPath(id, 0, ptr::null_mut(), &mut path);
		let folder = (result >= 0).then(|| {
			let len = (0..).take_while(|at| *path.add(*at) != 0).count();
			String::from_utf16_lossy(std::slice::from_raw_parts(path, len)).into()
		});
		CoTaskMemFree(path.cast());
		folder
	}
}
