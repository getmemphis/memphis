//! Quick settings with made-up devices, for `tools/preview.sh`.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/draw.rs"]
mod draw;

use memphis_core::{
	bar::{Battery, Volume},
	quick::{Layout, List, Power, Shown, Target, Tile},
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
	let states: Vec<preview::State> = draws.iter().map(|(n, d)| (*n, d as _)).collect();
	preview::run(&states)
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
