use std::path::PathBuf;

use kdl::{KdlDocument, KdlNode, KdlValue};

use sha2::{Digest, Sha256};

use crate::{
	desktop::{Action, WORKSPACES},
	strip::{Side, Width},
	wallpaper::{OURS, Wallpaper},
};

/// Written when there is no config yet, and used for whatever one leaves out.
pub const DEFAULT: &str = include_str!("default.kdl");

/// SHA-256 of the defaults of 0.2.0, 0.3.0, 0.4.0 and a 0.5.0 without wallpaper.
const OLD_DEFAULTS: [[u8; 32]; 4] = [
	[
		0x29, 0x88, 0xea, 0xb1, 0x6b, 0x3f, 0xe1, 0xc6, 0x45, 0x7b, 0x05, 0x21, 0x06, 0xa5, 0xef,
		0x95, 0x96, 0x0f, 0xa6, 0xbc, 0x82, 0xd7, 0xac, 0x6b, 0x6d, 0x63, 0x3a, 0x4b, 0x36, 0x84,
		0x6c, 0xe3,
	],
	[
		0xeb, 0x4a, 0x92, 0xc9, 0x92, 0x8c, 0xaa, 0xa4, 0xe4, 0x40, 0x05, 0x06, 0x10, 0x20, 0xeb,
		0x0e, 0x94, 0x6e, 0x12, 0x8a, 0xe0, 0x95, 0x5d, 0x18, 0xd0, 0x33, 0x92, 0x10, 0x9f, 0xfd,
		0x28, 0x92,
	],
	[
		0xa2, 0x11, 0x21, 0xdf, 0x5b, 0x1e, 0x41, 0x08, 0xb1, 0xdb, 0x40, 0x89, 0x57, 0xc2, 0x6e,
		0x38, 0x21, 0x8d, 0x4a, 0xc2, 0x8f, 0x37, 0xbd, 0x2a, 0x44, 0x6d, 0xe3, 0x7a, 0x9f, 0x9b,
		0xa8, 0x4b,
	],
	[
		0xc8, 0x15, 0x68, 0xec, 0xb5, 0x45, 0xea, 0x98, 0x98, 0x93, 0xbf, 0xd4, 0x89, 0x13, 0x43,
		0x73, 0x22, 0xe4, 0x7e, 0x36, 0x94, 0x4c, 0x6a, 0x04, 0xa7, 0xf9, 0xa1, 0x51, 0x03, 0xed,
		0x19, 0xe1,
	],
];

const MAX_PIXELS: i32 = 10_000;

/// A key with its modifiers. `key` is a Windows virtual key code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
	pub ctrl: bool,
	pub shift: bool,
	pub alt: bool,
	pub win: bool,
	pub key: u16,
}

#[derive(Clone, Debug)]
pub struct Bind {
	/// As written in the config, for messages.
	pub text: String,
	pub keys: Keys,
	pub action: Action,
}

#[derive(Clone, Debug)]
pub struct FloatRule {
	pub app: String,
	pub title: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
	pub new_window: Width,
	pub gaps: i32,
	/// Windows narrower than this float, in pixels at 100% scaling.
	pub float_below: i32,
	pub float_rules: Vec<FloatRule>,
	pub binds: Vec<Bind>,
	pub launcher: LauncherConfig,
	pub bar: ShowBar,
	pub wallpaper: Wallpaper,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowBar {
	/// If Windows' own taskbar isn't there.
	#[default]
	Auto,
	On,
	Off,
}

impl ShowBar {
	pub fn is_shown(self, as_shell: bool) -> bool {
		self == Self::On || self == Self::Auto && as_shell
	}
}

#[derive(Clone, Debug)]
pub struct LauncherConfig {
	/// Remember what was opened.
	pub history: bool,
	/// Searched besides the user's own folders.
	pub folders: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct ConfigError {
	pub line: usize,
	pub message: String,
}

/// The new defaults, if `text` is an old default that was never edited.
pub fn upgraded(text: &str) -> Option<&'static str> {
	OLD_DEFAULTS
		.contains(&Sha256::digest(text).into())
		.then_some(DEFAULT)
}

/// What float rules look at.
#[derive(Clone, Debug)]
pub struct WindowInfo {
	pub app: String,
	pub title: String,
	pub width: i32,
	pub dpi: u32,
	pub resizable: bool,
	pub dialog: bool,
}

/// A mistake at a byte offset, before that is turned into a line.
struct Mistake {
	at: usize,
	message: String,
}

type Parsed<T> = Result<T, Mistake>;

fn mistake<T>(node: &KdlNode, message: impl Into<String>) -> Parsed<T> {
	Err(Mistake {
		at: node.name().span().offset(),
		message: message.into(),
	})
}

impl Config {
	pub fn parse(text: &str) -> Result<Self, ConfigError> {
		let text = text.trim_start_matches('\u{feff}');
		let in_line = |e: Mistake| ConfigError {
			line: 1 + text.bytes().take(e.at).filter(|b| *b == b'\n').count(),
			message: e.message,
		};
		let own = document(text).map_err(in_line)?;
		let config = read(&own).map_err(in_line)?;
		Ok(config)
	}

