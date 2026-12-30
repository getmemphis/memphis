//! memphis-launcher.exe: finds and opens things. Waits hidden until
//! memphis-wm.exe asks for it, and ends together with it.
#![cfg(windows)]
#![windows_subsystem = "windows"]

#[cfg(debug_assertions)]
mod demo;
mod panel;

use std::{cell::RefCell, env, process::ExitCode};

use memphis_core::launcher::{
	Mode,
	field::Field,
	list::List,
	sum::{self, Sum},
};
use memphis_ui::{Panel, Screen, theme};
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::HMONITOR,
		System::Threading::*,
		UI::{HiDpi::*, WindowsAndMessaging::*},
	},
	core::Result,
};

/// Opens the panel on the monitor in `wparam`, or closes it.
const OPEN: u32 = WM_APP + 1;

thread_local! {
	static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
	// The process it belongs to.
	let Some(parent) = env::args().nth(1).and_then(|pid| pid.parse().ok()) else {
		return ExitCode::FAILURE;
	};
	match run(parent) {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

fn run(parent: u32) -> Result<()> {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		let parent = OpenProcess(PROCESS_SYNCHRONIZE, false, parent)?;
		PANEL.set(Some(Panel::new("memphis-launcher", Some(on_message))?));
		let mut message = MSG::default();
		loop {
			while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
				let _ = TranslateMessage(&message);
				DispatchMessageW(&message);
			}
			let result = MsgWaitForMultipleObjectsEx(
				Some(&[parent]),
				INFINITE,
				QS_ALLINPUT,
				MWMO_INPUTAVAILABLE,
			);
			if result == WAIT_OBJECT_0 {
				return Ok(());
			}
		}
	}
}

unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	match message {
		OPEN => PANEL.with_borrow_mut(|panel| {
			let Some(panel) = panel else { return };
			if panel.is_shown() {
				panel.hide();
			} else {
				let _ = show(panel, HMONITOR(wparam.0 as *mut _));
			}
		}),
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}

fn show(panel: &mut Panel, monitor: HMONITOR) -> Result<()> {
	let text = env::args().nth(2).unwrap_or_default();
	let screen = Screen::of(monitor)?;
	let layout = panel::Layout::on(&screen);
	let mut field = Field::default();
	field.insert(&text);
	let (mode, rest) = Mode::of(&text);
	let mut list = List::new(layout.rows);
	list.start(1);
	#[cfg(debug_assertions)]
	list.add(1, demo::entries(&text));
	let sum = if mode == Mode::Sum {
		sum::solve(rest)
	} else {
		Sum::Unfinished
	};
	let view = panel::View {
		theme: theme(),
		field: &field,
		mode,
		list: &list,
		sum: &sum,
		empty: "Nothing found",
		hint: None,
		icons: &Default::default(),
	};
	panel.show(&screen, layout.size(&view), |canvas| {
		layout.draw(canvas, &view)
	})
}
