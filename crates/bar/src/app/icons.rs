//! The tray: icons of apps, the grid they are in, and the label above it.

use std::{env, fs, path::PathBuf};

use windows::Win32::Foundation::RECT;

use super::*;

/// How often to look for clicks elsewhere, only while the grid is open.
const GRID_MS: u32 = 50;
/// How far the mouse moves before it drags.
const DRAG: f32 = 5.0;

/// The grid of tray icons. Only there while it is open.
pub(super) struct Open {
	pub(super) panel: Panel,
	pub(super) monitor: isize,
	grid: Grid,
	slots: Vec<u32>,
	hover: Option<usize>,
	/// Has the keyboard.
	focus: Option<usize>,
	/// Of the panel, in pixels.
	at: (i32, i32),
	scale: f32,
	/// The window in front when it opened.
	front: HWND,
}

/// Slot, middle, top and height in pixels, and monitor of an icon.
type Spot = (u32, f32, f32, f32, isize);

impl Bar {
	fn spot(&self, monitor: isize, slot: u32) -> Option<Spot> {
		let at = self.kept.iter().position(|s| *s == slot)?;
		let place = (self.places.iter()).find(|p| p.target == Target::Kept(at))?;
		let middle = self.left() as f32 + (place.x + place.w / 2.0) * self.scale;
		let tall = HEIGHT as f32 * self.scale;
		Some((slot, middle, self.top as f32, tall, monitor))
	}
}

/// An icon the mouse button went down on.
pub(super) struct Held {
	slot: u32,
	/// Of the mouse, in pixels.
	from: (i32, i32),
	/// The picture at the mouse, once it is dragged.
	dragged: Option<Panel>,
	to: Option<Side>,
	/// The grid opened only for this.
	opened: bool,
	/// With Escape, and the button is still down.
	cancelled: bool,
}

/// Where a dragged icon can go.
#[derive(Clone, Copy, PartialEq)]
enum Side {
	/// On this monitor, before this icon, and where that is.
	Bar(isize, usize, f32),
	Grid,
}

impl Drop for Held {
	fn drop(&mut self) {
		if let Some(panel) = &self.dragged {
			// SAFETY: our own window.
			let _ = unsafe { DestroyWindow(panel.window()) };
		}
	}
}

impl Drop for Open {
	fn drop(&mut self) {
		// SAFETY: our own window.
		let _ = unsafe { DestroyWindow(self.panel.window()) };
	}
}

impl App {
	/// From an app, about its icon. Returns whether that worked.
	pub fn icon_changed(&mut self, data: &[u8]) -> bool {
		let Some(request) = Request::read(data) else {
			return false;
		};
		let (path, picture) = match &request {
			Request::Add(change) => (program(change.id.window), change.picture),
			Request::Modify(change) => (String::new(), change.picture),
			Request::Remove(_) | Request::Version(..) => (String::new(), None),
		};
		let file = path.rsplit('\\').next().unwrap_or_default();
		let gone = self.forget_closed();
		let before = self.seen_from_bar();
		let shown = self.shown();
		let slot = match self.tray.apply(request, file) {
			Applied::Refused => return false,
			Applied::Removed(slot) => {
				self.looks.remove(&slot);
				slot
			}
			Applied::Changed(slot) => {
				let look = self.looks.entry(slot).or_insert_with(|| Look::new(path));
				if let Some(picture) = picture {
					look.set_picture(picture);
				}
				slot
			}
		};
		// It belongs there, or still is.
		let on_bar = self.tray.split(&self.kept).0.contains(&slot)
			|| self.bars.values().any(|bar| bar.kept.contains(&slot));
		let moved = self.grid.is_some() && shown != self.shown();
		if gone || on_bar || moved || before != self.seen_from_bar() {
			self.draw_all();
		} else if self.grid.is_some() {
			self.draw_grid();
		}
		if self.label.as_ref().is_some_and(|(_, s)| *s == Some(slot)) {
			self.label_hovered();
		}
		true
	}

	/// Slots of all icons that aren't hidden.
	fn shown(&self) -> Vec<u32> {
		self.tray.icons().map(|icon| icon.slot).collect()
	}