	pub fn floats(&self, window: &WindowInfo) -> bool {
		let small = window.width < self.float_below * window.dpi as i32 / 96;
		let listed = self.float_rules.iter().any(|rule| {
			let title = rule.title.as_deref().unwrap_or("*");
			matches(&rule.app, &window.app) && matches(title, &window.title)
		});
		window.dialog || !window.resizable || small || listed
	}
}

fn document(text: &str) -> Parsed<KdlDocument> {
	KdlDocument::parse_v2(text).map_err(|e| {
		let first = e.diagnostics.iter().min_by_key(|d| d.span.offset());
		Mistake {
			at: first.map_or(0, |d| d.span.offset()),
			message: first
				.and_then(|d| d.message.clone().or(d.label.clone()))
				.unwrap_or("this isn't valid KDL".into()),
		}
	})
}

fn read(doc: &KdlDocument) -> Parsed<Config> {
	let mut config = Config {
		new_window: Width::Half,
		gaps: 10,
		float_below: 300,
		float_rules: Vec::new(),
		binds: Vec::new(),
		launcher: LauncherConfig {
			history: true,
			folders: Vec::new(),
		},
		bar: ShowBar::default(),
		wallpaper: Wallpaper::default(),
	};
	let mut mod_key = "Alt";
	let mut binds = None;
	let mut seen: Vec<&str> = Vec::new();
	for node in doc.nodes() {
		let name = node.name().value();
		if seen.contains(&name) {
			return mistake(node, format!("there is already a \"{name}\" above"));
		}
		seen.push(name);
		match name {
			"mod-key" => {
				mod_key = one_string(node)?;
				if !["Alt", "Win"].contains(&mod_key) {
					return mistake(node, "mod-key must be \"Alt\" or \"Win\"");
				}
			}
			"layout" => read_layout(node, &mut config)?,
			"float" => read_float(node, &mut config)?,
			"launcher" => read_launcher(node, &mut config.launcher)?,
			"bar" => read_bar(node, &mut config.bar)?,
			"wallpaper" => {
				let text = one_string(node)?;
				config.wallpaper = match Wallpaper::parse(text) {
					Some(wallpaper) => wallpaper,
					None => {
						let names = OURS.join(", ");
						return mistake(
							node,
							format!(
								"wallpaper must be \"windows\", the whole path of a picture, or one of these: {names}"
							),
						);
					}
				};
			}
			"binds" => binds = Some(node),
			_ => return mistake(node, format!("there is no setting called \"{name}\"")),
		}
	}
	config.binds = match binds {
		Some(node) => read_binds(node, mod_key)?,
		None => {
			let defaults = document(DEFAULT)?;
			let node = defaults.get("binds").expect("the default config has binds");
			read_binds(node, mod_key)?
		}
	};
	Ok(config)
}

fn read_launcher(section: &KdlNode, launcher: &mut LauncherConfig) -> Parsed<()> {
	for node in children(section)? {
		match node.name().value() {
			"history" => {
				let value = single(node)?;
				launcher.history = match (value.as_string(), value.as_bool()) {
					(Some("on"), _) | (_, Some(true)) => true,
					(Some("off"), _) | (_, Some(false)) => false,
					_ => return mistake(node, "history must be on or off"),
				};
			}
			"folder" => launcher.folders.push(one_string(node)?.into()),
			name => return mistake(node, format!("launcher has no setting called \"{name}\"")),
		}
	}
	Ok(())
}

fn read_bar(section: &KdlNode, bar: &mut ShowBar) -> Parsed<()> {
	for node in children(section)? {
		match node.name().value() {
			"show" => {
				let value = single(node)?;
				*bar = match (value.as_string(), value.as_bool()) {
					(Some("auto"), _) => ShowBar::Auto,
					(Some("on"), _) | (_, Some(true)) => ShowBar::On,
					(Some("off"), _) | (_, Some(false)) => ShowBar::Off,
					_ => return mistake(node, "show must be \"auto\", \"on\" or \"off\""),
				};
			}
			name => return mistake(node, format!("bar has no setting called \"{name}\"")),
		}
	}
	Ok(())
}

fn read_layout(section: &KdlNode, config: &mut Config) -> Parsed<()> {
	for node in children(section)? {
		match node.name().value() {
			"gaps" => config.gaps = pixels(node, single(node)?)?,
			"new-window" => {
				config.new_window = match one_string(node)? {
					"third" => Width::Third,
					"half" => Width::Half,
					"two-thirds" => Width::TwoThirds,
					"full" => Width::Full,
					_ => {
						return mistake(
							node,
							"new-window must be \"third\", \"half\", \"two-thirds\" or \"full\"",
						);
					}
				}
			}
			name => return mistake(node, format!("layout has no setting called \"{name}\"")),
		}
	}
	Ok(())
}

fn read_float(section: &KdlNode, config: &mut Config) -> Parsed<()> {
	for node in children(section)? {
		let (mut plain, mut named) = (Vec::new(), Vec::new());
		for entry in node.entries() {
			match entry.name() {
				None => plain.push(entry.value()),
				Some(name) => named.push((name.value(), entry.value())),
			}
		}
		match node.name().value() {
			"smaller-than" => match (&plain[..], &named[..]) {
				([], [("width", value)]) => config.float_below = pixels(node, value)?,
				_ => return mistake(node, "write it like this: smaller-than width=300"),
			},
			"app" => {
				let app = match plain[..] {
					[app] => app.as_string(),
					_ => None,
				};
				let title = match named[..] {
					[] => Some(None),
					[("title", title)] => title.as_string().map(Some),
					_ => None,
				};
				let (Some(app), Some(title)) = (app, title) else {
					return mistake(node, "write it like this: app \"name.exe\" title=\"text*\"");
				};
				config.float_rules.push(FloatRule {
					app: app.into(),
					title: title.map(Into::into),
				});
			}
			name => return mistake(node, format!("float has no setting called \"{name}\"")),
		}
	}
	Ok(())
}

fn read_binds(section: &KdlNode, mod_key: &str) -> Parsed<Vec<Bind>> {
	let mut binds: Vec<Bind> = Vec::new();
	for node in children(section)? {
		let text = node.name().value();
		let keys = read_keys(node, mod_key)?;
		if let Some(other) = binds.iter().find(|b| b.keys == keys) {
			return mistake(
				node,
				format!("{text} is the same shortcut as {}", other.text),
			);
		}
		let [action] = node.children().map_or(&[][..], |c| c.nodes()) else {
			return mistake(node, format!("{text} needs exactly one action"));
		};
		binds.push(Bind {
			text: text.into(),
			keys,
			action: read_action(action)?,
		});
	}
	Ok(binds)
}

fn read_keys(node: &KdlNode, mod_key: &str) -> Parsed<Keys> {
	let text = node.name().value();
	let mut parts: Vec<_> = text.split('+').collect();
	let last = parts.pop().unwrap_or_default();
	let mut keys = Keys::default();
	for part in parts {
		let part = if part.eq_ignore_ascii_case("mod") {
			mod_key
		} else {
			part
		};
		match part.to_ascii_lowercase().as_str() {
			"ctrl" => keys.ctrl = true,
			"shift" => keys.shift = true,
			"alt" => keys.alt = true,
			"win" => keys.win = true,
			_ => {
				return mistake(
					node,
					format!("\"{part}\" isn't Mod, Ctrl, Shift, Alt or Win"),
				);
			}
		}
	}
	let Some(key) = key_code(last) else {
		return mistake(node, format!("there is no key called \"{last}\""));
	};
	keys.key = key;
	let is_f_key = (0x70..0x7c).contains(&key);
	if !(keys.ctrl || keys.alt || keys.win || is_f_key) {
		return mistake(node, format!("{text} needs Mod, Ctrl, Alt or Win"));
	}
	Ok(keys)
}

fn key_code(name: &str) -> Option<u16> {
	let name = name.to_ascii_uppercase();
	if let [c @ (b'A'..=b'Z' | b'0'..=b'9')] = name.as_bytes() {
		return Some(u16::from(*c));
	}
	if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
		return (1..=12).contains(&n).then_some(0x6f + n);
	}
	Some(match name.as_str() {
		"BACKSPACE" => 0x08,
		"TAB" => 0x09,
		"ENTER" => 0x0d,
		"ESCAPE" => 0x1b,
		"SPACE" => 0x20,
		"PAGEUP" => 0x21,
		"PAGEDOWN" => 0x22,
		"END" => 0x23,
		"HOME" => 0x24,
		"LEFT" => 0x25,
		"UP" => 0x26,
		"RIGHT" => 0x27,
		"DOWN" => 0x28,
		"INSERT" => 0x2d,
		"DELETE" => 0x2e,
		"EQUAL" => 0xbb,
		"COMMA" => 0xbc,
		"MINUS" => 0xbd,
		"PERIOD" => 0xbe,
		_ => return None,
	})
}

