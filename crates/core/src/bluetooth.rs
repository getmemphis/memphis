//! The bluetooth page of quick settings: what it shows and what a press does.

use crate::{
	page::{self, BOTTOM, Lines, area},
	quick::{Area, Layout, Place, Target, WIDTH},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
	Headphones,
	Speaker,
	Mouse,
	Keyboard,
	Controller,
	Phone,
	Computer,
	Tv,
	#[default]
	Other,
}

impl Kind {
	/// From the major and minor class of a classic device.
	pub fn from_class(major: u16, minor: u16) -> Self {
		match (major, minor) {
			(1, _) => Self::Computer,
			(2, _) => Self::Phone,
			(4, 5 | 7 | 8 | 10) => Self::Speaker,
			(4, 9 | 11..=18) => Self::Tv,
			(4, _) => Self::Headphones,
			// The upper two bits say keyboard, mouse or both.
			(5, _) => match (minor >> 4, minor & 0xf) {
				(_, 1 | 2) => Self::Controller,
				(1 | 3, _) => Self::Keyboard,
				(2, _) => Self::Mouse,
				_ => Self::Other,
			},
			_ => Self::Other,
		}
	}

	/// From the appearance of a low energy device.
	pub fn from_appearance(appearance: u16) -> Self {
		match (appearance >> 6, appearance & 0x3f) {
			(1, _) => Self::Phone,
			(2, _) => Self::Computer,
			(5, _) => Self::Tv,
			(15, 1) => Self::Keyboard,
			(15, 2) => Self::Mouse,
			(15, 3 | 4) => Self::Controller,
			(0x21, _) => Self::Speaker,
			(0x25, _) => Self::Headphones,
			_ => Self::Other,
		}
	}

	/// In the middle of a sentence.
	pub fn name(self) -> &'static str {
		match self {
			Self::Headphones => "headphones",
			Self::Speaker => "speaker",
			Self::Mouse => "mouse",
			Self::Keyboard => "keyboard",
			Self::Controller => "controller",
			Self::Phone => "phone",
			Self::Computer => "computer",
			Self::Tv => "TV",
			Self::Other => "device",
		}
	}

	fn is_input(self) -> bool {
		matches!(self, Self::Mouse | Self::Keyboard | Self::Controller)
	}
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
	/// What Windows calls it.
	pub id: String,
	/// Shared by both halves of a device that speaks classic and low energy.
	pub address: String,
	pub low_energy: bool,
	pub name: String,
	pub kind: Kind,
	pub paired: bool,
	pub connected: bool,
	pub battery: Option<u8>,
	/// Windows can play to it or record from it, so it can be connected.
	pub sound: bool,
	pub playing: bool,
}

/// Sorts the devices and leaves out nameless and double ones.
pub fn tidy(mut devices: Vec<Device>) -> Vec<Device> {
	devices.retain(|d| d.paired || !d.name.trim().is_empty());
	// The more useful half comes first.
	devices.sort_by_key(|d| (!d.paired, !d.connected, !d.sound, d.low_energy));
	let mut kept: Vec<Device> = Vec::new();
	for device in devices {
		let twin = kept.iter_mut().find(|k| {
			let address = !k.address.is_empty() && k.address == device.address;
			// New ones often show up a second time with a made-up address.
			address || (!device.paired && device.low_energy && k.name == device.name)
		});
		let Some(twin) = twin else {
			kept.push(device);
			continue;
		};
		if device.paired {
			twin.connected |= device.connected;
			twin.battery = twin.battery.or(device.battery);
		}
		if twin.kind == Kind::Other {
			twin.kind = device.kind;
		}
	}
	kept.sort_by_cached_key(|d| (!d.paired, !d.connected, d.name.to_lowercase()));
	kept
}

/// Everything Windows knows right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
	pub devices: Vec<Device>,
	/// For new ones.
	pub looking: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Step {
	#[default]
	List,
	/// The digits have to be typed on the device.
	Type(String),
	/// Both have to show the same number.
	Compare(String),
	NotConnected,
	NotPaired,
	Forget,
}

/// Something on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
	Back,
	Switch,
	Disconnect,
	Forget,
	Device(usize),
	/// While bluetooth is off.
	TurnOn,
	Cancel,
	Go,
}