	/// Whether there are icons, and a dot.
	fn seen_from_bar(&self) -> (bool, bool) {
		let mut icons = self.tray.icons().peekable();
		(icons.peek().is_some(), icons.any(|icon| icon.dot))
	}

	/// Apps that crash don't take their icons with them. Returns whether there
	/// were any.
	pub(super) fn forget_closed(&mut self) -> bool {
		let gone = self.tray.retain(tray::exists);
		for slot in &gone {
			self.looks.remove(slot);
		}
		!gone.is_empty()
	}

	pub(super) fn click_icon(&mut self, slot: u32, click: Click, at: (i32, i32)) {
		if self.forget_closed() {
			self.draw_all();
		}
		// SAFETY: always works.
		let double = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
		let last = self.last_click.take();
		let click = match click {
			Click::Left if last.is_some_and(|(s, t)| s == slot && t.elapsed() < double) => {
				Click::Double
			}
			Click::Left => {
				self.last_click = Some((slot, Instant::now()));
				Click::Left
			}
			other => other,
		};
		if let Some(icon) = self.tray.get(slot) {
			tray::click(icon, click, at);
		}
		let on_bar = self.bars.values().any(|bar| bar.kept.contains(&slot));
		if on_bar && dots(&self.tray, &[slot]) {
			self.tray.seen(slot);
			self.draw_all();
		}
	}

	/// Clicks without the mouse, at the middle of the icon.
	pub(super) fn use_icon(&mut self, slot: u32, click: Click) {
		if let Some((_, middle, top, tall, _)) = self.place_of(slot) {
			self.click_icon(slot, click, (middle as i32, (top + tall / 2.0) as i32));
		}
	}

	/// Keeps it on the bar, or puts it back into the grid.
	pub(super) fn keep_or_remove(&mut self, window: HWND, slot: u32) {
		let Some(program) = self.tray.get(slot).map(|icon| icon.program.clone()) else {
			return;
		};
		let text = match self.kept.contains(&program) {
			true => {
				self.kept.remove(&program);
				"Removed from the bar"
			}
			false => {
				self.kept.put_before(&program, None);
				"Kept on the bar"
			}
		};
		save_kept(&self.kept);
		self.draw_all();
		access::announce(window, text);
	}

	pub(super) fn toggle_grid(&mut self, monitor: isize) {
		let open = self.grid.as_ref().map(|open| open.monitor);
		self.close_grid();
		if open != Some(monitor) {
			self.open_grid(monitor);
		}
	}

	fn open_grid(&mut self, monitor: isize) {
		let Some(panel) = quiet_panel("memphis-tray", "Tray icons", Some(on_grid_message)) else {
			return;
		};
		forget_keys();
		self.grid = Some(Open {
			panel,
			monitor,
			grid: Grid::of(0),
			slots: Vec::new(),
			hover: None,
			focus: None,
			at: (0, 0),
			scale: 1.0,
			// SAFETY: always works.
			front: unsafe { GetForegroundWindow() },
		});
		// SAFETY: a timer on our own window.
		unsafe { SetTimer(Some(self.window), GRID_TIMER, GRID_MS, None) };
		self.draw_all();
	}

	/// Also shows it on the bars.
	fn close_grid(&mut self) {
		if self.grid.is_some() {
			self.drop_grid();
			self.draw_all();
		}
	}

	/// Returns whether it had the keyboard, which the bar has now.
	pub(super) fn drop_grid(&mut self) -> bool {
		let mut had_keyboard = false;
		if let Some(open) = self.grid.take() {
			self.held = None;
			for slot in &open.slots {
				self.tray.seen(*slot);
			}
			access::hidden(open.panel.window());
			// SAFETY: our own windows.
			had_keyboard = unsafe { GetFocus() } == open.panel.window();
			if had_keyboard && let Some(bar) = self.bars.get_mut(&open.monitor) {
				bar.focus = Some(Target::Arrow);
				// SAFETY: our own window.
				let _ = unsafe { SetFocus(Some(bar.panel.window())) };
			}
			// SAFETY: our own window and timer.
			let _ = unsafe { KillTimer(Some(self.window), GRID_TIMER) };
			self.show_label(None);
		}
		had_keyboard
	}

