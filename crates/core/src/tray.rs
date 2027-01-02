//! Tray icons: what apps send about them, which ones there are, and what a
//! click sends back. Windows has no documentation for the format, so nothing
//! in it is trusted.

use crate::geometry::WindowId;

const SIGNATURE: u32 = 0x3475_3423;
/// Where the icon's data starts, after the signature and the request.
const DATA: usize = 8;
/// Of the data, as its first field says too.
const SIZE: usize = 956;

/// What tells icons apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconId {
	pub window: WindowId,
	pub number: u32,
	pub guid: Option<[u8; 16]>,
}

impl IconId {
	/// A guid stays the same when the app gets a new window.
	fn is(&self, other: &Self) -> bool {
		match (self.guid, other.guid) {
			(Some(a), Some(b)) => a == b,
			(None, None) => self.window == other.window && self.number == other.number,
			_ => false,
		}
	}
}

/// None stands for what stays as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
	pub id: IconId,
	/// The message the app wants to hear about clicks with.
	pub callback: Option<u32>,
	pub picture: Option<WindowId>,
	pub tip: Option<String>,
	pub hidden: Option<bool>,
	/// It comes with a notification.
	pub notice: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
	Add(Change),
	Modify(Change),
	Remove(IconId),
	/// Which format the app wants clicks in.
	Version(IconId, u32),
}

impl Request {
	/// From what an app's `Shell_NotifyIcon` sends to the taskbar.
	pub fn read(data: &[u8]) -> Option<Self> {
		const CALLBACK: u32 = 1;
		const PICTURE: u32 = 2;
		const TIP: u32 = 4;
		const STATE: u32 = 8;
		const NOTICE: u32 = 0x10;
		const GUID: u32 = 0x20;
		const HIDDEN: u32 = 1;

		if data.len() < DATA + SIZE || number(data, 0) != SIGNATURE {
			return None;
		}
		let (request, data) = (number(data, 4), &data[DATA..]);
		if (number(data, 0) as usize) < SIZE {
			return None;
		}
		let flags = number(data, 12);
		let has = |flag| flags & flag != 0;
		let id = IconId {
			window: handle(data, 4),
			number: number(data, 8),
			guid: has(GUID).then(|| data[936..952].try_into().ok()).flatten(),
		};
		let change = || Change {
			id,
			callback: has(CALLBACK).then(|| number(data, 16)),
			picture: has(PICTURE).then(|| handle(data, 20)),
			tip: has(TIP).then(|| text(&data[24..280])),
			hidden: (has(STATE) && number(data, 284) & HIDDEN != 0)
				.then(|| number(data, 280) & HIDDEN != 0),
			notice: has(NOTICE) && !text(&data[288..800]).is_empty(),
		};
		match request {
			0 => Some(Self::Add(change())),
			1 => Some(Self::Modify(change())),
			2 => Some(Self::Remove(id)),
			4 => Some(Self::Version(id, number(data, 800))),
			_ => None,
		}
	}
}