/// What the page wants from Windows. Devices go by their id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
	/// Back to the first page.
	Leave,
	Switch(bool),
	Pair(String),
	/// Whether the numbers are the same.
	Answer(bool),
	StopPairing,
	Connect(String),
	Disconnect(String),
	Forget(String),
}

#[derive(Default)]
pub struct Page {
	pub on: bool,
	pub state: State,
	pub step: Step,
	/// The first line of the list on screen.
	pub first: usize,
	/// What the current step is about.
	pub about: Option<Device>,
	/// Being paired or connected.
	pub busy: Option<String>,
	/// The number was the same, now the device has to agree.
	pub agreed: bool,
	/// In the blue card, if somebody picked one.
	pub picked: Option<String>,
}

impl Page {
	pub fn new(on: bool) -> Self {
		Self {
			on,
			..Self::default()
		}
	}

	/// The device in the blue card.
	pub fn card(&self) -> Option<&Device> {
		let connected = || {
			self.state
				.devices
				.iter()
				.filter(|d| d.paired && d.connected)
		};
		let picked = connected().find(|d| Some(&d.id) == self.picked.as_ref());
		let sound = || {
			connected()
				.find(|d| d.playing)
				.or(connected().find(|d| d.sound))
		};
		picked.or_else(sound).filter(|_| self.on)
	}

	fn go_to(&mut self, step: Step, about: Option<Device>) {
		self.step = step;
		self.about = about;
		self.agreed = false;
	}

	fn device(&self, id: &str) -> Option<Device> {
		self.state.devices.iter().find(|d| d.id == id).cloned()
	}

	pub fn press(&mut self, part: Part) -> Option<Ask> {
		match part {
			Part::Back if self.step == Step::List => return Some(Ask::Leave),
			Part::Back | Part::Cancel => {
				let forget = part == Part::Cancel && self.step == Step::NotConnected;
				if forget {
					self.step = Step::Forget;
					return None;
				}
				return self.leave_step();
			}
			Part::Switch | Part::TurnOn => {
				self.on = !self.on;
				self.go_to(Step::List, None);
				(self.busy, self.first) = (None, 0);
				return Some(Ask::Switch(self.on));
			}
			Part::Disconnect => return Some(Ask::Disconnect(self.card()?.id.clone())),
			Part::Forget => self.go_to(Step::Forget, self.card().cloned()),
			Part::Device(at) => return self.choose(at),
			Part::Go => return self.go(),
		}
		None
	}

	fn leave_step(&mut self) -> Option<Ask> {
		let ask = match self.step {
			Step::Compare(_) if !self.agreed => Some(Ask::Answer(false)),
			Step::Type(_) | Step::Compare(_) => Some(Ask::StopPairing),
			_ => None,
		};
		if ask.is_some() {
			self.busy = None;
		}
		self.go_to(Step::List, None);
		ask
	}

	fn choose(&mut self, at: usize) -> Option<Ask> {
		let device = self.state.devices.get(at)?.clone();
		if device.paired && device.connected {
			self.picked = Some(device.id);
			self.first = 0;
			return None;
		}
		if self.busy.is_some() {
			return None;
		}
		if device.paired && !device.sound {
			// It connects by itself, so there is nothing else to do.
			self.go_to(Step::Forget, Some(device));
			return None;
		}
		self.busy = Some(device.id.clone());
		Some(match device.paired {
			true => Ask::Connect(device.id),
			false => Ask::Pair(device.id),
		})
	}

	/// The blue button.
	fn go(&mut self) -> Option<Ask> {
		let id = self.about.as_ref()?.id.clone();
		let ask = match self.step {
			Step::Compare(_) if !self.agreed => {
				self.agreed = true;
				return Some(Ask::Answer(true));
			}
			Step::NotConnected => Ask::Connect(id.clone()),
			Step::NotPaired => Ask::Pair(id.clone()),
			Step::Forget => {
				self.go_to(Step::List, None);
				return Some(Ask::Forget(id));
			}
			_ => return None,
		};
		self.go_to(Step::List, None);
		self.busy = Some(id);
		Some(ask)
	}