	/// Closes the grid after a click elsewhere, or when another window comes
	/// to the front.
	pub fn watch_grid(&mut self) {
		if self.forget_closed() {
			self.draw_all();
			self.label_hovered();
		}
		if self.held.is_some() {
			if escape_pressed() {
				self.cancel_drag();
			}
			return;
		}
		let Some(open) = &self.grid else {
			return;
		};
		let ours = |window: HWND| {
			window == open.panel.window()
				|| (self.bars.values())
					.find(|bar| bar.panel.window() == window)
					.and_then(|bar| bar.target(cursor().0 - bar.left()))
					.is_some_and(|t| matches!(t, Target::Arrow | Target::Kept(_)))
		};
		// SAFETY: always works.
		let front = unsafe { GetForegroundWindow() };
		let other = ![HWND::default(), open.front, open.panel.window()].contains(&front);
		// With the keyboard here, it arrives as a key.
		let escape = escape_pressed() && open.focus.is_none();
		if pressed_elsewhere(ours) || escape || other {
			self.close_grid();
		}
	}

	pub(super) fn draw_grid(&mut self) {
		let Some(open) = &mut self.grid else {
			return;
		};
		let Some(bar) = self.bars.get(&open.monitor) else {
			return;
		};
		let arrow = bar.places.iter().find(|p| p.target == Target::Arrow);
		let Some(arrow) = arrow.filter(|_| bar.panel.is_shown()) else {
			if self.drop_grid() {
				self.draw_all();
			}
			return;
		};
		let scale = bar.scale;
		open.slots.clone_from(&bar.others);
		open.grid = Grid::of(open.slots.len());
		open.scale = scale;
		open.hover = open.hover.filter(|at| *at < open.slots.len());
		let last = open.slots.len().saturating_sub(1);
		open.focus = open.focus.map(|at| at.min(last));
		let (w, h) = open.grid.size();
		let middle = bar.left() as f32 + (arrow.x + arrow.w / 2.0) * scale;
		open.at = (
			inside(middle, w * scale, bar.bounds, scale),
			bar.top - ((h + grid::GAP) * scale) as i32,
		);
		let away = self.held.as_ref();
		let away = away.filter(|h| h.dragged.is_some()).map(|h| h.slot);
		let icons = views(&self.tray, &self.looks, &open.slots, away);
		let _ = open
			.panel
			.show_at(open.at, grid::size(&open.grid), scale, |canvas| {
				grid::draw(
					canvas,
					&theme(),
					scale,
					&open.grid,
					&icons,
					open.hover,
					open.focus,
				);
			});
		let controls = (open.slots.iter().enumerate())
			.map(|(at, slot)| {
				let cell = open.grid.cell(at);
				let place = (
					open.at.0 as f32 + cell.x * scale,
					open.at.1 as f32 + cell.y * scale,
				);
				let size = (cell.w * scale, cell.h * scale);
				icon_control(&self.tray, &self.looks, *slot, place, size)
			})
			.collect();
		access::show(
			open.panel.window(),
			access::Content {
				name: "Background apps".into(),
				controls,
				focus: open.focus,
			},
		);
		// SAFETY: a timer on our own window. Setting it again starts it over.
		unsafe { SetTimer(Some(self.window), REST_TIMER, REST_AFTER_MS, None) };
	}

	/// The icon there, and its slot.
	fn in_grid(&self, x: i32, y: i32) -> Option<(usize, u32)> {
		let open = self.grid.as_ref()?;
		let at = (open.grid).at(x as f32 / open.scale, y as f32 / open.scale)?;
		Some((at, *open.slots.get(at)?))
	}

	/// Gives the keyboard to the grid, if it is open.
	pub(super) fn focus_grid(&mut self) {
		let Some(open) = &mut self.grid else {
			return;
		};
		open.focus = Some(0);
		// SAFETY: our own window.
		let _ = unsafe { SetFocus(Some(open.panel.window())) };
		if let Some(bar) = self.bars.get_mut(&open.monitor) {
			bar.focus = None;
		}
		self.draw_all();
		self.label_hovered();
	}

