//! Installing and uninstalling, on a thread of its own.

use std::{
	fs, io,
	path::{Path, PathBuf},
};

use memphis_core::theme::DARK;
use memphis_core::{
	setup::{self, NoPoint, Options, Report, Step},
	shell::command_line,
	version::Version,
};
use memphis_ui::theme as ui_theme;
use memphis_win::{
	registry::{self, Root, Value},
	shell,
};
use windows::Win32::{
	System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
	UI::WindowsAndMessaging::{
		SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
	},
};

use crate::{point, system};

include!(concat!(env!("OUT_DIR"), "/files.rs"));

pub const VERSION: &str = env!("SETUP_VERSION");
const STUB: &str = "memphis.exe";
const CURSOR_KEY: &str = r"Control Panel\Cursors";
const CURSOR_SCHEME_KEY: &str = r"Control Panel\Cursors\Schemes";
const CURSORS: &[(&str, &str)] = &[
	("arrow.cur", "Arrow"),
	("help.cur", "Help"),
	("working.ani", "AppStarting"),
	("wait.ani", "Wait"),
	("precise.cur", "Crosshair"),
	("text.cur", "IBeam"),
	("pen.cur", "NWPen"),
	("no.cur", "No"),
	("size-ns.cur", "SizeNS"),
	("size-we.cur", "SizeWE"),
	("size-nwse.cur", "SizeNWSE"),
	("size-nesw.cur", "SizeNESW"),
	("move.cur", "SizeAll"),
	("up.cur", "UpArrow"),
	("hand.cur", "Hand"),
	("place.cur", "Pin"),
	("person.cur", "Person"),
];

pub struct Install {
	pub folder: PathBuf,
	pub options: Options,
	/// Memphis is running and may be closed.
	pub close: bool,
	/// Restore points are off and may be turned on.
	pub turn_on: bool,
	/// The window of setup.
	pub owner: isize,
}

#[derive(Debug)]
pub enum Problem {
	/// By the user.
	Stopped,
	StillOpen,
	NoPoint(NoPoint),
	Failed(String),
}

impl From<io::Error> for Problem {
	fn from(e: io::Error) -> Self {
		match e.kind() {
			io::ErrorKind::Interrupted => Self::Stopped,
			_ => Self::Failed(e.to_string()),
		}
	}
}

/// Puts back what was changed so far, latest first.
#[derive(Default)]
struct Undo(Vec<Box<dyn FnOnce()>>);

impl Drop for Undo {
	fn drop(&mut self) {
		while let Some(undo) = self.0.pop() {
			undo();
		}
	}
}

impl Undo {
	/// Changes a value in the registry of this account. None removes it.
	fn set(&mut self, key: &'static str, name: &'static str, new: Option<Value>) -> io::Result<()> {
		let old = registry::read(Root::User, key, name);
		let put = move |value: Option<Value>| match value {
			Some(value) => registry::write(Root::User, key, name, &value),
			None => registry::remove(Root::User, key, name),
		};
		put(new)?;
		self.0.push(Box::new(move || {
			let _ = put(old);
		}));
		Ok(())
	}
}

fn refresh_cursors() {
	// SAFETY: no buffers are passed, and Windows reloads the current scheme.
	let _ = unsafe {
		SystemParametersInfoW(
			SPI_SETCURSORS,
			0,
			None,
			SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
		)
	};
}