fn read_action(node: &KdlNode) -> Parsed<Action> {
	let name = node.name().value();
	match name {
		"spawn" => {
			let words = node.entries().iter().map(|e| match e.name() {
				None => e.value().as_string().map(String::from),
				Some(_) => None,
			});
			return match words.collect::<Option<Vec<_>>>() {
				Some(words) if !words.is_empty() => Ok(Action::Spawn(words)),
				_ => mistake(
					node,
					"write it like this: spawn \"program.exe\" \"argument\"",
				),
			};
		}
		"focus-workspace" => return Ok(Action::FocusWorkspace(workspace(node)?)),
		"move-column-to-workspace" => return Ok(Action::MoveColumnToWorkspace(workspace(node)?)),
		_ => (),
	}
	let action = match name {
		"open-launcher" => Action::OpenLauncher,
		"focus-bar" => Action::FocusBar,
		"open-quick-settings" => Action::OpenQuickSettings,
		"close-window" => Action::CloseWindow,
		"fullscreen-window" => Action::FullscreenWindow,
		"maximize-column" => Action::MaximizeColumn,
		"toggle-window-floating" => Action::ToggleWindowFloating,
		"switch-column-width" => Action::SwitchColumnWidth,
		"focus-column-left" => Action::FocusColumn(Side::Left),
		"focus-column-right" => Action::FocusColumn(Side::Right),
		"move-column-left" => Action::MoveColumn(Side::Left),
		"move-column-right" => Action::MoveColumn(Side::Right),
		"focus-workspace-up" => Action::FocusWorkspaceUp,
		"focus-workspace-down" => Action::FocusWorkspaceDown,
		"focus-monitor-left" => Action::FocusMonitor(Side::Left),
		"focus-monitor-right" => Action::FocusMonitor(Side::Right),
		"move-column-to-monitor-left" => Action::MoveColumnToMonitor(Side::Left),
		"move-column-to-monitor-right" => Action::MoveColumnToMonitor(Side::Right),
		"quit" => Action::Quit,
		_ => return mistake(node, format!("there is no action called \"{name}\"")),
	};
	if !node.entries().is_empty() {
		return mistake(node, format!("{name} takes nothing after it"));
	}
	Ok(action)
}