	pub fn update(&mut self, state: State) {
		self.state = state;
		self.first = self.first.min(self.lines_and_heights().1.last_first());
		if let Some(id) = &self.busy
			&& self.device(id).is_some_and(|d| d.paired && d.connected)
			&& self.step == Step::List
		{
			self.busy = None;
		}
	}

	/// The device wants something before it pairs.
	pub fn asked(&mut self, id: &str, step: Step) {
		if self.busy.as_deref() == Some(id) {
			let device = self.device(id);
			self.go_to(step, device);
		}
	}

	/// Pairing or connecting is over. Returns the name if it worked.
	pub fn done(&mut self, id: &str, worked: bool) -> Option<String> {
		self.busy.take_if(|b| b == id)?;
		let pairing = matches!(self.step, Step::Type(_) | Step::Compare(_));
		let device = self.device(id).or(self.about.take());
		if self.step != Step::List && !pairing {
			// Busy with something else by now.
			return None;
		}
		self.go_to(Step::List, None);
		if worked {
			self.picked = Some(id.into());
			return device.map(|d| d.name);
		}
		let step = match device.as_ref()?.paired {
			true => Step::NotConnected,
			false => Step::NotPaired,
		};
		self.go_to(step, device);
		None
	}

	/// What has no bluetooth is useless while it is off.
	pub fn needed_by(&self) -> String {
		let mut names: Vec<&str> = Vec::new();
		for device in &self.state.devices {
			if device.paired && device.kind.is_input() && !names.contains(&device.kind.name()) {
				names.push(device.kind.name());
			}
		}
		match names[..] {
			[] => String::new(),
			[one] => format!("Your {one} needs it"),
			[ref rest @ .., last] => format!("Your {} and {last} need it", rest.join(", ")),
		}
	}

	pub fn lines(&self) -> Vec<Line> {
		if !self.on {
			return vec![Line::Off];
		}
		let card = self.card().map(|d| &d.id);
		let all = || self.state.devices.iter().enumerate();
		let some = |wanted: &dyn Fn(&Device) -> bool| -> Vec<Line> {
			let found = all().filter(|(_, d)| Some(&d.id) != card && wanted(d));
			found.map(|(at, _)| Line::Device(at)).collect()
		};
		let mut lines = some(&|d| d.paired && d.connected);
		let before = some(&|d| d.paired && !d.connected);
		if !before.is_empty() {
			lines.push(Line::Heading("Paired before", ""));
			lines.extend(before);
		}
		let new = some(&|d| !d.paired);
		let more = match (self.state.looking, new.is_empty()) {
			(true, false) => "Looking for more",
			_ => "",
		};
		lines.push(Line::Heading("New nearby", more));
		if new.is_empty() {
			lines.push(Line::Says(match self.state.looking {
				true => "Looking around",
				false => "Nothing new. Is it in pairing mode?",
			}));
		}
		lines.extend(new);
		lines
	}

	fn lines_and_heights(&self) -> (Vec<Line>, Lines) {
		let lines = self.lines();
		let heights = lines.iter().map(Line::height).collect();
		let top = if self.card().is_some() { 165.0 } else { 57.0 };
		(lines, Lines { heights, top })
	}

	pub fn layout(&self) -> View {
		let mut view = View::default();
		if self.step != Step::Forget {
			view.add(Part::Back, area(9.0, 13.0, 36.0, 36.0));
		}
		if self.step != Step::List {
			self.lay_out_step(&mut view);
			return view;
		}
		view.add(Part::Switch, area(331.0, 19.0, 44.0, 24.0));
		if let Some(device) = self.card() {
			view.card = Some(area(13.0, 57.0, 366.0, 108.0));
			let half = area(25.0, 117.0, 167.0, 36.0);
			if device.sound {
				view.add(Part::Disconnect, half);
				view.add(Part::Forget, Area { x: 200.0, ..half });
			} else {
				view.add(Part::Forget, Area { w: 342.0, ..half });
			}
		}
		let (lines, list) = self.lines_and_heights();
		let shown = list.shown(self.first);
		let mut y = list.top;
		for line in &lines[shown.clone()] {
			let place = area(9.0, y, WIDTH - 18.0, line.height());
			match line {
				Line::Device(at) => view.add(Part::Device(*at), place),
				Line::Off => view.add(Part::TurnOn, area(LEFT, y + 147.0, WIDE, 40.0)),
				_ => (),
			}
			view.lines.push((*line, place));
			y += line.height();
		}
		view.thumb = list.thumb(&shown, y);
		view.end(y + BOTTOM);
		view
	}