fn install_cursors(folder: &Path, dark: bool, files: &[(&str, &[u8])]) -> io::Result<bool> {
	let theme = if dark { "dark" } else { "light" };
	let cursor_folder = folder.join("cursors").join(theme);
	fs::create_dir_all(&cursor_folder)?;

	let mut installed = false;
	let mut paths = Vec::new();
	for (name, windows_name) in CURSORS {
		let package_name = format!("cursor-{theme}-{name}");
		if let Some((_, data)) = files
			.iter()
			.find(|(file, _)| *file == package_name.as_str())
		{
			let path = cursor_folder.join(name);
			fs::write(&path, data)?;
			let path = path.to_string_lossy().into_owned();
			paths.push((*windows_name, path));
			installed = true;
		}
		let flat = folder.join(package_name);
		let _ = fs::remove_file(flat);
	}
	if !installed {
		return Ok(false);
	}

	let scheme_name = format!("memphis {theme}");
	let scheme = paths
		.iter()
		.map(|(_, path)| path.as_str())
		.collect::<Vec<_>>()
		.join(",");
	registry::write(
		Root::User,
		CURSOR_SCHEME_KEY,
		&scheme_name,
		&Value::Text(scheme),
	)?;
	let scheme_source = registry::read(Root::User, CURSOR_KEY, "Scheme Source");
	registry::write(
		Root::User,
		CURSOR_KEY,
		"Scheme Source",
		&Value::Text(scheme_name.clone()),
	)?;
	registry::write(
		Root::User,
		system::APPS,
		"CursorBeforeSchemeSource",
		&scheme_source.map_or_else(|| Value::Text(String::new()), |value| value),
	)?;
	for (windows_name, path) in paths {
		let backup_name = format!("CursorBefore{windows_name}");
		let old = registry::read(Root::User, CURSOR_KEY, windows_name);
		registry::write(
			Root::User,
			system::APPS,
			&backup_name,
			&old.map_or_else(|| Value::Text(String::new()), |value| value),
		)?;
		registry::write(Root::User, CURSOR_KEY, windows_name, &Value::Text(path))?;
	}
	refresh_cursors();
	Ok(true)
}

fn restore_cursors(folder: &Path) -> io::Result<()> {
	if let Some(Value::Text(path)) =
		registry::read(Root::User, system::APPS, "CursorBeforeSchemeSource")
	{
		if path.is_empty() {
			let _ = registry::remove(Root::User, CURSOR_KEY, "Scheme Source");
		} else {
			registry::write(Root::User, CURSOR_KEY, "Scheme Source", &Value::Text(path))?;
		}
		let _ = registry::remove(Root::User, system::APPS, "CursorBeforeSchemeSource");
	}
	let _ = registry::remove(Root::User, CURSOR_SCHEME_KEY, "memphis light");
	let _ = registry::remove(Root::User, CURSOR_SCHEME_KEY, "memphis dark");
	for (_, windows_name) in CURSORS {
		let backup_name = format!("CursorBefore{windows_name}");
		if let Some(Value::Text(path)) = registry::read(Root::User, system::APPS, &backup_name) {
			if path.is_empty() {
				let _ = registry::remove(Root::User, CURSOR_KEY, windows_name);
			} else {
				registry::write(Root::User, CURSOR_KEY, windows_name, &Value::Text(path))?;
			}
			let _ = registry::remove(Root::User, system::APPS, &backup_name);
		}
	}
	let _ = fs::remove_dir_all(folder.join("cursors"));
	refresh_cursors();
	Ok(())
}