fn workspace(node: &KdlNode) -> Parsed<u8> {
	let number = single(node)?.as_integer();
	match number.and_then(|n| u8::try_from(n).ok()) {
		Some(n) if (1..=WORKSPACES).contains(&n) => Ok(n),
		_ => mistake(node, format!("workspaces go from 1 to {WORKSPACES}")),
	}
}

fn children(section: &KdlNode) -> Parsed<&[KdlNode]> {
	if !section.entries().is_empty() {
		let name = section.name().value();
		return mistake(section, format!("{name} settings go between {{ and }}"));
	}
	Ok(section.children().map_or(&[], |c| c.nodes()))
}

/// The one plain value after a name.
fn single(node: &KdlNode) -> Parsed<&KdlValue> {
	match node.entries() {
		[entry] if entry.name().is_none() => Ok(entry.value()),
		_ => mistake(
			node,
			format!("{} needs exactly one value", node.name().value()),
		),
	}
}

fn one_string(node: &KdlNode) -> Parsed<&str> {
	match single(node)?.as_string() {
		Some(text) => Ok(text),
		None => mistake(
			node,
			format!("{} needs text in quotes", node.name().value()),
		),
	}
}

fn pixels(node: &KdlNode, value: &KdlValue) -> Parsed<i32> {
	match value.as_integer().and_then(|n| i32::try_from(n).ok()) {
		Some(n) if (0..=MAX_PIXELS).contains(&n) => Ok(n),
		_ => mistake(
			node,
			format!(
				"{} needs a number from 0 to {MAX_PIXELS}",
				node.name().value()
			),
		),
	}
}