fn number(data: &[u8], at: usize) -> u32 {
	u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// They are sent as 32 bits, which is all that counts.
fn handle(data: &[u8], at: usize) -> WindowId {
	number(data, at).cast_signed() as WindowId
}

/// In one line.
fn text(data: &[u8]) -> String {
	let units: Vec<u16> = (data.as_chunks().0.iter())
		.map(|unit| u16::from_le_bytes(*unit))
		.take_while(|unit| *unit != 0)
		.collect();
	let text = String::from_utf16_lossy(&units);
	text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
	/// Stays the same as long as the icon exists.
	pub slot: u32,
	pub id: IconId,
	/// File name of the program, like `Discord.exe`.
	pub program: String,
	/// 0 if the app doesn't want to hear about clicks.
	pub callback: u32,
	pub version: u32,
	pub tip: String,
	pub hidden: bool,
	/// A notification came since anyone looked.
	pub dot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
	Refused,
	Changed(u32),
	Removed(u32),
}

/// In the order they came.
#[derive(Default)]
pub struct Tray {
	icons: Vec<Icon>,
	last: u32,
}

impl Tray {
	/// `program` is the one the icon's window belongs to.
	pub fn apply(&mut self, request: Request, program: &str) -> Applied {
		let id = match &request {
			Request::Add(change) | Request::Modify(change) => change.id,
			Request::Remove(id) | Request::Version(id, _) => *id,
		};
		let at = self.icons.iter().position(|icon| icon.id.is(&id));
		let icon = match (&request, at) {
			(Request::Add(_), None) => {
				self.last += 1;
				self.icons.push(Icon {
					slot: self.last,
					id,
					program: program.into(),
					callback: 0,
					version: 0,
					tip: String::new(),
					hidden: false,
					dot: false,
				});
				self.icons.last_mut().expect("just added")
			}
			(Request::Add(_), Some(_)) | (_, None) => return Applied::Refused,
			(Request::Remove(_), Some(at)) => return Applied::Removed(self.icons.remove(at).slot),
			(_, Some(at)) => &mut self.icons[at],
		};
		match request {
			Request::Version(_, version) => icon.version = version,
			Request::Add(change) | Request::Modify(change) => {
				// With a guid, apps may leave out the rest.
				if id.window != 0 {
					icon.id = id;
				}
				icon.callback = change.callback.unwrap_or(icon.callback);
				icon.tip = change.tip.unwrap_or_else(|| std::mem::take(&mut icon.tip));
				icon.hidden = change.hidden.unwrap_or(icon.hidden);
				icon.dot |= change.notice;
			}
			Request::Remove(_) => (),
		}
		Applied::Changed(icon.slot)
	}

	/// Without hidden ones.
	pub fn icons(&self) -> impl Iterator<Item = &Icon> {
		self.icons.iter().filter(|icon| !icon.hidden)
	}

	pub fn get(&self, slot: u32) -> Option<&Icon> {
		self.icons.iter().find(|i| i.slot == slot)
	}

	/// Slots on the bar in the order of `kept`, and those in the grid.
	pub fn split(&self, kept: &Kept) -> (Vec<u32>, Vec<u32>) {
		let of = |program: &String| {
			let program = program.clone();
			(self.icons())
				.filter(move |icon| same(&icon.program, &program))
				.map(|icon| icon.slot)
		};
		let bar = kept.0.iter().flat_map(of).collect();
		let others = self.icons().filter(|icon| !kept.contains(&icon.program));
		(bar, others.map(|icon| icon.slot).collect())
	}

	/// Forgets icons whose window is gone, and returns their slots.
	pub fn retain(&mut self, exists: impl Fn(WindowId) -> bool) -> Vec<u32> {
		let gone = self.icons.extract_if(.., |icon| !exists(icon.id.window));
		gone.map(|icon| icon.slot).collect()
	}

	/// Removes the dot.
	pub fn seen(&mut self, slot: u32) {
		if let Some(icon) = self.icons.iter_mut().find(|icon| icon.slot == slot) {
			icon.dot = false;
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
	Left,
	Right,
	Middle,
	Double,
	/// With the keyboard.
	Enter,
	/// The menu key.
	Menu,
}

/// What to post to the app: message, wparam and lparam. `at` is the place on
/// the desktop.
pub fn messages(icon: &Icon, click: Click, at: (i32, i32)) -> Vec<(u32, usize, isize)> {
	const LEFT: [u16; 2] = [0x201, 0x202];
	const RIGHT: [u16; 2] = [0x204, 0x205];
	const SELECT: u16 = 0x400;
	const KEY_SELECT: u16 = 0x401;
	const MENU: u16 = 0x7b;

	if icon.callback == 0 {
		return Vec::new();
	}
	let newer = icon.version >= 3;
	let (events, last): (&[u16], _) = match click {
		Click::Left => (&LEFT, newer.then_some(SELECT)),
		Click::Right => (&RIGHT, newer.then_some(MENU)),
		Click::Middle => (&[0x207, 0x208], None),
		Click::Double => (&[0x203, 0x202], None),
		Click::Enter if newer => (&[KEY_SELECT], None),
		Click::Enter => (&LEFT, None),
		Click::Menu if newer => (&[MENU], None),
		Click::Menu => (&RIGHT, None),
	};
	let number = icon.id.number;
	let place = at.0 as u16 as usize | (at.1 as u16 as usize) << 16;
	(events.iter().copied().chain(last))
		.map(|event| match icon.version {
			0..=3 => (icon.callback, number as usize, event as isize),
			_ => {
				let both = u32::from(event) | number << 16;
				(icon.callback, place, both as isize)
			}
		})
		.collect()
}

/// The name, and the rest if there is any. Many apps start their text with
/// their name.
pub fn label(name: &str, tip: &str) -> (String, String) {
	let mut rest = tip.chars();
	let starts = name
		.chars()
		.all(|a| (rest.next()).is_some_and(|b| a.to_lowercase().eq(b.to_lowercase())));
	let after = rest.as_str();
	let rest = match starts && !after.starts_with(char::is_alphanumeric) {
		true => after.trim_start_matches([' ', '-', '–', '—', ':', '|', ',']),
		false => tip,
	};
	(name.into(), rest.into())
}

/// A part of the grid, in pixels at 100% scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
	pub x: f32,
	pub y: f32,
	pub w: f32,
	pub h: f32,
}

/// Where the icons that aren't on the bar are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
	pub columns: usize,
	pub rows: usize,
	icons: usize,
}

impl Grid {
	const CELL: f32 = 36.0;
	const STEP: f32 = 38.0;
	const AROUND: f32 = 6.0;
	/// From here on it gets a fourth column.
	const MANY: usize = 16;

	pub fn of(icons: usize) -> Self {
		let most = if icons < Self::MANY { 3 } else { 4 };
		let columns = icons.clamp(1, most);
		Self {
			columns,
			rows: icons.div_ceil(columns).max(1),
			icons,
		}
	}

	pub fn size(&self) -> (f32, f32) {
		let long = |cells: usize| {
			cells as f32 * Self::STEP - (Self::STEP - Self::CELL) + 2.0 * Self::AROUND
		};
		(long(self.columns), long(self.rows))
	}

	pub fn cell(&self, at: usize) -> Cell {
		let place = |n: usize| Self::AROUND + n as f32 * Self::STEP;
		Cell {
			x: place(at % self.columns),
			y: place(at / self.columns),
			w: Self::CELL,
			h: Self::CELL,
		}
	}

	/// Where an arrow key goes from here, as columns and rows. Stops at the
	/// edges.
	pub fn step(&self, from: usize, (x, y): (i32, i32)) -> usize {
		// It can have gone in the meantime.
		let from = from.min(self.icons.saturating_sub(1));
		let move_by = |at: usize, by: i32, most: usize| {
			(at.checked_add_signed(by as isize)).filter(|to| *to < most)
		};
		let column = move_by(from % self.columns, x, self.columns);
		let row = move_by(from / self.columns, y, self.rows);
		let to = column.zip(row).map(|(c, r)| r * self.columns + c);
		to.filter(|to| *to < self.icons).unwrap_or(from)
	}

	/// Which icon is there.
	pub fn at(&self, x: f32, y: f32) -> Option<usize> {
		(0..self.icons).find(|at| {
			let cell = self.cell(*at);
			(cell.x..cell.x + cell.w).contains(&x) && (cell.y..cell.y + cell.h).contains(&y)
		})
	}
}

/// Turns the two pictures of an icon into one, with colors multiplied by how
/// visible they are. Old icons only say in the mask what is see-through.
pub fn cut_out(pixels: &mut [u8], mask: &[u8]) {
	let (pixels, _) = pixels.as_chunks_mut::<4>();
	if pixels.iter().all(|p| p[3] == 0) {
		for (pixel, mask) in pixels.iter_mut().zip(mask.as_chunks::<4>().0) {
			pixel[3] = if mask[0] == 0 { 255 } else { 0 };
		}
	}
	for [b, g, r, a] in pixels {
		for color in [b, g, r] {
			*color = (u16::from(*color) * u16::from(*a) / 255) as u8;
		}
	}
}

/// Programs whose icons stay on the bar, by file name and from the left. Paths
/// would change when some apps update.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept(Vec<String>);

impl Kept {
	/// More would never fit on a bar.
	const MOST: usize = 50;

	/// One program per line. Skips what makes no sense.
	pub fn parse(text: &str) -> Self {
		let mut kept = Self::default();
		for program in text.lines().map(str::trim) {
			if !kept.contains(program) {
				kept.put(program, usize::MAX);
			}
		}
		kept
	}

	pub fn text(&self) -> String {
		self.0
			.iter()
			.map(|program| format!("{program}\n"))
			.collect()
	}

	pub fn contains(&self, program: &str) -> bool {
		self.find(program).is_some()
	}

	fn find(&self, program: &str) -> Option<usize> {
		self.0.iter().position(|p| same(p, program))
	}

	/// Keeps it, or moves it there.
	pub fn put(&mut self, program: &str, at: usize) {
		let wrong = |c: char| c.is_control() || c == '\\' || c == '/';
		if program.is_empty() || program.contains(wrong) {
			return;
		}
		self.remove(program);
		if self.0.len() < Self::MOST {
			self.0.insert(at.min(self.0.len()), program.into());
		}
	}

	/// The same, to the left of another one. Without that it goes last.
	pub fn put_before(&mut self, program: &str, next: Option<&str>) {
		if next.is_some_and(|next| same(next, program)) && self.contains(program) {
			return;
		}
		let mut others = self.clone();
		others.remove(program);
		self.put(
			program,
			next.and_then(|n| others.find(n)).unwrap_or(usize::MAX),
		);
	}

	pub fn remove(&mut self, program: &str) {
		self.0.retain(|p| !same(p, program));
	}
}

/// Windows doesn't care about the case of file names.
fn same(a: &str, b: &str) -> bool {
	a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn put(data: &mut [u8], at: usize, value: u32) {
		data[at..at + 4].copy_from_slice(&value.to_le_bytes());
	}

	fn write(data: &mut [u8], at: usize, text: &str) {
		for (i, unit) in text.encode_utf16().enumerate() {
			data[at + 2 * i..at + 2 * i + 2].copy_from_slice(&unit.to_le_bytes());
		}
	}

	/// As long as what Windows 11 sends.
	fn message(request: u32, flags: u32) -> Vec<u8> {
		let mut data = vec![0; 1484];
		put(&mut data, 0, SIGNATURE);
		put(&mut data, 4, request);
		for (at, value) in [
			(0, 956),
			(4, 0x1234),
			(8, 7),
			(12, flags),
			(16, 0x800),
			(20, 0x55),
		] {
			put(&mut data, DATA + at, value);
		}
		write(&mut data, DATA + 24, "hello tray");
		data
	}

	fn change(data: &[u8]) -> Change {
		match Request::read(data) {
			Some(Request::Add(change) | Request::Modify(change)) => change,
			other => panic!("expected a change, got {other:?}"),
		}
	}

	#[test]
	fn reads_what_windows_sends() {
		assert!(matches!(
			Request::read(&message(0, 7)),
			Some(Request::Add(_))
		));
		assert!(matches!(
			Request::read(&message(1, 7)),
			Some(Request::Modify(_))
		));
		let c = change(&message(0, 7));
		assert_eq!((c.id.window, c.id.number, c.id.guid), (0x1234, 7, None));
		assert_eq!((c.callback, c.picture), (Some(0x800), Some(0x55)));
		assert_eq!(c.tip.as_deref(), Some("hello tray"));
		assert!(!c.notice && c.hidden.is_none());
	}

	#[test]
	fn reads_removing_and_the_version() {
		let id = IconId {
			window: 0x1234,
			number: 7,
			guid: None,
		};
		assert_eq!(Request::read(&message(2, 0)), Some(Request::Remove(id)));
		let mut data = message(4, 0);
		put(&mut data, DATA + 800, 4);
		assert_eq!(Request::read(&data), Some(Request::Version(id, 4)));
	}

	#[test]
	fn refuses_what_makes_no_sense() {
		let good = message(0, 7);
		for length in [0, 4, 8, 963] {
			assert!(Request::read(&good[..length]).is_none(), "{length} bytes");
		}
		assert!(Request::read(&good[..964]).is_some());
		let mut other = good.clone();
		other[0] ^= 1;
		assert!(Request::read(&other).is_none());
		let mut small = good;
		put(&mut small, DATA, 955);
		assert!(Request::read(&small).is_none());
		assert!(Request::read(&message(9, 7)).is_none());
	}

	#[test]
	fn only_takes_what_the_flags_say() {
		let c = change(&message(1, 0));
		assert_eq!((c.callback, c.picture, c.tip), (None, None, None));
		assert_eq!((c.hidden, c.notice, c.id.guid), (None, false, None));
	}

	#[test]
	fn a_text_without_an_end_stops_at_its_field() {
		let mut data = message(0, 4);
		write(&mut data, DATA + 24, &"a".repeat(128));
		put(&mut data, DATA + 280, u32::MAX);
		assert_eq!(change(&data).tip, Some("a".repeat(128)));
	}

	#[test]
	fn line_breaks_become_spaces() {
		let mut data = message(0, 4);
		write(&mut data, DATA + 24, "a\r\nb\n\nc\t\0");
		assert_eq!(change(&data).tip.as_deref(), Some("a b c"));
	}

	#[test]
	fn an_empty_notification_is_none() {
		let mut data = message(1, 0x10);
		assert!(!change(&data).notice);
		write(&mut data, DATA + 288, "a message");
		assert!(change(&data).notice);
	}

	#[test]
	fn hidden_counts_only_with_the_mask() {
		let mut data = message(1, 8);
		put(&mut data, DATA + 280, 1);
		assert_eq!(change(&data).hidden, None);
		put(&mut data, DATA + 284, 1);
		assert_eq!(change(&data).hidden, Some(true));
		put(&mut data, DATA + 280, 2);
		assert_eq!(change(&data).hidden, Some(false));
	}

	#[test]
	fn handles_keep_their_sign_and_guids_are_read() {
		let mut data = message(0, 0x22);
		put(&mut data, DATA + 4, 0xffff_fff0);
		data[DATA + 936..DATA + 952].copy_from_slice(&[9; 16]);
		let c = change(&data);
		assert_eq!((c.id.window, c.id.guid), (-16, Some([9; 16])));
	}

	fn id(window: WindowId, number: u32) -> IconId {
		IconId {
			window,
			number,
			guid: None,
		}
	}

	fn plain(id: IconId) -> Change {
		Change {
			id,
			callback: Some(0x800),
			picture: None,
			tip: Some("tip".into()),
			hidden: None,
			notice: false,
		}
	}

	fn slot(applied: Applied) -> u32 {
		match applied {
			Applied::Changed(slot) => slot,
			other => panic!("expected a change, got {other:?}"),
		}
	}

	#[test]
	fn an_icon_sent_twice_is_refused_and_stays_one() {
		let mut tray = Tray::default();
		let add = || Request::Add(plain(id(1, 7)));
		slot(tray.apply(add(), "a.exe"));
		assert_eq!(tray.apply(add(), "a.exe"), Applied::Refused);
		assert_eq!(tray.icons().count(), 1);
		slot(tray.apply(Request::Add(plain(id(1, 8))), "a.exe"));
		slot(tray.apply(Request::Add(plain(id(2, 7))), "b.exe"));
		assert_eq!(tray.icons().count(), 3);
	}

	#[test]
	fn a_change_keeps_what_it_leaves_out() {
		let mut tray = Tray::default();
		let at = slot(tray.apply(Request::Add(plain(id(1, 7))), "a.exe"));
		let mut change = plain(id(1, 7));
		(change.callback, change.tip) = (None, Some("new".into()));
		assert_eq!(slot(tray.apply(Request::Modify(change), "a.exe")), at);
		let icon = tray.get(at).unwrap();
		assert_eq!((icon.callback, icon.tip.as_str()), (0x800, "new"));
		slot(tray.apply(Request::Version(id(1, 7), 4), "a.exe"));
		assert_eq!(tray.get(at).unwrap().version, 4);
	}

	#[test]
	fn unknown_icons_are_refused() {
		let mut tray = Tray::default();
		for request in [
			Request::Modify(plain(id(1, 7))),
			Request::Remove(id(1, 7)),
			Request::Version(id(1, 7), 4),
		] {
			assert_eq!(tray.apply(request, "a.exe"), Applied::Refused);
		}
		assert_eq!(tray.icons().count(), 0);
	}

	#[test]
	fn slots_are_never_used_again() {
		let mut tray = Tray::default();
		let first = slot(tray.apply(Request::Add(plain(id(1, 7))), "a.exe"));
		assert_eq!(
			tray.apply(Request::Remove(id(1, 7)), "a.exe"),
			Applied::Removed(first)
		);
		assert!(tray.get(first).is_none());
		let second = slot(tray.apply(Request::Add(plain(id(1, 7))), "a.exe"));
		assert_ne!(first, second);
	}

	#[test]
	fn a_guid_wins_over_window_and_number() {
		let mut tray = Tray::default();
		let with = |window| IconId {
			guid: Some([1; 16]),
			..id(window, 7)
		};
		let at = slot(tray.apply(Request::Add(plain(with(1))), "a.exe"));
		assert_eq!(
			slot(tray.apply(Request::Modify(plain(with(2))), "a.exe")),
			at
		);
		assert_eq!(tray.get(at).unwrap().id.window, 2);
		assert_eq!(
			tray.apply(Request::Modify(plain(id(2, 7))), "a.exe"),
			Applied::Refused
		);
	}

	#[test]
	fn a_guid_alone_is_enough_to_change_an_icon() {
		let mut tray = Tray::default();
		let guid = Some([1; 16]);
		let whole = IconId { guid, ..id(1, 7) };
		let at = slot(tray.apply(Request::Add(plain(whole)), "a.exe"));
		let mut change = plain(IconId { guid, ..id(0, 0) });
		change.notice = true;
		assert_eq!(slot(tray.apply(Request::Modify(change), "")), at);
		assert_eq!(tray.get(at).unwrap().id, whole);
		assert!(tray.get(at).unwrap().dot);
		assert!(tray.retain(|window| window == 1).is_empty());
	}

	#[test]
	fn hidden_icons_are_left_out_until_shown() {
		let mut tray = Tray::default();
		let mut change = plain(id(1, 7));
		change.hidden = Some(true);
		slot(tray.apply(Request::Add(change.clone()), "a.exe"));
		assert_eq!(tray.icons().count(), 0);
		change.hidden = Some(false);
		slot(tray.apply(Request::Modify(change), "a.exe"));
		assert_eq!(tray.icons().count(), 1);
	}

	#[test]
	fn icons_of_closed_windows_go_away() {
		let mut tray = Tray::default();
		let gone = slot(tray.apply(Request::Add(plain(id(1, 7))), "a.exe"));
		let stays = slot(tray.apply(Request::Add(plain(id(2, 7))), "b.exe"));
		assert_eq!(tray.retain(|w| w == 2), [gone]);
		assert_eq!(tray.icons().map(|i| i.slot).collect::<Vec<_>>(), [stays]);
	}

	#[test]
	fn a_notice_sets_the_dot_until_seen() {
		let mut tray = Tray::default();
		let mut change = plain(id(1, 7));
		let at = slot(tray.apply(Request::Add(change.clone()), "a.exe"));
		assert!(!tray.get(at).unwrap().dot);
		change.notice = true;
		tray.apply(Request::Modify(change.clone()), "a.exe");
		change.notice = false;
		tray.apply(Request::Modify(change), "a.exe");
		assert!(tray.get(at).unwrap().dot);
		tray.seen(at);
		assert!(!tray.get(at).unwrap().dot);
	}

	fn icon(version: u32) -> Icon {
		Icon {
			slot: 1,
			id: id(1, 7),
			program: "a.exe".into(),
			callback: 0x800,
			version,
			tip: String::new(),
			hidden: false,
			dot: false,
		}
	}

	#[test]
	fn clicks_come_in_the_format_the_app_asked_for() {
		let at = (300, 200);
		let old = |event: isize| (0x800, 7, event);
		let place = 300 | 200 << 16;
		let new = |event: isize| (0x800, place, event | 7 << 16);
		for (version, click, sent) in [
			(0, Click::Left, vec![old(0x201), old(0x202)]),
			(0, Click::Right, vec![old(0x204), old(0x205)]),
			(0, Click::Enter, vec![old(0x201), old(0x202)]),
			(0, Click::Menu, vec![old(0x204), old(0x205)]),
			(3, Click::Left, vec![old(0x201), old(0x202), old(0x400)]),
			(3, Click::Right, vec![old(0x204), old(0x205), old(0x7b)]),
			(3, Click::Enter, vec![old(0x401)]),
			(4, Click::Left, vec![new(0x201), new(0x202), new(0x400)]),
			(4, Click::Right, vec![new(0x204), new(0x205), new(0x7b)]),
			(4, Click::Middle, vec![new(0x207), new(0x208)]),
			(4, Click::Double, vec![new(0x203), new(0x202)]),
			(4, Click::Enter, vec![new(0x401)]),
			(4, Click::Menu, vec![new(0x7b)]),
		] {
			assert_eq!(
				messages(&icon(version), click, at),
				sent,
				"{version} {click:?}"
			);
		}
	}

	#[test]
	fn clicks_left_of_the_main_monitor_keep_their_place() {
		let sent = messages(&icon(4), Click::Menu, (-5, 200));
		assert_eq!(sent[0].1, 0xfffb | 200 << 16);
	}

	#[test]
	fn without_a_callback_nothing_is_sent() {
		let mut silent = icon(4);
		silent.callback = 0;
		assert!(messages(&silent, Click::Left, (0, 0)).is_empty());
	}

	#[test]
	fn labels_say_the_name_once() {
		for (name, tip, rest) in [
			("Steam", "Steam", ""),
			("Steam", "", ""),
			("Steam", "Steam - 2 updates", "2 updates"),
			("Steam", "steam: 2 updates", "2 updates"),
			("Steam", "Steamworks", "Steamworks"),
			("Backup", "Last ran at 02:00", "Last ran at 02:00"),
			("Żuk", "żuk", ""),
		] {
			assert_eq!(label(name, tip), (name.to_string(), rest.to_string()));
		}
	}

	#[test]
	fn the_grid_gets_wider_with_many_icons() {
		let shape = |n| (Grid::of(n).columns, Grid::of(n).rows);
		for (icons, columns, rows) in [
			(0, 1, 1),
			(1, 1, 1),
			(2, 2, 1),
			(3, 3, 1),
			(4, 3, 2),
			(15, 3, 5),
			(16, 4, 4),
			(20, 4, 5),
		] {
			assert_eq!(shape(icons), (columns, rows), "{icons}");
		}
		assert_eq!(Grid::of(6).size(), (124.0, 86.0));
	}

	#[test]
	fn the_grid_finds_what_is_there() {
		let grid = Grid::of(5);
		for icon in 0..5 {
			let cell = grid.cell(icon);
			assert_eq!((cell.w, cell.h), (36.0, 36.0));
			assert_eq!(grid.at(cell.x + 18.0, cell.y + 18.0), Some(icon));
			assert_eq!(grid.at(cell.x + 37.0, cell.y + 18.0), None);
			assert_eq!(grid.at(cell.x + 18.0, cell.y + 37.0), None);
		}
		// Where a sixth one would be.
		let (right, bottom) = grid.size();
		assert_eq!(grid.at(right - 24.0, bottom - 24.0), None);
		assert_eq!(grid.at(-5.0, 10.0), None);
		assert_eq!(grid.at(3.0, 3.0), None);
	}

	#[test]
	fn old_icons_are_cut_out_with_the_mask() {
		let mut pixels = [1, 2, 3, 0, 4, 5, 6, 0];
		cut_out(&mut pixels, &[0, 0, 0, 0, 255, 255, 255, 0]);
		assert_eq!(pixels, [1, 2, 3, 255, 0, 0, 0, 0]);
	}

	#[test]
	fn newer_icons_say_themselves_how_visible_they_are() {
		let mut pixels = [200, 100, 50, 128, 255, 255, 255, 0];
		cut_out(&mut pixels, &[255; 8]);
		assert_eq!(pixels, [100, 50, 25, 128, 0, 0, 0, 0]);
	}

	fn kept(programs: &[&str]) -> Kept {
		let mut kept = Kept::default();
		for (at, program) in programs.iter().enumerate() {
			kept.put(program, at);
		}
		kept
	}

	#[test]
	fn kept_programs_survive_saving() {
		let mut all = kept(&["a.exe", "b.exe"]);
		all.put("a.exe", 1);
		assert_eq!(all.text(), "b.exe\na.exe\n");
		assert_eq!(Kept::parse(&all.text()), all);
		assert!(all.contains("A.EXE"));
		all.remove("B.exe");
		assert_eq!(all.text(), "a.exe\n");
	}

	#[test]
	fn broken_lines_are_skipped() {
		let text = "a.exe\r\n\n  \nC:\\b.exe\nc/d.exe\n\0.exe\nA.exe\n b.exe \n";
		assert_eq!(Kept::parse(text).text(), "a.exe\nb.exe\n");
		let many: String = (0..60).map(|n| format!("{n}.exe\n")).collect();
		assert_eq!(Kept::parse(&many).text().lines().count(), 50);
	}

	#[test]
	fn put_past_the_end_goes_last() {
		let mut all = kept(&["a.exe", "b.exe"]);
		all.put("c.exe", 99);
		all.put("", 0);
		assert_eq!(all.text(), "a.exe\nb.exe\nc.exe\n");
	}

	#[test]
	fn an_icon_lands_before_the_one_it_was_dropped_at() {
		for (moved, next, want) in [
			("a", Some("c"), "b a c"),
			("c", Some("a"), "c a b"),
			("a", None, "b c a"),
			("b", Some("b"), "a b c"),
			("d", Some("b"), "a d b c"),
			("d", Some("gone"), "a b c d"),
		] {
			let mut all = kept(&["a", "b", "c"]);
			all.put_before(moved, next);
			let got: Vec<_> = all.0.iter().map(String::as_str).collect();
			assert_eq!(got.join(" "), want, "{moved} before {next:?}");
		}
	}

	#[test]
	fn two_icons_of_one_program_stay_together() {
		let mut tray = Tray::default();
		let add = |tray: &mut Tray, number, program| {
			slot(tray.apply(Request::Add(plain(id(1, number))), program))
		};
		let first = add(&mut tray, 1, "a.exe");
		let other = add(&mut tray, 2, "b.exe");
		let second = add(&mut tray, 3, "A.exe");
		let third = add(&mut tray, 4, "c.exe");
		let (bar, grid) = tray.split(&kept(&["c.exe", "a.exe"]));
		assert_eq!(bar, [third, first, second]);
		assert_eq!(grid, [other]);
	}

	#[test]
	fn a_kept_program_that_is_not_running_keeps_its_place() {
		let mut tray = Tray::default();
		let all = kept(&["gone.exe", "a.exe"]);
		let at = slot(tray.apply(Request::Add(plain(id(1, 1))), "a.exe"));
		assert_eq!(tray.split(&all), (vec![at], vec![]));
		let back = slot(tray.apply(Request::Add(plain(id(2, 1))), "gone.exe"));
		assert_eq!(tray.split(&all), (vec![back, at], vec![]));
	}

	#[test]
	fn arrow_keys_stop_at_the_edges_of_the_grid() {
		// 0 1 2
		// 3 4
		let grid = Grid::of(5);
		for (from, step, to) in [
			(0, (1, 0), 1),
			(2, (1, 0), 2),
			(0, (-1, 0), 0),
			(3, (-1, 0), 3),
			(4, (1, 0), 4),
			(1, (0, 1), 4),
			(2, (0, 1), 2),
			(4, (0, 1), 4),
			(4, (0, -1), 1),
			(1, (0, -1), 1),
			(9, (-1, 0), 3),
		] {
			assert_eq!(grid.step(from, step), to, "{from} {step:?}");
		}
		assert_eq!(Grid::of(0).step(0, (1, 0)), 0);
	}
}