	pub fn grid_key(&mut self, key: VIRTUAL_KEY, back: bool) {
		let Some(open) = &mut self.grid else {
			return;
		};
		let (at, window) = (open.focus.unwrap_or(0), open.panel.window());
		let Some(slot) = open.slots.get(at).copied() else {
			return;
		};
		let last = open.slots.len() - 1;
		let to = match key {
			VK_LEFT => open.grid.step(at, (-1, 0)),
			VK_RIGHT => open.grid.step(at, (1, 0)),
			VK_UP => open.grid.step(at, (0, -1)),
			VK_DOWN => open.grid.step(at, (0, 1)),
			VK_TAB if back => at.checked_sub(1).unwrap_or(last),
			VK_TAB => (at + 1) % (last + 1),
			VK_HOME => 0,
			VK_END => last,
			VK_ESCAPE => {
				self.close_grid();
				return;
			}
			VK_RETURN | VK_SPACE => {
				self.use_icon(slot, Click::Enter);
				return;
			}
			VK_P => {
				self.keep_or_remove(window, slot);
				self.label_hovered();
				return;
			}
			_ => return,
		};
		open.focus = Some(to);
		self.draw_grid();
		self.label_hovered();
	}

	/// The menu key or Shift+F10.
	pub fn grid_menu(&mut self) {
		let open = self.grid.as_ref();
		if let Some(slot) = open.and_then(|o| o.slots.get(o.focus?).copied()) {
			self.use_icon(slot, Click::Menu);
		}
	}

	/// From a screen reader, with the number of the control.
	pub fn grid_pressed(&mut self, control: usize) {
		let open = self.grid.as_ref();
		if let Some(slot) = open.and_then(|o| o.slots.get(control).copied()) {
			self.use_icon(slot, Click::Enter);
		}
	}

	pub fn grid_moved(&mut self, window: HWND, x: i32, y: i32) {
		if self.drag() {
			return;
		}
		let hover = self.in_grid(x, y).map(|(at, _)| at);
		if let Some(open) = &mut self.grid
			&& open.hover != hover
		{
			if open.hover.is_none() {
				track(window);
			}
			open.hover = hover;
			self.draw_grid();
			self.label_hovered();
		}
	}

	pub fn grid_left(&mut self) {
		if let Some(open) = &mut self.grid
			&& open.hover.take().is_some()
		{
			self.draw_grid();
			self.label_hovered();
		}
	}

	pub fn grid_down(&mut self, window: HWND, x: i32, y: i32) {
		if let Some((_, slot)) = self.in_grid(x, y) {
			self.hold(window, slot);
		}
	}

	/// The mouse button went down on an icon.
	pub(super) fn hold(&mut self, window: HWND, slot: u32) {
		self.held = Some(Held {
			slot,
			from: cursor(),
			dragged: None,
			to: None,
			opened: false,
			cancelled: false,
		});
		// SAFETY: our own window. It hears about the mouse everywhere now.
		unsafe { SetCapture(window) };
	}

	/// The icon that is being dragged.
	pub(super) fn dragged(&self) -> Option<u32> {
		let held = self.held.as_ref()?;
		held.dragged.as_ref().map(|_| held.slot)
	}

	/// Where a line shows where it would go.
	pub(super) fn drop_gap(&self, monitor: isize) -> Option<f32> {
		match self.held.as_ref()?.to? {
			Side::Bar(id, _, x) if id == monitor => Some(x),
			_ => None,
		}
	}

	/// The mouse moved. Returns whether an icon goes with it.
	pub(super) fn drag(&mut self) -> bool {
		let (x, y) = cursor();
		let to = self.side(x, y);
		let Some(held) = &mut self.held else {
			return false;
		};
		if held.cancelled {
			return true;
		}
		let away = (x - held.from.0).abs().max((y - held.from.1).abs());
		let near = self.bars.iter().find(|(_, bar)| bar.covers(held.from));
		let Some((monitor, scale)) = near.map(|(id, bar)| (*id, bar.scale)) else {
			return false;
		};
		let starts = held.dragged.is_none();
		if starts {
			if (away as f32) < DRAG * scale {
				return false;
			}
			held.dragged = quiet_panel("memphis-dragged", "Dragged icon", Some(on_bar_message));
		}
		let changed = held.to != to;
		held.to = to;
		let Some(panel) = &mut held.dragged else {
			return false;
		};
		let size = grid::DRAGGED;
		let half = (size.w * scale / 2.0) as i32;
		if let Some(view) = views(&self.tray, &self.looks, &[held.slot], None).first() {
			let _ = panel.show_at((x - half, y - half), size, scale, |canvas| {
				let cell = memphis_ui::Rect {
					x: 0.0,
					y: 0.0,
					w: size.w,
					h: size.h,
				};
				let theme = theme();
				let colors = grid::Colors {
					text: theme.text,
					outline: theme.outline,
					dot: theme.bar().active,
					behind: theme.card,
				};
				grid::draw_icon(canvas, cell, scale, view, colors);
			});
		}
		if starts {
			held.opened = self.grid.is_none();
			self.show_label(None);
			match self.grid {
				None => self.open_grid(monitor),
				Some(_) => self.draw_all(),
			}
		} else if changed {
			self.draw_all();
		}
		true
	}