	fn lay_out_step(&self, view: &mut View) {
		let y = match &self.step {
			Step::Type(_) => 324.0,
			Step::Compare(_) => 258.0,
			Step::Forget => 98.0,
			_ => {
				view.note = Some(area(LEFT, 61.0, WIDE, 78.0));
				151.0
			}
		};
		let half = (WIDE - 8.0) / 2.0;
		if matches!(self.step, Step::Type(_)) {
			view.add(Part::Cancel, area(LEFT, y, WIDE, 40.0));
		} else {
			view.add(Part::Cancel, area(LEFT, y, half, 40.0));
			view.add(Part::Go, area(LEFT + half + 8.0, y, half, 40.0));
		}
		view.end(y + 57.0);
	}

	pub fn title(&self) -> String {
		let name = self.about.as_ref().map_or("", |d| &d.name);
		match self.step {
			Step::List => "Bluetooth".into(),
			Step::Forget => format!("Forget {name}?"),
			_ => name.into(),
		}
	}

	/// The names of both buttons.
	pub fn buttons(&self) -> (&'static str, &'static str) {
		match self.step {
			Step::Compare(_) if self.agreed => ("Cancel", "Pairing"),
			Step::Compare(_) => ("No, cancel", "Yes, pair"),
			Step::NotConnected => ("Forget", "Try again"),
			Step::NotPaired => ("Cancel", "Try again"),
			Step::Forget => ("Keep it", "Forget"),
			_ => ("Cancel", ""),
		}
	}

	/// The strong words of a step and those below.
	pub fn words(&self) -> (String, [String; 2]) {
		let kind = self.about.as_ref().map_or(Kind::Other, |d| d.kind);
		let (strong, first, second) = match &self.step {
			Step::Type(_) => (
				format!("Type this on the {}", kind.name()),
				"Then press Enter on it".into(),
				"",
			),
			Step::Compare(pin) => {
				let half = pin.len() / 2;
				let halves = pin.get(..half).zip(pin.get(half..));
				let pin = halves.map_or(pin.clone(), |(a, b)| format!("{a} {b}"));
				let does = match kind {
					Kind::Headphones => "Do",
					_ => "Does",
				};
				let question = format!("{does} your {} show the same number?", kind.name());
				(pin, question, "")
			}
			Step::NotConnected => (
				"Couldn\u{2019}t reach it.".into(),
				"It may be off, too far away, or".into(),
				"connected to another device.",
			),
			Step::NotPaired => (
				"Couldn\u{2019}t pair.".into(),
				"Check that it is close and still in".into(),
				"pairing mode.",
			),
			Step::Forget => (
				String::new(),
				"You\u{2019}ll have to pair it again to use it.".into(),
				"",
			),
			Step::List => (String::new(), String::new(), ""),
		};
		(strong, [first, second.into()])
	}

	/// The second line of a device.
	pub fn detail(&self, device: &Device) -> &'static str {
		let busy = self.busy.as_ref() == Some(&device.id);
		match (device.paired, device.connected) {
			(true, false) if busy => "Connecting",
			(false, _) if busy => "Pairing",
			(false, _) => "Ready to pair",
			(true, true) if device.playing => "Playing sound",
			(true, true) => "Connected",
			(true, false) if device.sound => "Click to connect",
			(true, false) if device.kind.is_input() => "Connects by itself",
			(true, false) => "Not connected",
		}
	}
}

impl page::Page for Page {
	fn step(&self) -> usize {
		match self.step {
			Step::List => 0,
			Step::Type(_) => 1,
			Step::Compare(_) => 2,
			Step::NotConnected => 3,
			Step::NotPaired => 4,
			Step::Forget => 5,
		}
	}

	fn first_focus(&self) -> Option<Target> {
		None
	}

	fn go_target(&self) -> Target {
		Target::Bluetooth(match self.step {
			Step::Type(_) => Part::Cancel,
			_ => Part::Go,
		})
	}

