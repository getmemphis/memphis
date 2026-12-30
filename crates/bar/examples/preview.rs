//! The bar with made-up windows, for `tools/preview.sh`.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/draw.rs"]
mod draw;
#[allow(dead_code)]
#[path = "../src/popup.rs"]
mod popup;

use memphis_core::{
	bar::{Battery, HEIGHT, Network, Screen, Status, Target, Volume, Window},
	geometry, svg,
};
use memphis_ui::{
	Image, Size,
	preview::{self, Look},
};
use windows::core::Result;

use draw::{AppView, View};
use popup::Level;

/// The bar of a monitor that is 1280 wide.
const WIDTH: f32 = 1256.0;

const ICONS: [&str; 5] = [
	include_str!("../../../assets/icons/tile/terminal.svg"),
	include_str!("../../../assets/icons/tile/fonts.svg"),
	include_str!("../../../assets/icons/tile/sound.svg"),
	include_str!("../../../assets/icons/tile/language.svg"),
	include_str!("../../../assets/icons/tile/folder.svg"),
];

struct Scene {
	active: u8,
	used: &'static [u8],
	apps: usize,
	/// The rest gets letters.
	with_icons: usize,
	status: Status,
	hover: Option<Target>,
	focus: Option<Target>,
}

impl Default for Scene {
	fn default() -> Self {
		Self {
			active: 1,
			used: &[1, 2, 3],
			apps: 5,
			with_icons: 5,
			status: Status {
				network: Network::Wifi,
				volume: Some(Volume {
					percent: 64,
					muted: false,
				}),
				battery: Some(Battery {
					percent: 82,
					charging: false,
				}),
			},
			hover: None,
			focus: None,
		}
	}
}

fn main() -> Result<()> {
	let desktop = Status {
		network: Network::Cable,
		battery: None,
		..Scene::default().status
	};
	let muted = Status {
		volume: Some(Volume {
			percent: 64,
			muted: true,
		}),
		..desktop
	};
	let scenes = [
		("mockup", Scene::default()),
		(
			"desktop",
			Scene {
				status: desktop,
				with_icons: 3,
				hover: Some(Target::App(1)),
				..Scene::default()
			},
		),
		(
			"muted",
			Scene {
				status: muted,
				hover: Some(Target::Status),
				focus: Some(Target::App(2)),
				..Scene::default()
			},
		),
		(
			"empty",
			Scene {
				active: 4,
				used: &[],
				apps: 0,
				status: Status::default(),
				hover: Some(Target::Launcher),
				..Scene::default()
			},
		),
		(
			"full",
			Scene {
				active: 9,
				used: &[1, 2, 3, 4, 5, 6, 7, 8, 9],
				apps: 30,
				hover: Some(Target::Workspace(3)),
				focus: Some(Target::Workspace(9)),
				..Scene::default()
			},
		),
	];
	let volume = |percent, muted| {
		move |look: &Look| {
			preview::draw(look, popup::SIZE, |canvas| {
				let level = Level::Volume(Volume { percent, muted }, "Headphones");
				popup::draw(canvas, &look.theme, &level);
			})
		}
	};
	let brightness = |percent| {
		move |look: &Look| {
			preview::draw(look, popup::SIZE, |canvas| {
				popup::draw(canvas, &look.theme, &Level::Brightness(percent));
			})
		}
	};
	let (low, high, top) = (brightness(0), brightness(80), brightness(100));
	let (some, all, none) = (volume(64, false), volume(100, false), volume(64, true));
	let draws: Vec<_> = scenes
		.iter()
		.map(|(name, scene)| (*name, move |look: &Look| show(look, scene)))
		.collect();
	let mut states: Vec<preview::State> = draws.iter().map(|(n, d)| (*n, d as _)).collect();
	states.extend([
		("volume", &some as _),
		("volume-full", &all as _),
		("volume-muted", &none as _),
		("brightness", &high as _),
		("brightness-low", &low as _),
		("brightness-full", &top as _),
	]);
	preview::run(&states)
}

fn show(look: &Look, scene: &Scene) -> Result<Image> {
	let window = |(i, n): (usize, &u8)| Window {
		id: i as isize,
		workspace: *n,
		focused: false,
	};
	let screen = Screen {
		id: 1,
		bounds: geometry::Rect::new(0, 0, 1280, 800),
		dpi: 96,
		active: scene.active,
		focused: true,
		covered: false,
		windows: scene.used.iter().enumerate().map(window).collect(),
	};
	let icons = ICONS.map(|icon| {
		let tile = svg::tile(icon).expect("a valid icon");
		let size = Size { w: 36.0, h: 36.0 };
		preview::draw(look, size, |canvas| {
			canvas.tile(&tile, (0.0, 0.0), 36.0, &look.theme, look.theme.text);
		})
	});
	let icons = icons.into_iter().collect::<Result<Vec<_>>>()?;
	let apps: Vec<_> = (0..scene.apps)
		.map(|i| AppView {
			name: ["Notepad", "steam", "discord"][i % 3],
			icon: icons.get(i).filter(|_| i < scene.with_icons),
			focused: i == 0,
		})
		.collect();
	let view = View {
		theme: look.theme,
		screen: &screen,
		apps: &apps,
		status: scene.status,
		time: "03:24",
		date: "30 Dec",
		hover: scene.hover,
		open: false,
		focus: scene.focus,
	};
	let size = Size {
		w: WIDTH,
		h: HEIGHT as f32,
	};
	preview::draw(look, size, |canvas| view.draw(canvas, WIDTH))
}
