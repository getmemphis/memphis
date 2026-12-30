use memphis_core::{config::Bind, desktop::Action};
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

/// Shortcuts registered with Windows, until this is dropped.
pub struct Hotkeys {
	window: HWND,
	binds: Vec<Bind>,
	in_game: bool,
}

impl Hotkeys {
	/// `window` receives `WM_HOTKEY`. Also returns the shortcuts that belong
	/// to another program.
	pub fn register(window: HWND, binds: &[Bind]) -> (Self, Vec<String>) {
		let mut taken = Vec::new();
		for (id, bind) in binds.iter().enumerate() {
			if !register(window, id, bind) {
				taken.push(bind.text.clone());
			}
		}
		let hotkeys = Self {
			window,
			binds: binds.to_vec(),
			in_game: false,
		};
		(hotkeys, taken)
	}

	/// Games get to use all shortcuts themselves, except the ones that lead
	/// away from them.
	pub fn set_in_game(&mut self, in_game: bool) {
		if self.in_game == in_game {
			return;
		}
		self.in_game = in_game;
		for (id, bind) in self.binds.iter().enumerate() {
			if leads_away(&bind.action) {
				continue;
			}
			if in_game {
				// SAFETY: fails harmlessly if it was taken.
				unsafe { UnregisterHotKey(self.window, id as i32) };
			} else {
				register(self.window, id, bind);
			}
		}
	}

	pub fn action(&self, id: usize) -> Option<&Action> {
		self.binds.get(id).map(|b| &b.action)
	}
}

impl Drop for Hotkeys {
	fn drop(&mut self) {
		for id in 0..self.binds.len() {
			// SAFETY: fails harmlessly for the ones that were taken.
			unsafe { UnregisterHotKey(self.window, id as i32) };
		}
	}
}

fn register(window: HWND, id: usize, bind: &Bind) -> bool {
	let keys = bind.keys;
	let mut modifiers = 0;
	for (used, flag) in [
		(keys.ctrl, MOD_CONTROL),
		(keys.shift, MOD_SHIFT),
		(keys.alt, MOD_ALT),
		(keys.win, MOD_WIN),
		(!repeats(&bind.action), MOD_NOREPEAT),
	] {
		if used {
			modifiers |= flag;
		}
	}
	// SAFETY: `window` is our own.
	unsafe { RegisterHotKey(window, id as i32, modifiers, keys.key.into()) != 0 }
}

fn leads_away(action: &Action) -> bool {
	matches!(
		action,
		Action::FocusWorkspace(_)
			| Action::FocusWorkspaceUp
			| Action::FocusWorkspaceDown
			| Action::FocusMonitor(_)
	)
}

/// Whether holding the keys down should do it again and again.
fn repeats(action: &Action) -> bool {
	matches!(
		action,
		Action::FocusColumn(_)
			| Action::MoveColumn(_)
			| Action::FocusWorkspaceUp
			| Action::FocusWorkspaceDown
	)
}