/// Ignores case. `*` stands for any text.
fn matches(pattern: &str, text: &str) -> bool {
	let (pattern, text) = (pattern.to_lowercase(), text.to_lowercase());
	let Some((start, rest)) = pattern.split_once('*') else {
		return pattern == text;
	};
	let Some(mut text) = text.strip_prefix(start) else {
		return false;
	};
	let mut parts: Vec<_> = rest.split('*').collect();
	let end = parts.pop().unwrap_or_default();
	for part in parts {
		let Some(at) = text.find(part) else {
			return false;
		};
		text = &text[at + part.len()..];
	}
	text.ends_with(end)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn parse(text: &str) -> Config {
		Config::parse(text).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
	}

	fn bind(text: &str) -> Bind {
		parse(&format!("binds {{\n{text}\n}}")).binds.remove(0)
	}

	fn window() -> WindowInfo {
		WindowInfo {
			app: "Discord.exe".into(),
			title: "Discord Updater".into(),
			width: 800,
			dpi: 96,
			resizable: true,
			dialog: false,
		}
	}

	#[test]
	fn default_config_parses_with_36_binds() {
		let config = parse(DEFAULT);
		assert_eq!(config.binds.len(), 38);
		assert_eq!(config.new_window, Width::Half);
		assert_eq!(config.gaps, 10);
		assert_eq!(config.float_below, 300);
		assert!(config.float_rules.is_empty());
	}

	#[test]
	fn launcher_settings() {
		assert_eq!(
			bind("Mod+D { open-launcher; }").action,
			Action::OpenLauncher
		);
		assert!(
			parse(DEFAULT)
				.binds
				.iter()
				.any(|b| b.action == Action::OpenLauncher)
		);
		for text in ["", DEFAULT] {
			let launcher = parse(text).launcher;
			assert!(launcher.history && launcher.folders.is_empty());
		}
		let own = parse("launcher {\n history off\n folder \"D:\\\\stuff\"\n folder \"E:\\\\\"\n}")
			.launcher;
		assert!(!own.history);
		assert_eq!(own.folders, ["D:\\stuff", "E:\\"].map(PathBuf::from));
		assert!(parse("launcher {\n history #true\n}").launcher.history);
		for (text, line) in [
			("launcher {\n history maybe\n}", 2),
			("launcher {\n\n sound on\n}", 3),
			("binds {\n Mod+D { open-launcher 1; }\n}", 2),
		] {
			assert_eq!(Config::parse(text).unwrap_err().line, line, "{text}");
		}
	}

	#[test]
	fn bar_settings() {
		for text in ["", "bar {\n}", DEFAULT] {
			assert_eq!(parse(text).bar, ShowBar::Auto);
		}
		assert_eq!(parse("bar {\n show on\n}").bar, ShowBar::On);
		assert_eq!(parse("bar {\n show #false\n}").bar, ShowBar::Off);
		for (text, line) in [
			("bar {\n show \"sometimes\"\n}", 2),
			("bar {\n\n edge \"top\"\n}", 3),
		] {
			assert_eq!(Config::parse(text).unwrap_err().line, line, "{text}");
		}
		assert!(ShowBar::Auto.is_shown(true) && !ShowBar::Auto.is_shown(false));
		assert!(ShowBar::On.is_shown(false) && !ShowBar::Off.is_shown(true));
	}

	#[test]
	fn wallpapers() {
		for text in ["", DEFAULT] {
			assert_eq!(parse(text).wallpaper, Wallpaper::Ours("arches"));
		}
		let path = parse("wallpaper \"C:\\\\me\\\\cat.jpg\"").wallpaper;
		assert_eq!(path, Wallpaper::File("C:\\me\\cat.jpg".into()));
		let error = Config::parse("\nwallpaper \"cats\"").unwrap_err();
		assert_eq!(error.line, 2);
		assert!(error.message.contains("arches, echo"));
	}

	#[test]
	fn only_an_untouched_old_default_is_upgraded() {
		for old in [
			include_str!("testdata/default-0.2.0.kdl"),
			include_str!("testdata/default-0.3.0.kdl"),
			include_str!("testdata/default-0.4.0.kdl"),
			include_str!("testdata/default-0.5.0-dev.kdl"),
		] {
			assert_eq!(upgraded(old), Some(DEFAULT));
			assert_eq!(upgraded(&old.replace("gaps 10", "gaps 11")), None);
			assert_eq!(upgraded(&format!("{old}\n")), None);
		}
		assert_eq!(upgraded(DEFAULT), None);
		assert_eq!(upgraded(""), None);
	}

	#[test]
	fn missing_parts_use_defaults() {
		let empty = parse("");
		assert_eq!(empty.binds.len(), 38);
		let some = parse("layout {\n gaps 4\n}");
		assert_eq!((some.gaps, some.new_window), (4, Width::Half));
		assert_eq!(some.binds.len(), 38);
	}

	#[test]
	fn binds_replace_the_defaults() {
		assert_eq!(parse("binds {\n Mod+Q { quit; }\n}").binds.len(), 1);
		assert!(parse("binds {\n}").binds.is_empty());
	}

	#[test]
	fn reads_every_setting() {
		let config = parse(
			"layout {\n new-window \"two-thirds\"\n gaps 0\n}\nfloat {\n smaller-than width=0\n app \"a.exe\"\n app \"b.exe\" title=\"x*\"\n}",
		);
		assert_eq!(config.new_window, Width::TwoThirds);
		assert_eq!((config.gaps, config.float_below), (0, 0));
		assert_eq!(config.float_rules.len(), 2);
	}

	#[test]
	fn keys_and_modifiers() {
		let keys = |text| bind(&format!("{text} {{ quit; }}")).keys;
		let alt = |key| Keys {
			alt: true,
			key,
			..Keys::default()
		};
		assert_eq!(keys("Mod+Q"), alt(0x51));
		assert_eq!(keys("mod+q"), alt(0x51));
		assert_eq!(keys("Mod+7"), alt(0x37));
		assert_eq!(keys("Mod+F12"), alt(0x7b));
		assert_eq!(keys("Mod+PageDown"), alt(0x22));
		let all = keys("Ctrl+Shift+Alt+Win+Left");
		assert!(all.ctrl && all.shift && all.alt && all.win && all.key == 0x25);
	}

	#[test]
	fn mod_key_changes_every_bind() {
		let config = parse("mod-key \"Win\"");
		assert!(config.binds.iter().all(|b| b.keys.win && !b.keys.alt));
	}

	#[test]
	fn actions_with_arguments() {
		assert_eq!(
			bind("Mod+T { spawn \"cmd.exe\" \"/k\" \"dir\"; }").action,
			Action::Spawn(vec!["cmd.exe".into(), "/k".into(), "dir".into()])
		);
		assert_eq!(
			bind("Mod+T { move-column-to-workspace 9; }").action,
			Action::MoveColumnToWorkspace(9)
		);
	}

	#[test]
	fn numbers_that_are_too_big_say_the_limit() {
		let error = Config::parse("layout {\n\tgaps 10001\n}").unwrap_err();
		assert_eq!(error.message, "gaps needs a number from 0 to 10000");
	}

	#[test]
	fn mistakes_name_their_line() {
		for (line, text) in [
			(2, "\nlayuot {\n}"),
			(2, "layout {\n gasp 3\n}"),
			(2, "layout {\n gaps -1\n}"),
			(2, "layout {\n gaps \"big\"\n}"),
			(2, "layout {\n gaps\n}"),
			(2, "layout {\n gaps 5 6\n}"),
			(3, "layout {\n gaps 5\n new-window \"huge\"\n}"),
			(1, "mod-key \"Ctrl+Alt\""),
			(2, "float {\n smaller-than height=3\n}"),
			(2, "float {\n app\n}"),
			(2, "float {\n app \"x\" name=\"y\"\n}"),
			(2, "binds {\n Mod+Nope { quit; }\n}"),
			(2, "binds {\n Hyper+Q { quit; }\n}"),
			(2, "binds {\n Mod { quit; }\n}"),
			(2, "binds {\n Q { quit; }\n}"),
			(2, "binds {\n Mod+Q { fly; }\n}"),
			(2, "binds {\n Mod+Q\n}"),
			(2, "binds {\n Mod+Q { quit; close-window; }\n}"),
			(2, "binds {\n Mod+Q { quit 3; }\n}"),
			(2, "binds {\n Mod+Q { focus-workspace 0; }\n}"),
			(2, "binds {\n Mod+Q { focus-workspace 10; }\n}"),
			(2, "binds {\n Mod+Q { spawn; }\n}"),
			(3, "binds {\n Mod+Q { quit; }\n Alt+q { close-window; }\n}"),
			(3, "layout {\n}\nlayout {\n}"),
			(2, "layout {\n gaps 5 \"\n}\n"),
		] {
			match Config::parse(text) {
				Ok(_) => panic!("accepted:\n{text}"),
				Err(e) => {
					assert_eq!(e.line, line, "{}:\n{text}", e.message);
					assert!(!e.message.is_empty());
				}
			}
		}
	}

	#[test]
	fn byte_order_mark_and_crlf_are_accepted() {
		let config = parse("\u{feff}layout {\r\n gaps 7\r\n}\r\n");
		assert_eq!(config.gaps, 7);
		assert_eq!(
			Config::parse("\u{feff}\r\n\r\nnope\r\n")
				.err()
				.unwrap()
				.line,
			3
		);
	}

	#[test]
	fn float_rules_match_app_and_title() {
		let floats = |rule: &str| parse(&format!("float {{\n {rule}\n}}")).floats(&window());
		assert!(floats("app \"discord.EXE\""));
		assert!(floats("app \"Discord.exe\" title=\"*updater\""));
		assert!(floats("app \"Disc*\" title=\"Dis*Upd*\""));
		assert!(!floats("app \"Discord.exe\" title=\"Updater\""));
		assert!(!floats("app \"cord.exe\""));
		assert!(!floats("app \"steam.exe\""));
	}

	#[test]
	fn small_fixed_and_dialog_windows_float() {
		let config = parse("");
		let floats = |change: fn(&mut WindowInfo)| {
			let mut w = window();
			change(&mut w);
			config.floats(&w)
		};
		assert!(!floats(|_| ()));
		assert!(floats(|w| w.dialog = true));
		assert!(floats(|w| w.resizable = false));
		assert!(floats(|w| w.width = 299));
		assert!(!floats(|w| w.width = 300));
		assert!(floats(|w| (w.width, w.dpi) = (449, 144)));
		assert!(!floats(|w| (w.width, w.dpi) = (450, 144)));
	}
}
