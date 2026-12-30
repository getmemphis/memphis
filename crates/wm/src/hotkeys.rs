use memphis_core::{config::Bind, desktop::Action};
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

/// Shortcuts registered with Windows, until this is dropped.
pub struct Hotkeys {
	window: HWND,
	binds: Vec<Bind>,
}

impl Hotkeys {
	/// `window` receives `WM_HOTKEY`. Also returns the shortcuts that belong
	/// to another program.
	pub fn register(window: HWND, binds: &[Bind]) -> (Self, Vec<String>) {
		let mut taken = Vec::new();
		for (id, bind) in binds.iter().enumerate() {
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
			if unsafe { RegisterHotKey(window, id as i32, modifiers, keys.key.into()) } == 0 {
				taken.push(bind.text.clone());
			}
		}
		let binds = binds.to_vec();
		(Self { window, binds }, taken)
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
