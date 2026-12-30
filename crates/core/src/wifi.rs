//! The Wi-Fi page of quick settings: which networks there are, the steps to
//! join one, and where everything is. All sizes are pixels at 100% scaling.

use std::{cmp::Reverse, collections::HashMap, fmt::Write};

use crate::{
	launcher::field::Field,
	quick::{Area, Layout, MOST_HEIGHT, Place, Target, WIDTH},
	svg::Segment,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
	Wpa,
	Wpa2,
	Wpa3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
	Open,
	/// Open, but still encrypted.
	Private,
	Password(Auth),
	/// Of a school or a company.
	Account,
	/// Too old to be safe, or unknown.
	Unknown,
}

/// As Windows lists them. The same network can be in there more than once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
	pub ssid: Vec<u8>,
	pub profile: Option<String>,
	/// In percent.
	pub quality: u8,
	pub lock: Lock,
	pub connected: bool,
}

/// A network Windows remembers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
	pub profile: String,
	pub auto: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
	pub name: String,
	pub ssid: Vec<u8>,
	pub profile: Option<String>,
	pub auto: bool,
	/// 1 to 3, or 0 if nobody knows.
	pub bars: u8,
	pub lock: Lock,
	pub connected: bool,
}

fn bars(quality: u8) -> u8 {
	match quality {
		0..=33 => 1,
		34..=66 => 2,
		_ => 3,
	}
}

/// The connected one first, then those used before, then the others. The best
/// signal comes first.
pub fn merge(found: Vec<Found>, saved: &[Saved]) -> Vec<Network> {
	let mut best: HashMap<Vec<u8>, Found> = HashMap::new();
	for new in found.into_iter().filter(|f| !f.ssid.is_empty()) {
		let Some(old) = best.get_mut(&new.ssid) else {
			best.insert(new.ssid.clone(), new);
			continue;
		};
		old.quality = old.quality.max(new.quality);
		old.connected |= new.connected;
		if old.profile.is_none() && new.profile.is_some() {
			old.profile = new.profile;
			old.lock = new.lock;
		}
	}
	let mut found: Vec<Found> = best.into_values().collect();
	found.sort_by_cached_key(|f| {
		let used = f.profile.is_none();
		(!f.connected, used, Reverse(f.quality), f.ssid.clone())
	});
	let network = |f: Found| Network {
		name: String::from_utf8_lossy(&f.ssid).into_owned(),
		auto: saved
			.iter()
			.any(|s| s.auto && Some(&s.profile) == f.profile.as_ref()),
		ssid: f.ssid,
		profile: f.profile,
		bars: bars(f.quality),
		lock: f.lock,
		connected: f.connected,
	};
	found.into_iter().map(network).collect()
}

/// Without permission to look around, only those are known.
pub fn only_saved(saved: &[Saved], connected: Option<&str>) -> Vec<Network> {
	let mut networks: Vec<_> = (saved.iter())
		.map(|s| Network {
			name: s.profile.clone(),
			ssid: s.profile.clone().into_bytes(),
			profile: Some(s.profile.clone()),
			auto: s.auto,
			bars: 0,
			lock: Lock::Unknown,
			connected: connected == Some(&s.profile),
		})
		.collect();
	networks.sort_by_key(|n| !n.connected);
	networks
}

/// What is wrong with a password, before anyone is asked.
pub fn check_password(password: &str) -> Result<(), &'static str> {
	let hex = password.len() == 64 && password.bytes().all(|b| b.is_ascii_hexdigit());
	if hex {
		return Ok(());
	}
	if !password.bytes().all(|b| (32..127).contains(&b)) {
		return Err("Only plain letters, numbers and signs work here.");
	}
	match password.len() {
		0..8 => Err("It has at least 8 characters."),
		8..64 => Ok(()),
		_ => Err("It has at most 63 characters."),
	}
}