	fn back_target(&self) -> Target {
		Target::Bluetooth(Part::Back)
	}

	fn error(&self) -> Option<String> {
		let (strong, [first, second]) = self.words();
		(self.step != Step::List).then(|| format!("{strong} {first} {second}").trim().into())
	}

	fn scroll(&mut self, by: i32) {
		self.first = self.lines_and_heights().1.scrolled(self.first, by);
	}

	fn reveal(&mut self, target: Target) {
		let Target::Bluetooth(Part::Device(wanted)) = target else {
			return;
		};
		let (lines, list) = self.lines_and_heights();
		if let Some(at) = lines.iter().position(|l| *l == Line::Device(wanted)) {
			let heading = at > 0 && matches!(lines[at - 1], Line::Heading(..));
			self.first = list.revealed(self.first, at, heading);
		}
	}

	fn choices(&self) -> Vec<Target> {
		let device = |l| match l {
			Line::Device(at) => Some(Target::Bluetooth(Part::Device(at))),
			_ => None,
		};
		self.lines().into_iter().filter_map(device).collect()
	}

	fn ask_forget(&mut self, target: Target) {
		let Target::Bluetooth(Part::Device(at)) = target else {
			return;
		};
		let device = self.state.devices.get(at).filter(|d| d.paired).cloned();
		if device.is_some() {
			self.go_to(Step::Forget, device);
		}
	}
}

const LEFT: f32 = 17.0;
const WIDE: f32 = WIDTH - 2.0 * LEFT;

/// One line of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
	/// With something on the right.
	Heading(&'static str, &'static str),
	Says(&'static str),
	Device(usize),
	/// All there is while bluetooth is off.
	Off,
}

impl Line {
	fn height(&self) -> f32 {
		match self {
			Self::Heading(..) => 32.0,
			Self::Off => 196.0,
			_ => 52.0,
		}
	}
}

/// Where everything is.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
	pub layout: Layout,
	pub card: Option<Area>,
	pub lines: Vec<(Line, Area)>,
	/// The yellow box.
	pub note: Option<Area>,
	/// How far the list is scrolled.
	pub thumb: Option<Area>,
}

impl Default for View {
	fn default() -> Self {
		Self {
			layout: Layout {
				places: Vec::new(),
				footer: 0.0,
				height: 0.0,
			},
			card: None,
			lines: Vec::new(),
			note: None,
			thumb: None,
		}
	}
}

impl View {
	fn add(&mut self, part: Part, area: Area) {
		let target = Target::Bluetooth(part);
		self.layout.places.push(Place { target, area });
	}