	/// What is below the mouse.
	fn side(&self, x: i32, y: i32) -> Option<Side> {
		if let Some(open) = &self.grid {
			let mut at = RECT::default();
			// SAFETY: `at` is a local.
			let _ = unsafe { GetWindowRect(open.panel.window(), &mut at) };
			if (at.left..at.right).contains(&x) && (at.top..at.bottom).contains(&y) {
				return Some(Side::Grid);
			}
		}
		let (id, bar) = (self.bars.iter()).find(|(_, bar)| bar.covers((x, y)) && bar.is_at(y))?;
		let (at, middle) = bar::gap(&bar.places, (x - bar.left()) as f32 / bar.scale)?;
		Some(Side::Bar(*id, at, middle))
	}

	/// The mouse button went up. Returns whether it was for an icon.
	pub(super) fn release(&mut self) -> bool {
		self.drag();
		let Some(held) = self.held.take() else {
			return false;
		};
		// SAFETY: always works.
		let _ = unsafe { ReleaseCapture() };
		if held.cancelled {
			forget_keys();
			return true;
		}
		if held.dragged.is_none() {
			self.click_icon(held.slot, Click::Left, cursor());
			return true;
		}
		if let (Some(icon), Some(to)) = (self.tray.get(held.slot), held.to) {
			let program = icon.program.clone();
			match to {
				Side::Bar(_, at, _) => {
					let (shown, _) = self.tray.split(&self.kept);
					let next = shown.get(at).and_then(|slot| self.tray.get(*slot));
					(self.kept).put_before(&program, next.map(|i| i.program.as_str()));
				}
				Side::Grid => self.kept.remove(&program),
			}
			save_kept(&self.kept);
		}
		self.stop_dragging(&held);
		true
	}

	/// Letting go of the button afterwards does nothing.
	fn cancel_drag(&mut self) {
		if let Some(mut held) = self.held.take_if(|held| held.dragged.is_some()) {
			self.stop_dragging(&held);
			(held.to, held.cancelled) = (None, true);
			if let Some(panel) = held.dragged.take() {
				// SAFETY: our own window.
				let _ = unsafe { DestroyWindow(panel.window()) };
			}
			self.held = Some(held);
		}
	}

	/// Something else needs the mouse.
	pub fn let_go(&mut self) {
		if let Some(held) = self.held.take()
			&& held.dragged.is_some()
		{
			// SAFETY: always works.
			let _ = unsafe { ReleaseCapture() };
			self.stop_dragging(&held);
		}
	}

	fn stop_dragging(&mut self, held: &Held) {
		forget_keys();
		if held.opened {
			self.drop_grid();
		}
		self.draw_all();
	}

	pub fn grid_clicked(&mut self, x: i32, y: i32, click: Click) {
		// Only if the button went down on it too.
		if click == Click::Left {
			self.release();
			return;
		}
		if let Some((_, slot)) = self.in_grid(x, y) {
			self.click_icon(slot, click, cursor());
		}
	}

	/// Of an icon in the open grid or on a bar: slot, middle, top and height in
	/// pixels, and its monitor.
	fn place_of(&self, slot: u32) -> Option<Spot> {
		let in_grid = self.grid.as_ref().and_then(|open| {
			let cell = open.grid.cell(open.slots.iter().position(|s| *s == slot)?);
			let middle = open.at.0 as f32 + (cell.x + cell.w / 2.0) * open.scale;
			let top = open.at.1 as f32 + cell.y * open.scale;
			Some((slot, middle, top, cell.h * open.scale, open.monitor))
		});
		in_grid.or_else(|| self.bars.iter().find_map(|(id, bar)| bar.spot(*id, slot)))
	}