/// How Windows wants to be told about a network.
pub fn profile(ssid: &[u8], lock: Lock, password: &str, auto: bool, hidden: bool) -> String {
	let mut hex = String::new();
	for byte in ssid {
		let _ = write!(hex, "{byte:02X}");
	}
	let name = escape(&String::from_utf8_lossy(ssid));
	let mode = if auto { "auto" } else { "manual" };
	let (auth, cipher) = match lock {
		Lock::Private => ("OWE", "AES"),
		Lock::Password(Auth::Wpa) => ("WPAPSK", "TKIP"),
		Lock::Password(Auth::Wpa2) => ("WPA2PSK", "AES"),
		Lock::Password(Auth::Wpa3) => ("WPA3SAE", "AES"),
		_ => ("open", "none"),
	};
	// Most of these also have devices around that only know WPA2.
	let both = match lock {
		Lock::Password(Auth::Wpa3) => {
			r#"<transitionMode xmlns="http://www.microsoft.com/networking/WLAN/profile/v4">true</transitionMode>"#
		}
		_ => "",
	};
	let key = match lock {
		Lock::Password(_) => {
			let kind = if password.len() == 64 {
				"networkKey"
			} else {
				"passPhrase"
			};
			let password = escape(password);
			format!(
				"<sharedKey><keyType>{kind}</keyType><protected>false</protected><keyMaterial>{password}</keyMaterial></sharedKey>"
			)
		}
		_ => String::new(),
	};
	format!(
		r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID><nonBroadcast>{hidden}</nonBroadcast></SSIDConfig><connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX>{both}</authEncryption>{key}</security></MSM></WLANProfile>"#
	)
}

fn escape(text: &str) -> String {
	let mut out = String::new();
	for c in text.chars() {
		match c {
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			'\'' => out.push_str("&apos;"),
			// Not allowed in there at all.
			c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => out.push('?'),
			c => out.push(c),
		}
	}
	out
}

/// Whether we may see networks nearby.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
	/// Windows is still asking, or hasn't answered.
	#[default]
	Unknown,
	Yes,
	No,
	/// For everyone on this PC.
	LocationOff,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
	/// Not known yet.
	#[default]
	Unknown,
	Internet,
	NoInternet,
	SignIn,
}

/// Everything Windows knows right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
	pub access: Access,
	pub networks: Vec<Network>,
	pub link: Link,
	/// In Mb/s.
	pub speed: Option<u32>,
}

/// Why joining didn't work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
	Password,
	Away,
	Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
	#[default]
	List,
	Password,
	/// By name.
	Hidden,
	Open,
	/// Can't be joined from here.
	Account,
	NoInternet,
	SignIn,
	Forget,
}

/// Something on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
	Back,
	Switch,
	/// Only while something is wrong with the connection.
	Card,
	Disconnect,
	Forget,
	Network(usize),
	Hidden,
	Name,
	Password,
	/// Shows the password.
	Eye,
	Auto,
	Cancel,
	Go,
}

/// What the page wants from Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
	/// Back to the first page.
	Leave,
	Switch(bool),
	/// Saves the profile first.
	Join {
		profile: String,
		xml: String,
	},
	Connect(String),
	Disconnect,
	Forget(String),
	/// The one of the network.
	OpenPage,
}

#[derive(Default)]
pub struct Page {
	pub on: bool,
	pub state: State,
	pub step: Step,
	pub name: Field,
	pub password: Field,
	pub visible: bool,
	pub auto: bool,
	pub error: Option<&'static str>,
	/// The profile being joined.
	pub joining: Option<String>,
	/// Didn't work a moment ago.
	pub failed: Option<String>,
	/// The first line of the list on screen.
	pub first: usize,
	/// What the current step is about.
	pub about: Option<Network>,
	/// Tell about a missing sign-in without being asked.
	fresh: bool,
}

const NO_ANSWER: &str = "It doesn\u{2019}t answer. Try again closer to it.";
const NOT_JOINED: &str = "Couldn\u{2019}t join. Try again in a moment.";
const WRONG: &str = "That password didn\u{2019}t work. Check capital letters.";

impl Page {
	pub fn new(on: bool) -> Self {
		Self {
			on,
			auto: true,
			..Self::default()
		}
	}

	pub fn connected(&self) -> Option<&Network> {
		self.state.networks.iter().find(|n| n.connected)
	}

	/// What should have the keyboard when the step begins.
	pub fn first_focus(&self) -> Option<Part> {
		match self.step {
			Step::Password => Some(Part::Password),
			Step::Hidden => Some(Part::Name),
			_ => None,
		}
	}

	pub fn field(&mut self, part: Part) -> Option<&mut Field> {
		match part {
			Part::Name => Some(&mut self.name),
			Part::Password => Some(&mut self.password),
			_ => None,
		}
	}

	fn go_to(&mut self, step: Step, about: Option<Network>) {
		self.step = step;
		self.about = about;
		self.error = None;
		self.failed = None;
		self.name.clear();
		self.password.clear();
		self.visible = false;
		self.auto = true;
	}

	/// Returns whether there was a step to go back from.
	pub fn back(&mut self) -> bool {
		let was = self.step != Step::List;
		self.go_to(Step::List, None);
		was
	}