pub fn install(plan: &Install, report: Report) -> Result<(), Problem> {
	// SAFETY: a plain COM call, for the shortcut.
	let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
	let folder = &plan.folder;
	let exe = folder.join(STUB);
	let mut say = |text: &str, progress| match report(text, progress) {
		true => Ok(()),
		false => Err(Problem::Stopped),
	};
	let (_, stub) = FILES
		.iter()
		.find(|(name, _)| *name == STUB)
		.ok_or(Problem::Failed("This setup has no files in it.".into()))?;
	let files: Vec<_> = FILES.iter().copied().filter(|f| f.0 != STUB).collect();
	let version: Version = VERSION
		.parse()
		.map_err(|_| Problem::Failed("This setup has no version.".into()))?;

	if plan.close {
		say("Closing memphis", 0.0)?;
		if !system::close(folder) {
			return Err(Problem::StillOpen);
		}
	}
	// Dropped in the opposite order: files go last.
	let mut installed = None;
	let mut undo = Undo::default();
	for (step, wanted) in plan.options.steps() {
		match step {
			Step::RestorePoint if wanted => {
				say("Making a restore point", 0.0)?;
				point::ask(plan.turn_on, plan.owner).map_err(Problem::NoPoint)?;
			}
			Step::RestorePoint => (),
			Step::Files => {
				say(&format!("mkdir {}", folder.display()), 0.2)?;
				let setup = fs::read(std::env::current_exe()?)?;
				let mut report = |text: &str, done: f32| say(text, 0.2 + 0.6 * done).is_ok();
				let new = setup::install_files(folder, version, stub, &setup, &files, &mut report)?;
				let dark = ui_theme().window == DARK.window;
				if let Err(error) = install_cursors(folder, dark, &files) {
					return Err(Problem::Failed(format!(
						"Couldn’t install cursors: {error}"
					)));
				}
				installed = Some(new);
			}
			Step::Register => {
				say("add to the list of apps", 0.8)?;
				if system::installed_in().is_none() {
					undo.0.push(Box::new(|| {
						let _ = registry::remove_key(Root::User, system::APPS);
					}));
				}
				let text = |path: PathBuf| Value::Text(path.to_string_lossy().into_owned());
				let uninstall = folder.join("uninstall.exe");
				let size: usize = FILES.iter().map(|(_, data)| data.len()).sum();
				for (name, value) in [
					("DisplayName", Value::Text(system::NAME.into())),
					("Publisher", Value::Text(system::NAME.into())),
					("DisplayIcon", text(exe.clone())),
					(system::LOCATION, text(folder.clone())),
					(
						"UninstallString",
						Value::Text(format!("\"{}\"", uninstall.display())),
					),
					("EstimatedSize", Value::Number(size as u32 / 1024)),
					("NoModify", Value::Number(1)),
					("NoRepair", Value::Number(1)),
				] {
					undo.set(system::APPS, name, Some(value))?;
				}
			}
			Step::StartMenu => {
				let failed = || Problem::Failed("The start menu folder is missing.".into());
				let shortcut = match system::shortcut() {
					Some(shortcut) => shortcut,
					None if wanted => return Err(failed()),
					None => continue,
				};
				let old = fs::read(&shortcut).ok();
				if wanted {
					say("add to the start menu", 0.85)?;
				}
				if wanted || old.is_some() {
					let at = shortcut.clone();
					undo.0.push(Box::new(move || {
						let _ = match old {
							Some(old) => fs::write(&at, old),
							None => fs::remove_file(&at),
						};
					}));
				}
				if wanted {
					system::make_shortcut(&shortcut, folder)
						.map_err(|e| Problem::Failed(e.message()))?;
				} else {
					let _ = fs::remove_file(&shortcut);
				}
			}
			Step::SignIn => {
				if wanted {
					say("start at sign-in", 0.9)?;
				}
				let command = Value::Text(format!("\"{}\"", exe.display()));
				undo.set(system::RUN, system::NAME, wanted.then_some(command))?;
			}
			Step::Shell if wanted => {
				say("set as the shell", 0.95)?;
				let command =
					command_line(&exe.to_string_lossy()).map_err(|e| Problem::Failed(e.into()))?;
				let old = shell::read();
				shell::write(&command)?;
				undo.0.push(Box::new(move || {
					let _ = match old {
						Some(old) => shell::write(&old),
						None => shell::remove(),
					};
				}));
			}
			// Someone went back to the Windows desktop.
			Step::Shell if system::is_shell(folder) => shell::remove()?,
			Step::Shell => (),
		}
	}
	undo.0.clear();
	if let Some(installed) = installed {
		installed.keep();
	}
	Ok(())
}

pub fn uninstall(folder: &Path, keep_settings: bool, report: Report) -> Result<(), Problem> {
	if !system::installed_in().is_some_and(|at| system::same(&at, folder)) {
		let text = format!("Setup didn’t put memphis in {}.", folder.display());
		return Err(Problem::Failed(text));
	}
	report("Putting the Windows desktop back", 0.0);
	if system::is_shell(folder) {
		shell::remove()?;
	}
	restore_cursors(folder)
		.map_err(|error| Problem::Failed(format!("Couldn’t restore Windows cursors: {error}")))?;
	if !system::close(folder) {
		return Err(Problem::Failed(
			"memphis is still open and didn’t close. Close it yourself, then try again.".into(),
		));
	}
	// Nothing is deleted before there is a desktop.
	if !shell::open_explorer() {
		return Err(Problem::Failed(
			"The Windows desktop didn’t open. Sign out and back in, then try again.".into(),
		));
	}
	report("Deleting files", 0.3);
	let exe = folder.join(STUB).to_string_lossy().to_lowercase();
	let run = registry::read_text(Root::User, system::RUN, system::NAME);
	if run.is_some_and(|run| run.to_lowercase().contains(&exe)) {
		registry::remove(Root::User, system::RUN, system::NAME)?;
	}
	if let Some(shortcut) = system::shortcut() {
		let _ = fs::remove_file(shortcut);
	}
	setup::remove_files(folder, &mut |_, done| {
		report("Deleting files", 0.3 + 0.6 * done)
	})?;
	if !keep_settings {
		system::remove_settings()?;
	}
	registry::remove_key(Root::User, system::APPS)?;
	Ok(())
}
