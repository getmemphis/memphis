//! Locking, sleeping and ending. Nothing is forced, so programs can still ask
//! to save.

use memphis_core::quick::Power;
use memphis_win::shell;
use windows::{
	Win32::{
		Foundation::*,
		Security::*,
		System::{Power::SetSuspendState, Shutdown::*, Threading::*},
	},
	core::{Error, Result},
};

use crate::ask::may_end;

/// Can take as long as someone thinks about unsaved work.
pub fn run(how: Power) -> Result<()> {
	match how {
		// SAFETY: always works or fails harmlessly.
		Power::Lock => unsafe { LockWorkStation() },
		Power::Sleep => {
			may_shut_down()?;
			// SAFETY: always works or fails harmlessly.
			match unsafe { SetSuspendState(0, 0, 0) } {
				0 => Err(Error::from_thread()),
				_ => Ok(()),
			}
		}
		Power::SignOut => end(EWX_LOGOFF),
		Power::Restart => end(EWX_REBOOT),
		Power::ShutDown => end(EWX_POWEROFF),
	}
}

fn end(how: EXIT_WINDOWS_FLAGS) -> Result<()> {
	if !shell::explorer_is_shell() && !may_end(how == EWX_LOGOFF) {
		return Ok(());
	}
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