	pub fn press(&mut self, part: Part) -> Option<Ask> {
		match part {
			Part::Back | Part::Cancel if self.step != Step::List => {
				let leave =
					part == Part::Cancel && matches!(self.step, Step::NoInternet | Step::SignIn);
				self.back();
				return leave.then_some(Ask::Disconnect);
			}
			Part::Back => return Some(Ask::Leave),
			Part::Switch => {
				self.on = !self.on;
				self.back();
				return Some(Ask::Switch(self.on));
			}
			Part::Card => {
				let step = match self.state.link {
					Link::SignIn => Step::SignIn,
					Link::NoInternet => Step::NoInternet,
					_ => return None,
				};
				self.go_to(step, self.connected().cloned());
			}
			Part::Disconnect => return Some(Ask::Disconnect),
			Part::Forget => self.go_to(Step::Forget, self.connected().cloned()),
			Part::Network(at) => return self.choose(at),
			Part::Hidden => self.go_to(Step::Hidden, None),
			Part::Eye => self.visible = !self.visible,
			Part::Auto => self.auto = !self.auto,
			Part::Go => return self.go(),
			Part::Name | Part::Password | Part::Cancel => (),
		}
		None
	}

	fn choose(&mut self, at: usize) -> Option<Ask> {
		let network = self.state.networks.get(at)?.clone();
		if self.joining.is_some() {
			return None;
		}
		if let Some(profile) = network.profile {
			self.failed = None;
			self.joining = Some(profile.clone());
			return Some(Ask::Connect(profile));
		}
		let step = match network.lock {
			Lock::Open | Lock::Private => Step::Open,
			Lock::Password(_) => Step::Password,
			Lock::Account | Lock::Unknown => Step::Account,
		};
		self.go_to(step, Some(network));
		None
	}

	/// For a network that isn't connected.
	pub fn ask_forget(&mut self, at: usize) {
		let network = self.state.networks.get(at);
		if let Some(network) = network.filter(|n| n.profile.is_some()) {
			self.go_to(Step::Forget, Some(network.clone()));
		}
	}

	/// The blue button.
	fn go(&mut self) -> Option<Ask> {
		if self.joining.is_some() {
			return None;
		}
		self.error = None;
		match self.step {
			Step::Password | Step::Open => {
				let network = self.about.clone()?;
				let password = self.password.text();
				if self.step == Step::Password {
					self.error = check_password(password).err();
				}
				let (ssid, lock) = (&network.ssid, network.lock);
				let xml = profile(ssid, lock, password, self.auto, false);
				// The one it has may be called differently.
				self.join(network.name, xml)
			}
			Step::Hidden => {
				let name = self.name.text().to_string();
				let password = self.password.text();
				let lock = match password.is_empty() {
					true => Lock::Open,
					false => Lock::Password(Auth::Wpa2),
				};
				self.error = match name.len() {
					0 => Some("It needs a name."),
					1..=32 if password.is_empty() => None,
					1..=32 => check_password(password).err(),
					_ => Some("That name is too long for a network."),
				};
				let xml = profile(name.as_bytes(), lock, password, self.auto, true);
				self.join(name, xml)
			}
			// Joining again makes Windows check again.
			Step::NoInternet => {
				let profile = self.about.clone()?.profile?;
				self.back();
				self.joining = Some(profile.clone());
				Some(Ask::Connect(profile))
			}
			Step::SignIn => {
				self.back();
				Some(Ask::OpenPage)
			}
			Step::Forget => {
				let profile = self.about.clone()?.profile?;
				self.back();
				Some(Ask::Forget(profile))
			}
			Step::Account => {
				self.back();
				None
			}
			Step::List => None,
		}
	}

	fn join(&mut self, profile: String, xml: String) -> Option<Ask> {
		if self.error.is_some() {
			return None;
		}
		self.joining = Some(profile.clone());
		Some(Ask::Join { profile, xml })
	}

	pub fn update(&mut self, state: State) {
		self.state = state;
		self.first = self.first.min(self.lines().len().saturating_sub(1));
		if self.fresh && self.state.link == Link::SignIn && self.step == Step::List {
			self.go_to(Step::SignIn, self.connected().cloned());
		}
		if self.state.link != Link::Unknown {
			self.fresh = false;
		}
		// Whatever was wrong can be fine by now.
		let over = match self.step {
			Step::NoInternet => self.state.link != Link::NoInternet,
			Step::SignIn => self.state.link != Link::SignIn,
			_ => false,
		};
		if over {
			self.back();
		}
	}

	pub fn joined(&mut self, profile: &str) {
		if self.joining.as_deref() == Some(profile) {
			self.joining = None;
			self.back();
			self.first = 0;
			self.fresh = true;
			self.state.link = Link::Unknown;
		}
	}

