//! The tray: icons of apps, the grid they are in, and the label above it.

use super::*;

/// How often to look for clicks elsewhere, only while the grid is open.
const GRID_MS: u32 = 50;

/// The grid of tray icons. Only there while it is open.
pub(super) struct Open {
	pub(super) panel: Panel,
	pub(super) monitor: isize,
	grid: Grid,
	slots: Vec<u32>,
	hover: Option<usize>,
	/// Of the panel, in pixels.
	at: (i32, i32),
	scale: f32,
	/// The window in front when it opened.
	front: HWND,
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
		let any = self.tray.icons().next().is_some();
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
		let on_bar = self.bars.values().any(|bar| bar.kept.contains(&slot));
		if on_bar || any != self.tray.icons().next().is_some() {
			self.draw_all();
		} else if self.grid.is_some() {
			self.draw_grid();
		}
		if self.label.as_ref().is_some_and(|(_, s)| *s == Some(slot)) {
			self.label_hovered();
		}
		true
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

	/// Slots of the icons on the bar, and in the grid.
	pub(super) fn sides(&self) -> (Vec<u32>, Vec<u32>) {
		(
			Vec::new(),
			self.tray.icons().map(|icon| icon.slot).collect(),
		)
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
	}

	pub(super) fn toggle_grid(&mut self, monitor: isize) {
		let open = self.grid.as_ref().map(|open| open.monitor);
		self.close_grid();
		if open == Some(monitor) {
			return;
		}
		let Some(panel) = quiet_panel("memphis-tray", "Tray icons", Some(on_grid_message)) else {
			return;
		};
		pressed_elsewhere(|_| false);
		self.grid = Some(Open {
			panel,
			monitor,
			grid: Grid::of(0),
			slots: Vec::new(),
			hover: None,
			at: (0, 0),
			scale: 1.0,
			// SAFETY: always works.
			front: unsafe { GetForegroundWindow() },
		});
		// SAFETY: a timer on our own window.
		unsafe { SetTimer(Some(self.window), GRID_TIMER, GRID_MS, None) };
		self.draw_all();
	}

	/// Also shows it on the bar.
	fn close_grid(&mut self) {
		let monitor = self.grid.as_ref().map(|open| open.monitor);
		self.drop_grid();
		if let Some(at) = (self.state.screens.iter()).position(|s| Some(s.id) == monitor) {
			self.draw(at);
		}
	}

	pub(super) fn drop_grid(&mut self) {
		if self.grid.take().is_some() {
			// SAFETY: our own window and timer.
			let _ = unsafe { KillTimer(Some(self.window), GRID_TIMER) };
			self.show_label(None);
		}
	}

	/// Closes the grid after a click elsewhere, or when another window comes
	/// to the front.
	pub fn watch_grid(&mut self) {
		if self.forget_closed() {
			self.draw_all();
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
		let other = !front.is_invalid() && front != open.front;
		if pressed_elsewhere(ours) || other {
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
			self.drop_grid();
			return;
		};
		let scale = bar.scale;
		open.slots.clone_from(&bar.others);
		open.grid = Grid::of(open.slots.len());
		open.scale = scale;
		open.hover = open.hover.filter(|at| *at < open.slots.len());
		let (w, h) = open.grid.size();
		let middle = bar.left() as f32 + (arrow.x + arrow.w / 2.0) * scale;
		open.at = (
			inside(middle, w * scale, bar.bounds, scale),
			bar.top - ((h + grid::GAP) * scale) as i32,
		);
		let icons = views(&self.looks, &open.slots);
		let _ = open
			.panel
			.show_at(open.at, grid::size(&open.grid), scale, |canvas| {
				grid::draw(canvas, &theme(), scale, &open.grid, &icons, open.hover);
			});
		// SAFETY: a timer on our own window. Setting it again starts it over.
		unsafe { SetTimer(Some(self.window), REST_TIMER, REST_AFTER_MS, None) };
	}

	/// The icon there, and its slot.
	fn in_grid(&self, x: i32, y: i32) -> Option<(usize, u32)> {
		let open = self.grid.as_ref()?;
		let at = (open.grid).at(x as f32 / open.scale, y as f32 / open.scale)?;
		Some((at, *open.slots.get(at)?))
	}

	pub fn grid_moved(&mut self, window: HWND, x: i32, y: i32) {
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

	pub fn grid_clicked(&mut self, x: i32, y: i32, click: Click) {
		if let Some((_, slot)) = self.in_grid(x, y) {
			self.click_icon(slot, click, cursor());
		}
	}

	/// For whatever the mouse is on.
	pub(super) fn label_hovered(&mut self) {
		let in_grid = self.grid.as_ref().and_then(|open| {
			let at = open.hover?;
			let cell = open.grid.cell(at);
			let middle = open.at.0 as f32 + (cell.x + cell.w / 2.0) * open.scale;
			Some((open.slots[at], middle, open.at.1, open.monitor))
		});
		let on_bar = || {
			self.bars.iter().find_map(|(id, bar)| {
				let Some(Target::Kept(at)) = bar.hover else {
					return None;
				};
				let place = bar.places.iter().find(|p| p.target == Target::Kept(at))?;
				let middle = bar.left() as f32 + (place.x + place.w / 2.0) * bar.scale;
				Some((*bar.kept.get(at)?, middle, bar.top, *id))
			})
		};
		let about = in_grid.or_else(on_bar);
		self.show_label(about);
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
