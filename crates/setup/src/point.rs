//! Restore points. Windows only lets admins make them, so setup starts itself
//! again for this one step.

use std::{env, os::windows::process::CommandExt, path::PathBuf, process::Command};

use memphis_core::setup::NoPoint;
use memphis_win::registry::{self, Root, Value};
use windows::{
	Win32::{
		Foundation::*,
		Security::{Authorization::*, *},
		System::{Com::*, LibraryLoader::*, Restore::*, SystemInformation::*, Threading::*},
		UI::Shell::*,
	},
	core::{BOOL, HSTRING, PCWSTR, Result, s, w},
};

pub const MAKE: &str = "--restore-point";
pub const TURN_ON: &str = "--turn-on-restore-points";

const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
/// Minutes that have to pass before Windows makes another one.
const FREQUENCY: &str = "SystemRestorePointCreationFrequency";

/// Asks for permission and waits. `owner` is the window of setup.
pub fn ask(turn_on: bool, owner: isize) -> std::result::Result<(), NoPoint> {
	let exe = HSTRING::from(env::current_exe().unwrap_or_default().as_os_str());
	let argument = HSTRING::from(if turn_on { TURN_ON } else { MAKE });
	let mut info = SHELLEXECUTEINFOW {
		cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
		fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
		hwnd: HWND(owner as *mut _),
		lpVerb: w!("runas"),
		lpFile: PCWSTR(exe.as_ptr()),
		lpParameters: PCWSTR(argument.as_ptr()),
		..Default::default()
	};
	// SAFETY: every string outlives the call, and the handle is closed only here.
	unsafe {
		if let Err(e) = ShellExecuteExW(&mut info) {
			return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
				NoPoint::Refused
			} else {
				NoPoint::Failed
			});
		}
		let mut code = 1;
		WaitForSingleObject(info.hProcess, INFINITE);
		let read = GetExitCodeProcess(info.hProcess, &mut code);
		let _ = CloseHandle(info.hProcess);
		NoPoint::from_exit_code(read.ok().map(|()| code as i32))
	}
}

/// What the process with admin rights does. Returns its exit code.
pub fn run(turn_on: bool) -> i32 {
	if turn_on && !enable() {
		return NoPoint::Failed.exit_code();
	}
	match make() {
		Ok(()) => 0,
		Err(problem) => problem.exit_code(),
	}
}

fn make() -> std::result::Result<(), NoPoint> {
	allow_callbacks().map_err(|_| NoPoint::Failed)?;
	// Otherwise Windows skips it if there was one today, and doesn't say so.
	let before = registry::read(Root::Machine, KEY, FREQUENCY);
	let _ = registry::write(Root::Machine, KEY, FREQUENCY, &Value::Number(0));
	let result = begin_and_end();
	let _ = match before {
		Some(value) => registry::write(Root::Machine, KEY, FREQUENCY, &value),
		None => registry::remove(Root::Machine, KEY, FREQUENCY),
	};
	result
}

type SetRestorePoint =
	unsafe extern "system" fn(*const RESTOREPOINTINFOW, *mut STATEMGRSTATUS) -> BOOL;