	pub fn not_joined(&mut self, profile: &str, why: Why) {
		if self.joining.as_deref() != Some(profile) {
			return;
		}
		self.joining = None;
		let text = match why {
			Why::Password => WRONG,
			Why::Away => NO_ANSWER,
			Why::Other => NOT_JOINED,
		};
		if self.step != Step::List {
			self.error = Some(text);
			return;
		}
		// The password can have changed since the last time.
		let known = |n: &&Network| n.profile.as_deref() == Some(profile);
		let network = self.state.networks.iter().find(known).cloned();
		match network {
			Some(n) if why == Why::Password && matches!(n.lock, Lock::Password(_)) => {
				self.go_to(Step::Password, Some(n));
				self.error = Some(text);
			}
			_ => self.failed = Some(profile.into()),
		}
	}

	pub fn lines(&self) -> Vec<Line> {
		if !self.on {
			return vec![Line::Says("Wi-Fi is off")];
		}
		let mut lines = Vec::new();
		match self.state.access {
			Access::No => lines.push(Line::Note(Note::NoAccess)),
			Access::LocationOff => lines.push(Line::Note(Note::LocationOff)),
			_ => (),
		}
		let rest = || (self.state.networks.iter().enumerate()).filter(|(_, n)| !n.connected);
		let used = rest().filter(|(_, n)| n.profile.is_some());
		let used: Vec<_> = used.map(|(at, _)| Line::Network(at)).collect();
		let new = rest().filter(|(_, n)| n.profile.is_none());
		let new: Vec<_> = new.map(|(at, _)| Line::Network(at)).collect();
		for (title, networks) in [("You\u{2019}ve used these", used), ("Also nearby", new)] {
			if !networks.is_empty() {
				lines.push(Line::Heading(title));
				lines.extend(networks);
			}
		}
		if self.state.networks.is_empty() && self.state.access == Access::Yes {
			lines.push(Line::Says("Nothing nearby yet"));
		} else if self.state.access == Access::Unknown {
			lines.push(Line::Says("Looking around"));
		}
		lines.push(Line::Hidden);
		lines
	}

	/// Moves the list, `by` lines down.
	pub fn scroll(&mut self, by: i32) {
		let first = self.first as i32 + by;
		self.first = first.clamp(0, self.last_first() as i32) as usize;
	}

	/// Moves the list until this is on screen.
	pub fn reveal(&mut self, part: Part) {
		let wanted = |l: &Line| match (l, part) {
			(Line::Network(a), Part::Network(b)) => *a == b,
			(Line::Hidden, Part::Hidden) => true,
			_ => false,
		};
		let Some(at) = self.lines().iter().position(wanted) else {
			return;
		};
		if at < self.first {
			self.first = at;
			// Together with the heading.
			if at > 0 && matches!(self.lines()[at - 1], Line::Heading(_)) {
				self.first -= 1;
			}
		}
		while self.first < at && !self.shown().contains(&at) {
			self.first += 1;
		}
	}

	/// Whatever can be chosen in the list, on screen or not.
	pub fn choices(&self) -> Vec<Part> {
		let part = |l: Line| match l {
			Line::Network(at) => Some(Part::Network(at)),
			Line::Hidden => Some(Part::Hidden),
			_ => None,
		};
		self.lines().into_iter().filter_map(part).collect()
	}

	fn top(&self) -> f32 {
		match self.on && self.connected().is_some() {
			true => 165.0,
			false => 57.0,
		}
	}

	/// Which lines fit, beginning with the first.
	fn shown(&self) -> std::ops::Range<usize> {
		let mut room = MOST_HEIGHT - BOTTOM - self.top();
		let lines = self.lines();
		let fits = lines[self.first.min(lines.len())..].iter().take_while(|l| {
			room -= l.height();
			room >= 0.0
		});
		self.first..self.first + fits.count()
	}

	fn last_first(&self) -> usize {
		let mut room = MOST_HEIGHT - BOTTOM - self.top();
		let lines = self.lines();
		let fits = lines.iter().rev().take_while(|l| {
			room -= l.height();
			room >= 0.0
		});
		lines.len() - fits.count()
	}

