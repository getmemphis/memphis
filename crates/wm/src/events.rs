//! Hears from Windows when windows open, close, move or get focus. The hooks
//! run in our own process, nothing is loaded into other programs.

use std::{cell::RefCell, ptr};

use memphis_core::geometry::WindowId;
use windows_sys::Win32::{
	Foundation::HWND,
	UI::{Accessibility::*, WindowsAndMessaging::*},
};

use crate::windows::id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
	Shown(WindowId),
	Gone(WindowId),
	Focused,
	DragStarted(WindowId),
	DragEnded(WindowId),
	/// The focused window moved or changed size.
	Changed(WindowId),
}

/// Posted to the main window when there are events to handle.
pub const WM_EVENTS: u32 = WM_APP + 1;

thread_local! {
	static QUEUE: RefCell<(HWND, Vec<Event>)> = const { RefCell::new((ptr::null_mut(), Vec::new())) };
}

pub fn take() -> Vec<Event> {
	QUEUE.with_borrow_mut(|(_, events)| std::mem::take(events))
}

fn push(event: Event) {
	QUEUE.with_borrow_mut(|(target, events)| {
		if events.is_empty() {
			// SAFETY: posting to our own window.
			unsafe { PostMessageW(*target, WM_EVENTS, 0, 0) };
		}
		if events.last() != Some(&event) {
			events.push(event);
		}
	});
}

unsafe extern "system" fn on_event(
	_: HWINEVENTHOOK,
	event: u32,
	window: HWND,
	object: i32,
	child: i32,
	_: u32,
	_: u32,
) {
	if window.is_null() || object != OBJID_WINDOW || child != 0 {
		return;
	}
	let window = id(window);
	push(match event {
		EVENT_SYSTEM_FOREGROUND => Event::Focused,
		EVENT_SYSTEM_MOVESIZESTART => Event::DragStarted(window),
		EVENT_SYSTEM_MOVESIZEEND => Event::DragEnded(window),
		EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED | EVENT_SYSTEM_MINIMIZEEND => {
			Event::Shown(window)
		}
		EVENT_OBJECT_HIDE
		| EVENT_OBJECT_DESTROY
		| EVENT_OBJECT_CLOAKED
		| EVENT_SYSTEM_MINIMIZESTART => Event::Gone(window),
		EVENT_OBJECT_LOCATIONCHANGE => Event::Changed(window),
		_ => return,
	});
}

fn hook(first: u32, last: u32, thread: u32) -> HWINEVENTHOOK {
	let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
	// SAFETY: the callback is called on this thread, while it reads messages.
	unsafe {
		SetWinEventHook(
			first,
			last,
			ptr::null_mut(),
			Some(on_event),
			0,
			thread,
			flags,
		)
	}
}

/// Starts listening. `target` receives `WM_EVENTS`.
pub fn listen(target: HWND) {
	QUEUE.with_borrow_mut(|queue| queue.0 = target);
	for (first, last) in [
		(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
		(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
		(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
		(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
		(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
	] {
		hook(first, last, 0);
	}
}

/// Follows the size and place of one window. Listening to all of them would
/// also report every mouse move, even in games.
pub struct Follow {
	hook: HWINEVENTHOOK,
	thread: u32,
}

impl Follow {
	pub const fn nothing() -> Self {
		Self {
			hook: ptr::null_mut(),
			thread: 0,
		}
	}

	pub fn switch_to(&mut self, window: HWND) {
		// SAFETY: accepts any handle.
		let thread = unsafe { GetWindowThreadProcessId(window, ptr::null_mut()) };
		if thread == self.thread {
			return;
		}
		if !self.hook.is_null() {
			// SAFETY: this hook was set by us and is removed once.
			unsafe { UnhookWinEvent(self.hook) };
		}
		self.thread = thread;
		self.hook = match thread {
			0 => ptr::null_mut(),
			_ => hook(
				EVENT_OBJECT_LOCATIONCHANGE,
				EVENT_OBJECT_LOCATIONCHANGE,
				thread,
			),
		};
	}
}