fn begin_and_end() -> std::result::Result<(), NoPoint> {
	// SAFETY: the function has this signature, and both structs are locals.
	unsafe {
		let library = LoadLibraryExW(w!("SrClient.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
			.map_err(|_| NoPoint::Failed)?;
		let set = GetProcAddress(library, s!("SRSetRestorePointW")).ok_or(NoPoint::Failed)?;
		let set: SetRestorePoint = std::mem::transmute(set);
		let mut info = RESTOREPOINTINFOW {
			dwEventType: BEGIN_SYSTEM_CHANGE,
			dwRestorePtType: APPLICATION_INSTALL,
			..Default::default()
		};
		let mut name = [0u16; 256];
		for (to, from) in name.iter_mut().zip("Before memphis".encode_utf16()) {
			*to = from;
		}
		info.szDescription = name;
		let mut status = STATEMGRSTATUS::default();
		let made = set(&info, &mut status).as_bool();
		let (code, number) = (status.nStatus, status.llSequenceNumber);
		if !made || code != ERROR_SUCCESS {
			return Err(match code {
				ERROR_SERVICE_DISABLED => NoPoint::TurnedOff,
				_ => NoPoint::Failed,
			});
		}
		if number == 0 {
			return Err(NoPoint::Failed);
		}
		info.dwEventType = END_SYSTEM_CHANGE;
		info.llSequenceNumber = number;
		let _ = set(&info, &mut status);
		if exists(number) {
			Ok(())
		} else {
			Err(NoPoint::Failed)
		}
	}
}

/// The services that take part have to be able to call back.
fn allow_callbacks() -> Result<()> {
	// SAFETY: plain calls with pointers to locals. Windows copies the descriptor.
	unsafe {
		CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
		// Local service, network service, this account, system and admins.
		let text =
			w!("O:BAG:BAD:(A;;0x3;;;LS)(A;;0x3;;;NS)(A;;0x3;;;PS)(A;;0x3;;;SY)(A;;0x3;;;BA)");
		let mut packed = PSECURITY_DESCRIPTOR::default();
		ConvertStringSecurityDescriptorToSecurityDescriptorW(text, 1, &mut packed, None)?;
		// COM doesn't take the packed kind.
		let (mut present, mut default) = (BOOL(0), BOOL(0));
		let (mut acl, mut owner, mut group) =
			(std::ptr::null_mut(), PSID::default(), PSID::default());
		GetSecurityDescriptorDacl(packed, &mut present, &mut acl, &mut default)?;
		GetSecurityDescriptorOwner(packed, &mut owner, &mut default)?;
		GetSecurityDescriptorGroup(packed, &mut group, &mut default)?;
		let mut plain = SECURITY_DESCRIPTOR::default();
		let descriptor = PSECURITY_DESCRIPTOR((&raw mut plain).cast());
		InitializeSecurityDescriptor(descriptor, 1)?;
		SetSecurityDescriptorDacl(descriptor, true, Some(acl), false)?;
		SetSecurityDescriptorOwner(descriptor, Some(owner), false)?;
		SetSecurityDescriptorGroup(descriptor, Some(group), false)?;
		CoInitializeSecurity(
			Some(descriptor),
			-1,
			None,
			None,
			RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
			RPC_C_IMP_LEVEL_IDENTIFY,
			None,
			EOLE_AUTHENTICATION_CAPABILITIES(EOAC_DISABLE_AAA.0 | EOAC_NO_CUSTOM_MARSHAL.0),
			None,
		)
	}
}

/// Windows says it is done before it is, and gives up if this process ends
/// before that. So this waits until the point is in the list.
fn exists(number: i64) -> bool {
	powershell(&format!(
		"foreach ($i in 1..90) {{ if (Get-ComputerRestorePoint -RestorePoint {number} -ErrorAction Ignore) {{ exit 0 }}; Start-Sleep 1 }}; exit 1"
	))
}

/// For the drive with Windows on it.
fn enable() -> bool {
	windows_folder().get(..2).is_some_and(|drive| {
		powershell(&format!(
			"Enable-ComputerRestore -Drive '{drive}\\' -ErrorAction Stop"
		))
	})
}

/// This runs as admin, so nothing may come from variables of the user.
fn windows_folder() -> String {
	let mut folder = [0u16; 260];
	// SAFETY: writes at most as much as fits.
	let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut folder)) } as usize;
	String::from_utf16_lossy(&folder[..length.min(folder.len())])
}

fn powershell(command: &str) -> bool {
	let windows = PathBuf::from(windows_folder());
	Command::new(windows.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
		.args(["-NoProfile", "-NonInteractive", "-Command", command])
		.current_dir(&windows)
		.creation_flags(CREATE_NO_WINDOW.0)
		.status()
		.is_ok_and(|s| s.success())
}