	pub fn layout(&self) -> View {
		let mut view = View::default();
		view.add(Part::Back, 9.0, 13.0, 36.0, 36.0);
		if self.step != Step::List {
			self.lay_out_step(&mut view);
			return view;
		}
		view.add(Part::Switch, 331.0, 19.0, 44.0, 24.0);
		if self.on && self.connected().is_some() {
			view.card = Some(area(13.0, 57.0, 366.0, 108.0));
			if matches!(self.state.link, Link::NoInternet | Link::SignIn) {
				view.add(Part::Card, 13.0, 57.0, 366.0, 54.0);
			}
			view.add(Part::Disconnect, 25.0, 117.0, 167.0, 36.0);
			view.add(Part::Forget, 200.0, 117.0, 167.0, 36.0);
		}
		let mut y = self.top();
		let (lines, shown) = (self.lines(), self.shown());
		for line in &lines[shown.clone()] {
			let place = area(9.0, y, WIDTH - 18.0, line.height());
			match line {
				Line::Network(at) => view.add_area(Part::Network(*at), place),
				Line::Hidden => view.add_area(Part::Hidden, place),
				_ => (),
			}
			view.lines.push((*line, place));
			y += line.height();
		}
		let count = lines.len();
		if shown.len() < count {
			let (top, all) = (self.top() + 8.0, y - self.top() - 16.0);
			let share = |n: usize| all * n as f32 / count as f32;
			let (from, long) = (share(shown.start), share(shown.len()));
			view.thumb = Some(area(WIDTH - 7.0, top + from, 3.0, long));
		}
		view.layout.height = y + BOTTOM;
		view.layout.footer = view.layout.height;
		view
	}

	fn lay_out_step(&self, view: &mut View) {
		let (left, wide) = (17.0, WIDTH - 34.0);
		let mut y = 61.0;
		match self.step {
			Step::Password | Step::Hidden => {
				if self.step == Step::Hidden {
					view.add(Part::Name, left, y, wide, 40.0);
					y += 52.0;
				}
				view.add(Part::Password, left, y, wide - 40.0, 40.0);
				view.add(Part::Eye, left + wide - 40.0, y, 40.0, 40.0);
				y += 40.0;
				if self.error.is_some() {
					view.error = Some(area(left, y + 6.0, wide, 18.0));
					y += 37.0;
				} else {
					view.add(Part::Auto, left, y + 12.0, wide, 20.0);
					y += 43.0;
				}
			}
			_ => {
				let more = self.note().1[1];
				let high = if more.is_empty() { 60.0 } else { 78.0 };
				view.note = Some(area(left, y, wide, high));
				y += high + 12.0;
				if self.step == Step::Open && self.error.is_none() {
					view.add(Part::Auto, left, y, wide, 20.0);
					y += 31.0;
				} else if self.error.is_some() {
					view.error = Some(area(left, y - 4.0, wide, 18.0));
					y += 26.0;
				}
			}
		}
		if self.step == Step::Account {
			view.add(Part::Cancel, left, y, wide, 40.0);
		} else {
			let half = (wide - 8.0) / 2.0;
			view.add(Part::Cancel, left, y, half, 40.0);
			view.add(Part::Go, left + half + 8.0, y, half, 40.0);
		}
		view.layout.height = y + 40.0 + 17.0;
		view.layout.footer = view.layout.height;
	}

	/// The names of both buttons.
	pub fn buttons(&self) -> (&'static str, &'static str) {
		let go = match self.step {
			_ if self.joining.is_some() => "Joining",
			_ if self.error.is_some() => "Try again",
			Step::Open => "Join anyway",
			Step::NoInternet => "Check again",
			Step::SignIn => "Open the page",
			Step::Forget => "Forget",
			_ => "Join",
		};
		let cancel = match self.step {
			Step::NoInternet => "Disconnect",
			Step::SignIn => "Leave",
			Step::Account => "Back",
			_ => "Cancel",
		};
		(cancel, go)
	}