	fn end(&mut self, height: f32) {
		(self.layout.height, self.layout.footer) = (height, height);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{page::Page as _, quick::MOST_HEIGHT};

	fn device(name: &str, kind: Kind) -> Device {
		Device {
			id: format!("id-{name}"),
			address: format!("address-{name}"),
			name: name.into(),
			kind,
			..Device::default()
		}
	}

	fn devices() -> Vec<Device> {
		let paired = |name, kind, connected| Device {
			paired: true,
			connected,
			sound: matches!(kind, Kind::Headphones | Kind::Speaker),
			..device(name, kind)
		};
		vec![
			device("Keyboard K2", Kind::Keyboard),
			paired("Mouse", Kind::Mouse, true),
			paired("Kitchen speaker", Kind::Speaker, false),
			paired("Phone", Kind::Phone, false),
			Device {
				playing: true,
				..paired("Headphones", Kind::Headphones, true)
			},
			device("Living room TV", Kind::Tv),
		]
	}

	fn page_with(devices: Vec<Device>) -> Page {
		let mut page = Page::new(true);
		page.update(State {
			devices: tidy(devices),
			looking: true,
		});
		page
	}

	fn at(page: &Page, name: &str) -> Part {
		Part::Device(
			page.state
				.devices
				.iter()
				.position(|d| d.name == name)
				.unwrap(),
		)
	}

	#[test]
	fn knows_what_things_are() {
		assert_eq!(Kind::from_class(4, 6), Kind::Headphones);
		assert_eq!(Kind::from_class(4, 1), Kind::Headphones);
		assert_eq!(Kind::from_class(4, 5), Kind::Speaker);
		assert_eq!(Kind::from_class(4, 15), Kind::Tv);
		assert_eq!(Kind::from_class(5, 0b10_0000), Kind::Mouse);
		assert_eq!(Kind::from_class(5, 0b01_0000), Kind::Keyboard);
		assert_eq!(Kind::from_class(5, 0b11_0000), Kind::Keyboard);
		assert_eq!(Kind::from_class(5, 2), Kind::Controller);
		assert_eq!(Kind::from_class(2, 3), Kind::Phone);
		assert_eq!(Kind::from_class(0, 0), Kind::Other);
		assert_eq!(Kind::from_appearance(0x3c1), Kind::Keyboard);
		assert_eq!(Kind::from_appearance(0x3c2), Kind::Mouse);
		assert_eq!(Kind::from_appearance(0x3c4), Kind::Controller);
		assert_eq!(Kind::from_appearance(0x941), Kind::Headphones);
		assert_eq!(Kind::from_appearance(0), Kind::Other);
	}

	#[test]
	fn no_nameless_and_double_ones() {
		let paired = Device {
			paired: true,
			sound: true,
			..device("Buds", Kind::Other)
		};
		let half = Device {
			low_energy: true,
			sound: false,
			connected: true,
			battery: Some(70),
			kind: Kind::Headphones,
			id: "half".into(),
			..paired.clone()
		};
		let ghost = Device {
			address: "random".into(),
			low_energy: true,
			..device("Buds", Kind::Other)
		};
		let twins = [device("Same", Kind::Mouse), device("Other", Kind::Mouse)];
		let nameless = device(" ", Kind::Mouse);
		let mut all = vec![ghost, half, nameless, paired];
		all.extend(twins);
		let tidied = tidy(all);
		let names: Vec<_> = tidied.iter().map(|d| d.name.as_str()).collect();
		assert_eq!(names, ["Buds", "Other", "Same"]);
		let buds = &tidied[0];
		assert!(buds.connected && buds.paired);
		assert_eq!((buds.battery, buds.kind), (Some(70), Kind::Headphones));
	}

	#[test]
	fn like_the_mockup() {
		let page = page_with(devices());
		assert_eq!(page.card().unwrap().name, "Headphones");
		let part = |name| match at(&page, name) {
			Part::Device(at) => Line::Device(at),
			_ => unreachable!(),
		};
		let expected = [
			part("Mouse"),
			Line::Heading("Paired before", ""),
			part("Kitchen speaker"),
			part("Phone"),
			Line::Heading("New nearby", "Looking for more"),
			part("Keyboard K2"),
			part("Living room TV"),
		];
		assert_eq!(page.lines(), expected);
	}

	#[test]
	fn pairs_with_a_number_to_type() {
		let mut page = page_with(devices());
		let (keyboard, id) = (at(&page, "Keyboard K2"), "id-Keyboard K2");
		assert_eq!(page.press(keyboard), Some(Ask::Pair(id.into())));
		let tv = at(&page, "Living room TV");
		assert_eq!(page.press(tv), None, "one at a time");
		page.asked("id-Living room TV", Step::Type("1".into()));
		assert_eq!(page.step, Step::List, "not the one we pair");
		page.asked(id, Step::Type("482913".into()));
		assert_eq!(page.words().0, "Type this on the keyboard");
		assert_eq!(page.done(id, true).as_deref(), Some("Keyboard K2"));
		assert_eq!((page.step, page.busy), (Step::List, None));
	}

	#[test]
	fn pairs_with_a_number_to_compare() {
		let mut page = page_with(vec![device("Pixel", Kind::Phone)]);
		let pixel = at(&page, "Pixel");
		page.press(pixel);
		page.asked("id-Pixel", Step::Compare("715024".into()));
		assert_eq!(page.words().0, "715 024");
		assert_eq!(page.words().1[0], "Does your phone show the same number?");
		assert_eq!(page.press(Part::Go), Some(Ask::Answer(true)));
		assert_eq!(page.press(Part::Go), None, "only once");
		assert_eq!(page.press(Part::Back), Some(Ask::StopPairing));
		assert_eq!(page.done("id-Pixel", false), None);
		assert_eq!(page.step, Step::List, "nobody waits for it anymore");

		page.press(pixel);
		page.asked("id-Pixel", Step::Compare("715024".into()));
		assert_eq!(page.press(Part::Cancel), Some(Ask::Answer(false)));
	}

	#[test]
	fn tries_again() {
		let mut page = page_with(devices());
		let (speaker, id) = (at(&page, "Kitchen speaker"), "id-Kitchen speaker");
		assert_eq!(page.press(speaker), Some(Ask::Connect(id.into())));
		page.done(id, false);
		assert_eq!(page.step, Step::NotConnected);
		assert_eq!(page.press(Part::Go), Some(Ask::Connect(id.into())));
		page.done(id, false);
		assert_eq!(page.press(Part::Cancel), None);
		assert_eq!(page.title(), "Forget Kitchen speaker?");
		assert_eq!(page.press(Part::Go), Some(Ask::Forget(id.into())));
		assert_eq!(page.step, Step::List);

		let tv = at(&page, "Living room TV");
		page.press(tv);
		page.done("id-Living room TV", false);
		assert_eq!(page.step, Step::NotPaired);
		assert_eq!(page.press(Part::Cancel), None);
		assert_eq!(page.step, Step::List);
	}

	#[test]
	fn mice_only_get_forget() {
		let mut page = page_with(devices());
		let mouse = at(&page, "Mouse");
		assert_eq!(page.press(mouse), None);
		assert_eq!(page.card().unwrap().name, "Mouse");
		let has = |page: &Page, part| page.layout().layout.area(Target::Bluetooth(part)).is_some();
		assert!(has(&page, Part::Forget) && !has(&page, Part::Disconnect));
		let headphones = at(&page, "Headphones");
		page.press(headphones);
		assert!(has(&page, Part::Disconnect));
		let ask = page.press(Part::Disconnect);
		assert_eq!(ask, Some(Ask::Disconnect("id-Headphones".into())));
		page.ask_forget(Target::Bluetooth(at(&page, "Keyboard K2")));
		assert_eq!(page.step, Step::List, "isn't paired");
	}

	#[test]
	fn tells_what_needs_it_while_off() {
		let mut page = page_with(devices());
		assert_eq!(page.needed_by(), "Your mouse needs it");
		page.state.devices.push(Device {
			paired: true,
			..device("Pad", Kind::Controller)
		});
		assert_eq!(page.needed_by(), "Your mouse and controller need it");
		assert_eq!(page.press(Part::Switch), Some(Ask::Switch(false)));
		assert_eq!(page.lines(), [Line::Off]);
		assert!(page.card().is_none());
		assert_eq!(page.press(Part::TurnOn), Some(Ask::Switch(true)));
	}

	#[test]
	fn nothing_overlaps_and_everything_fits() {
		let mut pages = vec![Page::new(false), Page::new(true), page_with(devices())];
		let steps = [
			Step::Type("482913".into()),
			Step::Compare("715024".into()),
			Step::NotConnected,
			Step::NotPaired,
			Step::Forget,
		];
		for step in steps {
			let mut page = page_with(devices());
			page.go_to(step, Some(device("Thing", Kind::Other)));
			pages.push(page);
		}
		let many = (0..30).map(|n| device(&format!("Thing {n}"), Kind::Other));
		let mut many = page_with(devices().into_iter().chain(many).collect());
		let last = *many.choices().last().unwrap();
		many.reveal(last);
		assert!(many.layout().layout.area(last).is_some());
		let first = many.choices()[0];
		many.reveal(first);
		assert_eq!(many.first, 0);
		many.scroll(3);
		assert!(many.layout().thumb.is_some());
		pages.push(many);
		for page in pages {
			let view = page.layout();
			assert!(view.layout.height <= MOST_HEIGHT, "{:?}", page.step);
			let places = &view.layout.places;
			for (n, a) in places.iter().enumerate() {
				let a = a.area;
				assert!(a.x >= 0.0 && a.x + a.w <= WIDTH);
				assert!(a.y >= 0.0 && a.y + a.h <= view.layout.height);
				for b in &places[n + 1..] {
					let b = b.area;
					let beside = a.x + a.w <= b.x || b.x + b.w <= a.x;
					assert!(beside || a.y + a.h <= b.y || b.y + b.h <= a.y);
				}
			}
		}
	}
}
