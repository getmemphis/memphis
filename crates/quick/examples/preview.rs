//! Quick settings with made-up devices, for `tools/preview.sh`.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/draw.rs"]
mod draw;
#[allow(dead_code)]
#[path = "../src/draw_bluetooth.rs"]
mod draw_bluetooth;
#[allow(dead_code)]
#[path = "../src/draw_wifi.rs"]
mod draw_wifi;
#[allow(dead_code)]
#[path = "../src/pieces.rs"]
mod pieces;

use memphis_core::{
	bar::{Battery, Volume},
	bluetooth::{self, Device},
	quick::{Layout, List, Power, Shown, Target, Tile},
	wifi::{Access, Auth, Found, Link, Lock, Page, Part, Saved, State, Why, merge, only_saved},
};
use memphis_ui::{
	Image,
	preview::{self, Look},
	sound::{Choice, Kind},
};
use windows::core::Result;

use draw::{TileView, View};

struct Scene {
	tiles: &'static [(Tile, bool, &'static str)],
	muted: bool,
	percent: u8,
	outputs: bool,
	laptop: bool,
	list: List,
	hover: Option<Target>,
	focus: Option<Target>,
}

const ALL: [(Tile, bool, &str); 4] = [
	(Tile::Wifi, true, "Home 5G"),
	(Tile::Bluetooth, true, "Headphones"),
	(Tile::DarkMode, false, "Off"),
	(Tile::StayAwake, false, "Off"),
];

const MOCKUP: Scene = Scene {
	tiles: &ALL,
	muted: false,
	percent: 64,
	outputs: true,
	laptop: true,
	list: List::Outputs,
	hover: None,
	focus: None,
};

fn main() -> Result<()> {
	let scenes = [
		("mockup", MOCKUP),
		(
			"desktop",
			Scene {
				tiles: &[(Tile::DarkMode, true, "On"), (Tile::StayAwake, true, "On")],
				outputs: false,
				laptop: false,
				percent: 3,
				list: List::None,
				hover: Some(Target::Tile(Tile::DarkMode)),
				focus: Some(Target::Volume),
				..MOCKUP
			},
		),
		(
			"power",
			Scene {
				muted: true,
				list: List::Power,
				hover: Some(Target::Power(Power::Sleep)),
				focus: Some(Target::Tile(Tile::Wifi)),
				..MOCKUP
			},
		),
		(
			"hover",
			Scene {
				percent: 100,
				hover: Some(Target::Output(1)),
				focus: Some(Target::PowerMenu),
				..MOCKUP
			},
		),
	];
	let draws: Vec<_> = scenes
		.iter()
		.map(|(name, scene)| (*name, move |look: &Look| show(look, scene)))
		.collect();
	let mut states: Vec<preview::State> = draws.iter().map(|(n, d)| (*n, d as _)).collect();
	let pages = wifi_pages();
	let pages: Vec<_> = pages
		.iter()
		.map(|(name, page, hover, focus)| {
			let draw = move |look: &Look| {
				let view = page.layout();
				let part = |p: &Option<Part>| p.map(Target::Wifi);
				preview::draw(look, draw::size(&view.layout), |canvas| {
					let (hover, focus) = (part(hover), part(focus));
					draw_wifi::draw(canvas, &look.theme, page, &view, hover, focus);
				})
			};
			(*name, draw)
		})
		.collect();
	states.extend(pages.iter().map(|(n, d)| (*n, d as _)));
	let pages = bluetooth_pages();
	let pages: Vec<_> = pages
		.iter()
		.map(|(name, page, hover, focus)| {
			let draw = move |look: &Look| {
				let view = page.layout();
				let part = |p: &Option<bluetooth::Part>| p.map(Target::Bluetooth);
				preview::draw(look, draw::size(&view.layout), |canvas| {
					let (hover, focus) = (part(hover), part(focus));
					draw_bluetooth::draw(canvas, &look.theme, page, &view, hover, focus);
				})
			};
			(*name, draw)
		})
		.collect();
	states.extend(pages.iter().map(|(n, d)| (*n, d as _)));
	preview::run(&states)
}