	/// The strong part, the rest in up to two lines, and whether it warns.
	pub fn note(&self) -> (&'static str, [&'static str; 2], bool) {
		let known = |lock| self.about.as_ref().is_some_and(|n| n.lock == lock);
		match self.step {
			Step::Open if known(Lock::Private) => (
				"No password, but still private.",
				["Others here can\u{2019}t read along.", ""],
				false,
			),
			Step::Open => (
				"Anyone nearby can join this one.",
				["Websites with https are still private.", ""],
				true,
			),
			Step::Account if known(Lock::Account) => (
				"This one wants a school or work account.",
				["memphis can\u{2019}t join those yet.", ""],
				true,
			),
			Step::Account => (
				"This one is too old to be safe.",
				["memphis doesn\u{2019}t join it.", ""],
				true,
			),
			Step::NoInternet => (
				"Connected, but no internet.",
				["The router answers, the line behind", "it doesn\u{2019}t."],
				true,
			),
			Step::SignIn => (
				"One more step.",
				["This network wants you to sign in", "on its own page."],
				true,
			),
			_ => (
				"Forget this network?",
				["You\u{2019}ll need its password next time.", ""],
				true,
			),
		}
	}

	/// The second line of a network, if there is something to say.
	pub fn detail(&self, network: &Network) -> &'static str {
		let is = |p: &Option<String>| p.is_some() && *p == network.profile;
		if is(&self.joining) {
			return "Joining";
		}
		if is(&self.failed) {
			return "Couldn\u{2019}t join";
		}
		match (&network.profile, network.lock) {
			(Some(_), _) if network.auto => "Joins by itself",
			(_, Lock::Open | Lock::Private) => "Open, no password",
			(None, Lock::Account) => "School or work account",
			_ => "",
		}
	}

	/// Below the name of the connected network.
	pub fn status(&self) -> String {
		match (self.state.link, self.state.speed) {
			(Link::NoInternet, _) => "Connected, but no internet".into(),
			(Link::SignIn, _) => "Needs a sign-in page".into(),
			(_, Some(speed)) => format!("Connected, {speed} Mb/s"),
			_ => "Connected".into(),
		}
	}
}

const BOTTOM: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
	NoAccess,
	LocationOff,
}

impl Note {
	/// As in `Page::note`.
	pub fn words(self) -> (&'static str, [&'static str; 2], bool) {
		match self {
			Self::NoAccess => (
				"memphis can\u{2019}t see networks nearby.",
				[
					"Windows needs location allowed for",
					"that. Saved ones still work.",
				],
				true,
			),
			Self::LocationOff => (
				"Location is off for this whole PC.",
				[
					"Windows hides networks nearby then,",
					"and only an admin can turn it on.",
				],
				true,
			),
		}
	}
}

/// One line of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
	Heading(&'static str),
	Says(&'static str),
	Note(Note),
	Network(usize),
	Hidden,
}

impl Line {
	fn height(&self) -> f32 {
		match self {
			Self::Heading(_) => 32.0,
			Self::Note(_) => 92.0,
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
	pub error: Option<Area>,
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
			error: None,
			thumb: None,
		}
	}
}

fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
	Area { x, y, w, h }
}

impl View {
	fn add(&mut self, part: Part, x: f32, y: f32, w: f32, h: f32) {
		self.add_area(part, area(x, y, w, h));
	}

	fn add_area(&mut self, part: Part, area: Area) {
		let target = Target::Wifi(part);
		self.layout.places.push(Place { target, area });
	}
}

/// The three parts of the signal icon, from the inside. It is 24 wide.
pub fn signal() -> [Vec<Segment>; 3] {
	let arc = |r: f32, clockwise, to| Segment::Arc {
		radius: (r, r),
		rotation: 0.0,
		large: false,
		clockwise,
		to,
	};
	let (x, top, bottom) = (12.0, 18.2, 20.5);
	let band = |radius: f32| {
		let (o, i) = (radius + 1.2, radius - 1.2);
		vec![
			Segment::Move((x - o, bottom)),
			Segment::Line((x - o, top)),
			arc(o, true, (x + o, top)),
			Segment::Line((x + o, bottom)),
			Segment::Line((x + i, bottom)),
			Segment::Line((x + i, top)),
			arc(i, false, (x - i, top)),
			Segment::Line((x - i, bottom)),
			Segment::Close,
		]
	};
	let door = vec![
		Segment::Move((9.8, bottom)),
		Segment::Line((9.8, 18.6)),
		arc(2.2, true, (14.2, 18.6)),
		Segment::Line((14.2, bottom)),
		Segment::Close,
	];
	[door, band(5.2), band(9.2)]
}

#[cfg(test)]
mod tests {
	use super::*;

	const WPA2: Lock = Lock::Password(Auth::Wpa2);

	fn found(name: &str, quality: u8, profile: bool, lock: Lock) -> Found {
		Found {
			ssid: name.into(),
			profile: profile.then(|| name.into()),
			quality,
			lock,
			connected: false,
		}
	}

	fn page() -> Page {
		let mut networks = vec![
			found("Upstairs", 50, false, WPA2),
			found("Home", 90, true, WPA2),
			found("Kebab", 40, false, Lock::Open),
			found("eduroam", 60, false, Lock::Account),
		];
		networks.push(Found {
			connected: true,
			..found("Home 5G", 80, true, WPA2)
		});
		Page {
			on: true,
			state: State {
				access: Access::Yes,
				networks: merge(networks, &[]),
				link: Link::Internet,
				speed: Some(412),
			},
			..Page::default()
		}
	}

	fn at(page: &Page, name: &str) -> Part {
		let networks = &page.state.networks;
		Part::Network(networks.iter().position(|n| n.name == name).unwrap())
	}

