//! The launcher with made-up results, for `tools/preview.sh`.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/panel.rs"]
mod panel;

use std::collections::HashMap;

use memphis_core::launcher::{
	Entry, Group, Icon, Mode,
	field::Field,
	list::List,
	sum::{Sum, solve},
};
use memphis_ui::{
	Image,
	preview::{self, Look},
};
use windows::core::Result;

use panel::{Layout, View};

fn main() -> Result<()> {
	preview::run(&[
		("results", &|look| show(look, "no", results(), 0, None)),
		("scrolled", &|look| show(look, "no", results(), 7, None)),
		("nothing", &|look| show(look, "qwertz", Vec::new(), 0, None)),
		("long", &|look| {
			show(look, &"long text ".repeat(9), long(), 0, None)
		}),
		("run", &|look| show(look, ">notepad", run(), 0, None)),
		("sum", &|look| show(look, "=1234*5.5", Vec::new(), 0, None)),
		("power", &|look| show(look, ":", power(), 1, None)),
		("hint", &|look| {
			show(look, "no", results(), 0, Some("Some files are missing"))
		}),
	])
}

fn show(
	look: &Look,
	text: &str,
	entries: Vec<Entry>,
	down: isize,
	hint: Option<&str>,
) -> Result<Image> {
	let layout = Layout::on(&look.screen);
	let mut field = Field::default();
	field.insert(text);
	let mut list = List::new(layout.rows);
	list.add(0, entries);
	list.step(down);
	let (mode, rest) = Mode::of(text);
	let sum = match mode {
		Mode::Sum => solve(rest),
		_ => Sum::Unfinished,
	};
	let view = View {
		theme: look.theme,
		field: &field,
		mode,
		list: &list,
		sum: &sum,
		empty: "Nothing found",
		hint,
		icons: &HashMap::new(),
	};
	preview::draw(look, layout.size(&view), |canvas| {
		layout.draw(canvas, &view);
	})
}

fn entry(name: &str, detail: &str, icon: Icon, matched: &[usize]) -> Entry {
	Entry {
		id: name.into(),
		name: name.into(),
		detail: detail.into(),
		icon,
		group: Group::Apps,
		matched: matched.into(),
		score: 0,
	}
}

fn results() -> Vec<Entry> {
	let app = |name, matched: &[usize]| entry(name, "App", Icon::App(String::new()), matched);
	vec![
		app("Notepad", &[0, 1]),
		entry("Nova Drift", "Steam", Icon::Tile("gamepad"), &[0, 1]),
		entry("notes", "Documents", Icon::Tile("folder"), &[0, 1]),
		app("Night light", &[0]),
		app("Sticky Notes", &[7, 8]),
		app("Snipping Tool", &[1, 10]),
		app("Phone Link", &[3]),
		app("Sound Recorder", &[3, 10]),
	]
}

fn long() -> Vec<Entry> {
	let name = "A really long file name that goes on and on until it can't fit anymore.txt";
	let detail = "Documents\\projects\\with\\a\\deep\\folder\\in\\another\\deep\\folder";
	vec![entry(name, detail, Icon::Tile("folder"), &[2, 3, 4])]
}

fn run() -> Vec<Entry> {
	vec![entry("notepad", "Run", Icon::Tile("terminal"), &[])]
}

fn power() -> Vec<Entry> {
	let tile = |name, icon| entry(name, "", Icon::Tile(icon), &[]);
	vec![
		tile("Sleep", "sleep"),
		tile("Sign out", "sign-out"),
		tile("Restart", "restart"),
		tile("Shut down", "power"),
	]
}