	/// For whatever the mouse or the keyboard is on.
	pub(super) fn label_hovered(&mut self) {
		let in_grid = self.grid.as_ref().and_then(|open| {
			let slot = *open.slots.get(open.hover.or(open.focus)?)?;
			self.place_of(slot).map(|spot| (spot, open.at.1))
		});
		let on_bar = || {
			self.bars.iter().find_map(|(id, bar)| {
				let kept = |target| match target {
					Some(Target::Kept(at)) => bar.kept.get(at).copied(),
					_ => None,
				};
				let slot = kept(bar.hover).or_else(|| kept(bar.focus))?;
				bar.spot(*id, slot).map(|spot| (spot, bar.top))
			})
		};
		let about = in_grid.or_else(on_bar);
		self.show_label(
			about.map(|((slot, middle, .., monitor), top)| (slot, middle, top, monitor)),
		);
	}

	/// About the icon in a slot, above `bottom` and around `middle`, on a
	/// monitor.
	fn show_label(&mut self, about: Option<(u32, f32, i32, isize)>) {
		let text = about.and_then(|(slot, ..)| {
			let (icon, look) = (self.tray.get(slot)?, self.looks.get(&slot)?);
			Some(look.label(&icon.tip))
		});
		let (Some((slot, middle, bottom, monitor)), Some((name, rest))) = (about, text) else {
			if let Some((panel, shown)) = &mut self.label
				&& shown.take().is_some()
			{
				panel.hide();
			}
			return;
		};
		if self.label.is_none() {
			self.label = quiet_panel("memphis-label", "Tray label", Some(on_bar_message))
				.map(|panel| (panel, None));
		}
		let (Some((panel, shown)), Some(bar)) = (&mut self.label, self.bars.get(&monitor)) else {
			return;
		};
		let most = bar.bounds.w as f32 / bar.scale - 2.0 * grid::MARGIN;
		let _ = panel.prepare();
		let width = panel.measure(|canvas| grid::label_width(canvas, &name, &rest));
		let size = Size {
			w: width.unwrap_or(most).min(most),
			h: grid::LABEL_HEIGHT,
		};
		let place = (
			inside(middle, size.w * bar.scale, bar.bounds, bar.scale),
			bottom - ((size.h + grid::GAP) * bar.scale) as i32,
		);
		*shown = Some(slot);
		let _ = panel.show_at(place, size, bar.scale, |canvas| {
			grid::draw_label(canvas, &theme(), size.w, &name, &rest);
		});
	}
}

/// The left end of something this wide, in pixels, that has to stay on its
/// monitor.
fn inside(middle: f32, width: f32, bounds: Rect, scale: f32) -> i32 {
	let margin = grid::MARGIN * scale;
	let least = bounds.x as f32 + margin;
	let most = bounds.right() as f32 - margin - width;
	(middle - width / 2.0).min(most).max(least).round() as i32
}

/// `%APPDATA%\memphis`.
fn folder() -> PathBuf {
	PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("memphis")
}

pub(super) fn read_kept() -> Kept {
	let text = fs::read(folder().join("tray")).unwrap_or_default();
	Kept::parse(&String::from_utf8_lossy(&text))
}

fn save_kept(kept: &Kept) {
	let _ = fs::create_dir_all(folder());
	// Never half a file, whatever happens.
	let new = folder().join("tray.new");
	let _ = fs::write(&new, kept.text()).and_then(|()| fs::rename(&new, folder().join("tray")));
}

/// Whatever was pressed until now doesn't count.
fn forget_keys() {
	pressed_elsewhere(|_| false);
	escape_pressed();
}

fn escape_pressed() -> bool {
	// SAFETY: always works.
	unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) != 0 }
}

/// Whether a mouse button went down since the last call, outside of `ours`.
fn pressed_elsewhere(ours: impl Fn(HWND) -> bool) -> bool {
	let (x, y) = cursor();
	// SAFETY: always works.
	unsafe {
		// All of them, each call also resets it.
		let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
			.map(|button| GetAsyncKeyState(button.0.into()) != 0);
		pressed.contains(&true) && !ours(WindowFromPoint(POINT { x, y }))
	}
}
