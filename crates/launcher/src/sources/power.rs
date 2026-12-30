use memphis_core::launcher::{Entry, Group, Icon, Mode, finder::Finder};
use windows::{
	Win32::{
		Foundation::*,
		Security::*,
		System::{Power::SetSuspendState, Shutdown::*, Threading::*},
	},
	core::{Error, Result},
};

use super::Source;
use crate::open::{Action, How};

pub struct Power {
	pub wm: Option<HWND>,
}

/// Id, name, detail and icon.
const ALL: [(&str, &str, &str, &str); 6] = [
	("power:lock", "Lock", "", "sign-in"),
	("power:sleep", "Sleep", "", "sleep"),
	("power:sign-out", "Sign out", "", "sign-out"),
	("power:restart", "Restart", "", "restart"),
	("power:shut-down", "Shut down", "", "power"),
	(
		"power:desktop",
		"Back to the Windows desktop",
		"Closes memphis",
		"desktop",
	),
];

impl Source for Power {
	fn mode(&self) -> Mode {
		Mode::Power
	}

	fn find(&mut self, finder: &Finder) -> Vec<Entry> {
		let entry = |(at, (id, name, detail, icon)): (usize, &(&str, &str, &str, &'static str))| {
			let found = finder.find(id, name)?;
			Some(Entry {
				id: id.to_string(),
				name: name.to_string(),
				detail: detail.to_string(),
				icon: Icon::Tile(icon),
				group: Group::Apps,
				matched: found.matched,
				// In their own order.
				score: found.score + (ALL.len() - at) as u32,
			})
		};
		ALL.iter().enumerate().filter_map(entry).collect()
	}

	fn open(&self, id: &str, _: How) -> Option<Action> {
		// Nothing is forced, so programs can still ask to save.
		Some(match id {
			// SAFETY: always works or fails harmlessly.
			"power:lock" => Action::Call("Lock", || unsafe { LockWorkStation() }),
			"power:sleep" => Action::Call("Sleep", || {
				may_shut_down()?;
				// SAFETY: always works or fails harmlessly.
				match unsafe { SetSuspendState(0, 0, 0) } {
					0 => Err(Error::from_thread()),
					_ => Ok(()),
				}
			}),
			"power:sign-out" => Action::Call("Sign out", || end(EWX_LOGOFF)),
			"power:restart" => Action::Call("Restart", || end(EWX_REBOOT)),
			"power:shut-down" => Action::Call("Shut down", || end(EWX_POWEROFF)),
			"power:desktop" => Action::Close(self.wm?),
			_ => return None,
		})
	}
}

fn end(how: EXIT_WINDOWS_FLAGS) -> Result<()> {
	may_shut_down()?;
	let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
	// SAFETY: always works or fails harmlessly.
	unsafe { ExitWindowsEx(how, reason) }
}

/// Every user has this right, but it has to be switched on.
fn may_shut_down() -> Result<()> {
	// SAFETY: plain Win32 calls with pointers to locals.
	unsafe {
		let mut token = HANDLE::default();
		OpenProcessToken(
			GetCurrentProcess(),
			TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
			&mut token,
		)?;
		let mut rights = TOKEN_PRIVILEGES {
			PrivilegeCount: 1,
			..Default::default()
		};
		rights.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
		let luid = &mut rights.Privileges[0].Luid;
		let result = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, luid)
			.and_then(|()| AdjustTokenPrivileges(token, false, Some(&rights), 0, None, None));
		let _ = CloseHandle(token);
		result
	}
}