type Scenes = Vec<(&'static str, Page, Option<Part>, Option<Part>)>;

fn wifi_pages() -> Scenes {
	let wpa = Lock::Password(Auth::Wpa2);
	let found = |name: &str, quality, used: bool, lock| Found {
		ssid: name.into(),
		profile: used.then(|| name.into()),
		quality,
		lock,
		connected: name == "Home 5G",
	};
	let saved = |profile: &str, auto| Saved {
		profile: profile.into(),
		auto,
	};
	let saved = [
		saved("Home 5G", true),
		saved("Home", false),
		saved("eduroam", true),
	];
	let near = vec![
		found("Home 5G", 90, true, wpa),
		found("Home", 80, true, wpa),
		found("eduroam", 50, true, Lock::Account),
		found("Upstairs", 60, false, wpa),
		found("Kebab Corner Guest", 40, false, Lock::Open),
		found("printer-setup-4F", 10, false, wpa),
	];
	let state = State {
		access: Access::Yes,
		networks: merge(near.clone(), &saved),
		link: Link::Internet,
		speed: Some(412),
	};
	let page = |state: &State| {
		let mut page = Page::new(true);
		page.update(state.clone());
		page
	};
	let step = |name: &str| {
		let mut page = page(&state);
		let at = page.state.networks.iter().position(|n| n.name == name);
		page.press(Part::Network(at.unwrap_or(0)));
		page
	};
	let upstairs = Part::Network(3);
	let mut password = step("Upstairs");
	password.password.insert("correct-horse-battery");
	password.visible = true;
	let mut wrong = step("Upstairs");
	wrong.password.insert("correct-horse-battery");
	wrong.press(Part::Go);
	wrong.not_joined("Upstairs", Why::Password);
	let mut joining = step("Upstairs");
	joining
		.password
		.insert("correct-horse-battery staple and a lot more text");
	joining.password.select_all();
	joining.press(Part::Go);
	let mut hidden = page(&state);
	hidden.press(Part::Hidden);
	let mut forget = page(&state);
	forget.press(Part::Forget);
	let broken = |link| {
		let mut page = page(&State {
			link,
			..state.clone()
		});
		page.press(Part::Card);
		page
	};
	let mut many = near.clone();
	many.extend((0..12).map(|n| found(&format!("Neighbour {n}"), 50, false, wpa)));
	let many = page(&State {
		networks: merge(many, &saved),
		link: Link::NoInternet,
		..state.clone()
	});
	let denied = page(&State {
		access: Access::No,
		networks: only_saved(&saved, Some("Home 5G")),
		..state.clone()
	});
	let mut old = page(&state);
	old.state.networks[3].lock = Lock::Account;
	old.press(upstairs);
	vec![
		("wifi", page(&state), Some(upstairs), None),
		(
			"wifi-focus",
			page(&state),
			Some(Part::Disconnect),
			Some(Part::Network(4)),
		),
		("wifi-many", many, None, Some(Part::Card)),
		("wifi-denied", denied, None, None),
		("wifi-off", Page::new(false), None, Some(Part::Switch)),
		("step-password", password, None, Some(Part::Password)),
		("step-wrong", wrong, None, None),
		("step-joining", joining, None, Some(Part::Password)),
		("step-hidden", hidden, None, Some(Part::Name)),
		(
			"step-open",
			step("Kebab Corner Guest"),
			Some(Part::Go),
			None,
		),
		("step-account", old, None, None),
		("step-forget", forget, None, Some(Part::Go)),
		("step-no-internet", broken(Link::NoInternet), None, None),
		("step-sign-in", broken(Link::SignIn), None, None),
	]
}

type Things = Vec<(
	&'static str,
	bluetooth::Page,
	Option<bluetooth::Part>,
	Option<bluetooth::Part>,
)>;

fn bluetooth_pages() -> Things {
	use bluetooth::{Kind, Part, Step};
	let new = |name: &str, kind| Device {
		id: name.into(),
		name: name.into(),
		kind,
		..Device::default()
	};
	let paired = |name: &str, kind, connected, battery| Device {
		paired: true,
		connected,
		battery,
		sound: matches!(kind, Kind::Headphones | Kind::Speaker),
		playing: name == "Headphones",
		..new(name, kind)
	};
	let near = vec![
		paired("Headphones", Kind::Headphones, true, Some(70)),
		paired("Mouse", Kind::Mouse, true, Some(45)),
		paired("Controller", Kind::Controller, true, Some(12)),
		paired("Kitchen speaker", Kind::Speaker, false, None),
		paired("Phone", Kind::Phone, false, None),
		new("Keyboard K2", Kind::Keyboard),
		new("Living room TV", Kind::Tv),
	];
	let page = |devices: &[Device], looking| {
		let mut page = bluetooth::Page::new(true);
		page.update(bluetooth::State {
			devices: bluetooth::tidy(devices.to_vec()),
			looking,
		});
		page
	};
	let at = |page: &bluetooth::Page, name: &str| {
		let at = page.state.devices.iter().position(|d| d.name == name);
		Part::Device(at.unwrap_or(0))
	};
	let list = || page(&near, true);
	let pair = |name: &str, step| {
		let mut page = list();
		page.press(at(&page, name));
		page.asked(name, step);
		page
	};
	let not = |name: &str| {
		let mut page = list();
		page.press(at(&page, name));
		page.done(name, false);
		page
	};
	let mut busy = list();
	busy.press(at(&busy, "Keyboard K2"));
	let mut mouse = list();
	mouse.press(at(&mouse, "Mouse"));
	let mut forget = list();
	forget.press(at(&forget, "Controller"));
	forget.press(Part::Forget);
	let mut agreed = pair("Living room TV", Step::Compare("715024".into()));
	agreed.press(Part::Go);
	let mut off = list();
	off.press(Part::Switch);
	let phone = at(&list(), "Phone");
	vec![
		("things", list(), Some(phone), None),
		("things-pairing", busy, None, Some(phone)),
		("things-mouse", mouse, None, Some(Part::Forget)),
		("things-none", page(&[], false), None, None),
		("things-off", off, None, None),
		(
			"thing-type",
			pair("Keyboard K2", Step::Type("482913".into())),
			None,
			None,
		),
		(
			"thing-compare",
			pair("Living room TV", Step::Compare("715024".into())),
			None,
			Some(Part::Go),
		),
		("thing-agreed", agreed, None, None),
		("thing-away", not("Kitchen speaker"), None, None),
		("thing-not-paired", not("Living room TV"), None, None),
		("thing-forget", forget, Some(Part::Go), None),
	]
}

fn show(look: &Look, scene: &Scene) -> Result<Image> {
	let tiles: Vec<_> = (scene.tiles.iter())
		.map(|(tile, on, detail)| TileView {
			tile: *tile,
			on: *on,
			detail: detail.to_string(),
		})
		.collect();
	let output = |name: &str, kind, chosen| Choice {
		id: name.into(),
		name: name.into(),
		kind,
		chosen,
	};
	let mut outputs = vec![
		output("Headphones", Kind::Headphones, true),
		output("Speakers", Kind::Speakers, false),
		output("TV over HDMI", Kind::Screen, false),
	];
	if !scene.outputs {
		outputs.truncate(1);
	}
	let layout = Layout::new(&Shown {
		tiles: tiles.iter().map(|t| t.tile).collect(),
		volume: true,
		outputs: outputs.len(),
		brightness: scene.laptop,
		list: scene.list,
	});
	let view = View {
		theme: look.theme,
		layout: &layout,
		list: scene.list,
		tiles: &tiles,
		volume: Some(Volume {
			percent: scene.percent,
			muted: scene.muted,
		}),
		outputs: &outputs,
		brightness: scene.laptop.then_some(80),
		battery: scene.laptop.then_some(Battery {
			percent: 82,
			charging: false,
		}),
		seconds_left: Some(5 * 3600),
		hover: scene.hover,
		focus: scene.focus,
	};
	preview::draw(look, draw::size(&layout), |canvas| view.draw(canvas))
}
