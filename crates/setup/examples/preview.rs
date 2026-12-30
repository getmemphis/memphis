//! All pages of setup, for `tools/preview.sh`.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/draw.rs"]
mod draw;

use memphis_core::setup::{NoPoint, Options, Page, Target, wrap};
use memphis_ui::preview::{self, Look};

use draw::View;

fn main() -> windows::core::Result<()> {
	let license = wrap(include_str!("../../../LICENSE"), 50);
	let details = [
		r"mkdir %LOCALAPPDATA%\memphis",
		"copy memphis.exe",
		"copy memphis-update.exe",
	]
	.map(String::from);
	let shell = Options {
		as_shell: true,
		..Options::default()
	};
	let beside = Options::default();
	let base = |page, options| View {
		theme: Default::default(),
		page,
		removing: matches!(page, Page::Confirm | Page::Removing | Page::Gone),
		options,
		version: "0.5.0",
		folder: r"C:\Users\chloë\AppData\Local\memphis",
		problem: "",
		license: &license,
		scroll: 0,
		progress: 0.62,
		doing: "Copying files",
		details: Some(&details),
		now: true,
		keep_settings: true,
		hover: None,
		focus: None,
	};
	let views = [
		("welcome", base(Page::Welcome, &beside)),
		("license", base(Page::License, &beside)),
		("options", base(Page::Options, &beside)),
		(
			"options-shell",
			View {
				problem: "There is something else in that folder.",
				hover: Some(Target::StartMenu),
				focus: Some(Target::Folder),
				..base(Page::Options, &shell)
			},
		),
		("still-open", base(Page::StillOpen, &beside)),
		(
			"no-point",
			View {
				hover: Some(Target::Main),
				..base(Page::NoPoint(NoPoint::TurnedOff), &beside)
			},
		),
		("working", base(Page::Working, &beside)),
		(
			"failed",
			View {
				problem: "Couldn’t write memphis-wm.exe: the disk is full. Everything is back to how it was.",
				..base(Page::Failed, &beside)
			},
		),
		("done", base(Page::Done, &beside)),
		("done-shell", base(Page::Done, &shell)),
		(
			"confirm",
			View {
				progress: 0.0,
				..base(Page::Confirm, &beside)
			},
		),
		(
			"removing",
			View {
				doing: "Deleting files",
				..base(Page::Removing, &beside)
			},
		),
		("gone", base(Page::Gone, &beside)),
	];
	let draws: Vec<_> = views
		.iter()
		.map(|(name, view)| {
			(*name, move |look: &Look| {
				let view = View {
					theme: look.theme,
					..*view
				};
				preview::draw(look, draw::WINDOW, |canvas| view.draw(canvas))
			})
		})
		.collect();
	let states: Vec<preview::State> = draws.iter().map(|(n, d)| (*n, d as _)).collect();
	preview::run(&states)
}