	#[test]
	fn sorts_and_merges() {
		let mut with = found("Home", 30, true, WPA2);
		with.connected = true;
		let saved = [Saved {
			profile: "Home".into(),
			auto: true,
		}];
		let list = merge(
			vec![
				found("", 99, false, WPA2),
				found("Far", 10, false, WPA2),
				found("Near", 95, false, WPA2),
				found("Home", 70, false, WPA2),
				with,
				found("Work", 20, true, WPA2),
			],
			&saved,
		);
		let names: Vec<_> = list.iter().map(|n| n.name.as_str()).collect();
		assert_eq!(names, ["Home", "Work", "Near", "Far"]);
		assert!(list[0].connected && list[0].auto && !list[1].auto);
		assert_eq!((list[0].bars, list[1].bars, list[3].bars), (3, 1, 1));
	}

	#[test]
	fn passwords() {
		assert!(check_password("1234567").is_err());
		assert!(check_password("12345678").is_ok());
		assert!(check_password(&"a".repeat(63)).is_ok());
		assert!(check_password(&"a".repeat(64)).is_ok());
		assert!(check_password(&"z".repeat(64)).is_err());
		assert!(check_password("zażółć gęślą").is_err());
	}

	#[test]
	fn profiles_survive_strange_names() {
		let xml = profile(b"<A&B>", WPA2, "\"'<&>pass", true, false);
		assert!(xml.contains("<hex>3C4126423E</hex><name>&lt;A&amp;B&gt;</name>"));
		assert!(xml.contains("<keyMaterial>&quot;&apos;&lt;&amp;&gt;pass</keyMaterial>"));
		assert!(xml.contains("<connectionMode>auto</connectionMode>"));
		let xml = profile(&[0xff, 0x07], Lock::Open, "", false, true);
		assert!(xml.contains("<hex>FF07</hex><name>\u{fffd}?</name>"));
		assert!(xml.contains("<nonBroadcast>true</nonBroadcast>"));
		assert!(xml.contains("<authentication>open</authentication><encryption>none"));
		assert!(!xml.contains("sharedKey") && !xml.contains("transitionMode"));
		assert!(
			profile(b"a", Lock::Password(Auth::Wpa3), "12345678", true, false)
				.contains("transitionMode")
		);
		assert!(profile(b"a", WPA2, &"a".repeat(64), true, false).contains("networkKey"));
	}

	#[test]
	fn joins_with_a_password() {
		let mut page = page();
		assert_eq!(page.press(at(&page, "Upstairs")), None);
		assert_eq!(
			(page.step, page.first_focus()),
			(Step::Password, Some(Part::Password))
		);
		page.password.insert("short");
		assert_eq!(page.press(Part::Go), None);
		assert!(page.error.is_some() && page.joining.is_none());
		page.password.insert(" no more");
		let Some(Ask::Join { profile, xml }) = page.press(Part::Go) else {
			panic!("doesn't join");
		};
		assert!(profile == "Upstairs" && xml.contains("short no more"));
		// Nothing twice.
		assert_eq!(page.press(Part::Go), None);
		page.not_joined("Home", Why::Password);
		assert!(page.joining.is_some());
		page.not_joined("Upstairs", Why::Password);
		assert_eq!((page.error, page.buttons().1), (Some(WRONG), "Try again"));
		assert_eq!(page.password.text(), "short no more");
		page.press(Part::Go);
		page.joined("Upstairs");
		assert_eq!(page.step, Step::List);
		assert_eq!(page.password.text(), "");
	}

	#[test]
	fn a_known_network_with_a_new_password() {
		let mut page = page();
		assert_eq!(
			page.press(at(&page, "Home")),
			Some(Ask::Connect("Home".into()))
		);
		page.not_joined("Home", Why::Password);
		assert_eq!((page.step, page.error), (Step::Password, Some(WRONG)));
		page.back();
		page.press(at(&page, "Home"));
		page.not_joined("Home", Why::Away);
		assert_eq!(page.step, Step::List);
		assert_eq!(page.detail(&page.state.networks[1]), "Couldn\u{2019}t join");
	}

