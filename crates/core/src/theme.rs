//! The colors of the design language, as `0xRRGGBB`.

/// Always the same, whatever the theme.
pub const INK: u32 = 0x14103d;
/// Filled parts of sliders.
pub const YELLOW: u32 = 0xffd02e;
/// Inside of icons on dark or colored ground.
pub const PINK: u32 = 0xff6f9f;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Theme {
	pub window: u32,
	pub card: u32,
	pub text: u32,
	pub text_muted: u32,
	pub outline: u32,
	pub action: u32,
	pub on_action: u32,
	pub accent: u32,
	pub focus: u32,
	pub danger: u32,
	pub on_danger: u32,
	/// Thin lines between parts of a card.
	pub line: u32,
	/// Behind something that is switched on, but not the main thing.
	pub active: u32,
	/// Around cards.
	pub border: u32,
	/// Matching letters, on a card and on the action color.
	pub mark: u32,
	pub mark_on_action: u32,
	/// Icons without tiles and fills, for contrast themes.
	pub plain_icons: bool,
}

pub const LIGHT: Theme = Theme {
	window: 0xf6f5ff,
	card: 0xffffff,
	text: 0x14103d,
	text_muted: 0x5b5780,
	outline: 0x8a86ad,
	action: 0x3b34e0,
	on_action: 0xffffff,
	accent: 0xff9dbe,
	focus: 0x3b34e0,
	danger: 0xc2183f,
	on_danger: 0xffffff,
	line: 0xe2dff5,
	active: 0xe6e3fb,
	border: 0x14103d,
	mark: 0x3b34e0,
	mark_on_action: 0xffd02e,
	plain_icons: false,
};

pub const DARK: Theme = Theme {
	window: 0x1b1838,
	card: 0x2a2650,
	text: 0xffffff,
	text_muted: 0xb9b5dc,
	outline: 0x8a86ad,
	action: 0x5a52ff,
	on_action: 0xffffff,
	accent: 0x5a52ff,
	focus: 0xffd02e,
	danger: 0xff8fa3,
	on_danger: 0x14103d,
	line: 0x3b3668,
	active: 0x3b3668,
	border: 0x5a52ff,
	mark: 0xff9dbe,
	mark_on_action: 0xffd02e,
	plain_icons: false,
};

/// The bar is dark in light themes too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarColors {
	pub back: u32,
	pub edge: u32,
	pub text: u32,
	pub text_muted: u32,
	/// Workspaces without windows, and marks below apps.
	pub faint: u32,
	/// The workspace on screen and the focused app.
	pub active: u32,
	pub on_active: u32,
	/// Behind whatever the mouse is on.
	pub hover: u32,
	/// Inside of icons. None for contrast themes.
	pub icon: Option<u32>,
}

impl Theme {
	pub fn bar(&self) -> BarColors {
		if self.plain_icons {
			return BarColors {
				back: self.window,
				edge: self.text,
				text: self.text,
				text_muted: self.text,
				faint: self.text,
				active: self.action,
				on_active: self.on_action,
				hover: self.window,
				icon: None,
			};
		}
		BarColors {
			back: INK,
			edge: DARK.line,
			text: DARK.text,
			text_muted: DARK.text_muted,
			faint: DARK.outline,
			active: DARK.focus,
			on_active: INK,
			hover: DARK.line,
			icon: Some(0xff6f9f),
		}
	}

	/// The arcs of the volume popup, from the inside out.
	pub fn rainbow(&self) -> [u32; 5] {
		match self.plain_icons {
			true => [self.action; 5],
			false => [0xffd02e, 0xff6f9f, 0x5fe0c8, 0xffffff, DARK.action],
		}
	}

	/// From the four colors of a contrast theme.
	pub fn contrast(back: u32, text: u32, action: u32, on_action: u32) -> Self {
		Self {
			window: back,
			card: back,
			text,
			text_muted: text,
			outline: text,
			action,
			on_action,
			accent: text,
			focus: action,
			danger: text,
			on_danger: back,
			line: text,
			active: back,
			border: text,
			mark: text,
			mark_on_action: on_action,
			plain_icons: true,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn contrast_themes_only_use_their_own_colors() {
		let t = Theme::contrast(1, 2, 3, 4);
		assert_eq!((t.window, t.card, t.on_danger, t.active), (1, 1, 1, 1));
		assert_eq!((t.text, t.text_muted, t.line, t.mark), (2, 2, 2, 2));
		assert_eq!((t.action, t.focus), (3, 3));
		assert_eq!((t.on_action, t.mark_on_action), (4, 4));
		assert!(t.plain_icons);
	}

	/// The table in section 8 of the design language.
	fn documented(name: &str) -> (u32, u32) {
		let doc = include_str!("../../../docs/design-language/Memphis Design Language.md");
		let row = doc
			.lines()
			.find(|l| l.starts_with(&format!("| `--memphis-{name}` |")));
		let cells: Vec<&str> = row.unwrap().split('|').map(str::trim).collect();
		let color = |cell: &str| u32::from_str_radix(cell.trim_start_matches('#'), 16).unwrap();
		(color(cells[2]), color(cells[3]))
	}

	#[test]
	fn tokens_are_the_documented_ones() {
		type Token = (&'static str, fn(&Theme) -> u32);
		let tokens: [Token; 11] = [
			("window", |t| t.window),
			("card", |t| t.card),
			("text", |t| t.text),
			("text-muted", |t| t.text_muted),
			("outline", |t| t.outline),
			("action", |t| t.action),
			("on-action", |t| t.on_action),
			("accent", |t| t.accent),
			("focus", |t| t.focus),
			("danger", |t| t.danger),
			("on-danger", |t| t.on_danger),
		];
		for (name, get) in tokens {
			assert_eq!((get(&LIGHT), get(&DARK)), documented(name), "{name}");
		}
	}

	fn contrast(a: u32, b: u32) -> f64 {
		let light = |c: u32| {
			let part = |shift: u32| {
				let v = f64::from(c >> shift & 0xff) / 255.0;
				if v <= 0.03928 {
					v / 12.92
				} else {
					((v + 0.055) / 1.055).powf(2.4)
				}
			};
			0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
		};
		let (a, b) = (light(a), light(b));
		a.max(b) / a.min(b)
	}

	#[test]
	fn texts_can_be_read() {
		for t in [LIGHT, DARK] {
			for (text, on) in [
				(t.text, t.card),
				(t.text_muted, t.card),
				(t.text_muted, t.window),
				(t.text_muted, t.active),
				(t.text, t.active),
				(t.on_action, t.action),
				(t.mark, t.card),
			] {
				assert!(contrast(text, on) >= 4.5, "{text:06x} on {on:06x}");
			}
			// Bold and underlined.
			assert!(contrast(t.mark_on_action, t.action) >= 3.0);
		}
	}
}
