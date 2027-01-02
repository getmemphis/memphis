//! The bar with made-up windows, for `tools/preview.sh`.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/draw.rs"]
mod draw;
#[allow(dead_code)]
#[path = "../src/grid.rs"]
mod grid;
#[allow(dead_code)]
#[path = "../src/popup.rs"]
mod popup;

use memphis_core::{
	bar::{self, Battery, HEIGHT, Network, Screen, Status, Target, Volume, Window},
	geometry, svg,
	tray::Grid,
};
use memphis_ui::{
	Image, Size,
	preview::{self, Look},
};
use windows::core::Result;

use draw::{AppView, TrayView, View};
use grid::IconView;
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
	/// On the bar, and whether there are more.
	tray: (usize, bool),
	open: bool,
	/// Something is dragged to the second place.
	dragging: bool,
	dots: bool,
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
			tray: (0, false),
			open: false,
			dragging: false,
			dots: false,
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
			"tray",
			Scene {
				tray: (2, true),
				dots: true,
				hover: Some(Target::Kept(1)),
				..Scene::default()
			},
		),
		(
			"tray-open",
			Scene {
				tray: (0, true),
				open: true,
				status: desktop,
				..Scene::default()
			},
		),
		(
			"dragging",
			Scene {
				tray: (2, true),
				open: true,
				dragging: true,
				status: desktop,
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
	let icons = |count, hover| move |look: &Look| show_grid(look, count, hover, None);
	let dragged = |look: &Look| show_grid(look, 6, None, Some(2));
	let nothing = |look: &Look| show_grid(look, 0, None, None);
	let (one, six, many) = (icons(1, None), icons(6, Some(0)), icons(20, Some(7)));
	let label = |name, rest| move |look: &Look| show_label(look, name, rest);
	let short = label("That one game", "downloading, 38%");
	let long = label(
		"Backup",
		"last ran yesterday at 23:45, 12 of 4096 files were skipped because something else was using them",
	);
	let alone = label("Discord", "");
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
		("grid-1", &one as _),
		("grid-6", &six as _),
		("grid-20", &many as _),
		("grid-dragging", &dragged as _),
		("grid-empty", &nothing as _),
		("label", &short as _),
		("label-long", &long as _),
		("label-name", &alone as _),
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
	let pictures = pictures(look)?;
	let mut kept: Vec<_> = (0..scene.tray.0).map(|i| icon(&pictures, i)).collect();
	kept.iter_mut().for_each(|icon| icon.dot = scene.dots);
	let mut view = View {
		theme: look.theme,
		screen: &screen,
		apps: &apps,
		tray: TrayView {
			kept: &kept,
			more: scene.tray.1,
			dot: scene.dots,
			open: scene.open,
			scale: look.screen.scale(),
			gap: None,
		},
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
	preview::draw(look, size, |canvas| {
		if scene.dragging {
			let places = view.places(canvas, WIDTH);
			let second = places.iter().find(|p| p.target == Target::Kept(1));
			view.tray.gap = second.and_then(|p| bar::gap(&places, p.x)).map(|g| g.1);
		}
		view.draw(canvas, WIDTH);
	})
}

/// Like the ones apps have, 16 pixels wide whatever the scaling.
fn pictures(look: &Look) -> Result<Vec<Image>> {
	let wide = 16.0 / look.screen.scale();
	(ICONS.iter())
		.map(|icon| {
			let tile = svg::tile(icon).expect("a valid icon");
			preview::draw(look, Size { w: wide, h: wide }, |canvas| {
				canvas.tile(&tile, (0.0, 0.0), wide, &look.theme, look.theme.text);
			})
		})
		.collect()
}

/// One of them has no picture.
fn icon(pictures: &[Image], at: usize) -> IconView<'_> {
	IconView {
		name: "steam",
		image: pictures.get(at % (pictures.len() + 1)),
		away: false,
		dot: at.is_multiple_of(3),
	}
}

fn show_grid(
	look: &Look,
	count: usize,
	hover: Option<usize>,
	away: Option<usize>,
) -> Result<Image> {
	let pictures = pictures(look)?;
	let mut icons: Vec<_> = (0..count).map(|i| icon(&pictures, i)).collect();
	if let Some(away) = away {
		icons[away].away = true;
	}
	let (grid, scale) = (Grid::of(count), look.screen.scale());
	preview::draw(look, grid::size(&grid), |canvas| {
		let focus = (count > 6).then_some(4);
		grid::draw(canvas, &look.theme, scale, &grid, &icons, hover, focus);
	})
}

fn show_label(look: &Look, name: &str, rest: &str) -> Result<Image> {
	let mut width = 0.0;
	let any = Size { w: 1.0, h: 1.0 };
	preview::draw(look, any, |canvas| {
		width = grid::label_width(canvas, name, rest).min(500.0);
	})?;
	let size = Size {
		w: width,
		h: grid::LABEL_HEIGHT,
	};
	preview::draw(look, size, |canvas| {
		grid::draw_label(canvas, &look.theme, width, name, rest);
	})
}