	#[test]
	fn open_hidden_and_account() {
		let mut page = page();
		page.press(at(&page, "Kebab"));
		assert_eq!(page.step, Step::Open);
		assert!(matches!(page.press(Part::Go), Some(Ask::Join { .. })));
		page.not_joined("Kebab", Why::Other);
		page.press(Part::Cancel);
		page.press(at(&page, "eduroam"));
		assert_eq!((page.step, page.press(Part::Go)), (Step::Account, None));
		page.press(Part::Hidden);
		assert_eq!(page.press(Part::Go), None);
		assert_eq!(page.error, Some("It needs a name."));
		page.name.insert("secret");
		let Some(Ask::Join { xml, .. }) = page.press(Part::Go) else {
			panic!("doesn't join");
		};
		assert!(xml.contains(">open<") && xml.contains("<nonBroadcast>true"));
	}

	#[test]
	fn forgets_and_disconnects() {
		let mut page = page();
		assert_eq!(page.press(Part::Disconnect), Some(Ask::Disconnect));
		page.press(Part::Forget);
		assert_eq!(page.step, Step::Forget);
		assert_eq!(page.press(Part::Go), Some(Ask::Forget("Home 5G".into())));
		let (home, new) = (at(&page, "Home"), at(&page, "Upstairs"));
		let (Part::Network(home), Part::Network(new)) = (home, new) else {
			unreachable!()
		};
		page.ask_forget(new);
		assert_eq!(page.step, Step::List);
		page.ask_forget(home);
		assert_eq!(page.press(Part::Cancel), None);
		page.ask_forget(home);
		assert_eq!(page.press(Part::Go), Some(Ask::Forget("Home".into())));
	}

	#[test]
	fn tells_about_a_sign_in_page_after_joining() {
		let mut page = page();
		let with = |page: &Page, link| State {
			link,
			..page.state.clone()
		};
		// Not without being asked.
		page.update(with(&page, Link::SignIn));
		assert_eq!(page.step, Step::List);
		page.press(at(&page, "Home"));
		page.joined("Home");
		page.update(with(&page, Link::Unknown));
		page.update(with(&page, Link::SignIn));
		assert_eq!(page.step, Step::SignIn);
		assert_eq!(page.press(Part::Go), Some(Ask::OpenPage));
		page.press(Part::Card);
		page.update(with(&page, Link::Internet));
		assert_eq!(page.step, Step::List);
	}

	#[test]
	fn long_lists_scroll() {
		let mut page = page();
		for n in 0..30 {
			let new = found(&format!("n{n:02}"), 50, false, WPA2);
			page.state.networks.extend(merge(vec![new], &[]));
		}
		for part in page.choices() {
			page.reveal(part);
			let view = page.layout();
			assert!(view.layout.area(Target::Wifi(part)).is_some(), "{part:?}");
			assert!(view.layout.height <= MOST_HEIGHT && view.thumb.is_some());
		}
		page.scroll(100);
		let end = page.first;
		page.reveal(Part::Hidden);
		assert_eq!(page.first, end);
		page.scroll(-100);
		assert_eq!(page.first, 0);
		page.scroll(100);
		page.reveal(page.choices()[0]);
		assert_eq!(page.first, 0);
	}

	#[test]
	fn like_the_mockup() {
		let page = page();
		let view = page.layout();
		let place = |part| view.layout.area(Target::Wifi(part)).unwrap();
		assert_eq!(place(at(&page, "Home")).y, 197.0);
		assert_eq!(place(at(&page, "eduroam")).y, 281.0);
		assert!(view.thumb.is_none());
	}

	#[test]
	fn nothing_overlaps() {
		let mut page = page();
		for step in [
			Step::List,
			Step::Password,
			Step::Hidden,
			Step::Open,
			Step::Account,
			Step::NoInternet,
			Step::Forget,
		] {
			for error in [None, Some("no")] {
				(page.step, page.error) = (step, error);
				let layout = page.layout().layout;
				for (n, a) in layout.places.iter().enumerate() {
					let (a, h) = (a.area, layout.height);
					assert!(a.x >= 0.0 && a.x + a.w <= WIDTH && a.y + a.h <= h);
					for b in layout.places[n + 1..].iter().map(|p| p.area) {
						let apart = a.x + a.w <= b.x
							|| b.x + b.w <= a.x
							|| a.y + a.h <= b.y
							|| b.y + b.h <= a.y;
						assert!(apart, "{step:?}: {a:?} {b:?}");
					}
				}
			}
		}
	}

	#[test]
	fn without_permission() {
		let saved = [("A", false), ("B", true)].map(|(p, auto)| Saved {
			profile: p.into(),
			auto,
		});
		let mut page = page();
		page.state.access = Access::No;
		page.state.networks = only_saved(&saved, Some("B"));
		assert_eq!(page.connected().unwrap().name, "B");
		assert_eq!(page.lines()[0], Line::Note(Note::NoAccess));
		assert_eq!(page.choices(), [Part::Network(1), Part::Hidden]);
	}
}
