//! Which picture is behind everything, and which part of it.

/// Made for memphis, in `assets/wallpapers`.
pub const OURS: [&str; 9] = [
	"afterhours",
	"arcade",
	"arches",
	"echo",
	"gallery",
	"quarters",
	"skyline",
	"terrazzo",
	"tiles",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wallpaper {
	Ours(&'static str),
	/// The one picked in Windows.
	Windows,
	File(String),
}

impl Default for Wallpaper {
	fn default() -> Self {
		Self::Ours("arches")
	}
}

impl Wallpaper {
	/// None if it is neither a name we know nor a path.
	pub fn parse(text: &str) -> Option<Self> {
		if text == "windows" {
			return Some(Self::Windows);
		}
		if let Some(name) = OURS.into_iter().find(|o| *o == text) {
			return Some(Self::Ours(name));
		}
		// Only whole paths, since nobody could say where others begin.
		let (drive, share) = (text.get(1..3), text.get(..2));
		let whole = matches!(drive, Some(":\\" | ":/")) || matches!(share, Some("\\\\" | "//"));
		whole.then(|| Self::File(text.into()))
	}

	/// What `parse` understands.
	pub fn text(&self) -> &str {
		match self {
			Self::Ours(name) => name,
			Self::Windows => "windows",
			Self::File(path) => path,
		}
	}
}

/// The part of a picture that fills a screen, from its middle: left, top,
/// width and height. None without a picture or screen.
pub fn part(picture: (u32, u32), screen: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
	let [w, h, screen_w, screen_h] = [picture.0, picture.1, screen.0, screen.1].map(u64::from);
	if [w, h, screen_w, screen_h].contains(&0) {
		return None;
	}
	let (part_w, part_h) = if w * screen_h > h * screen_w {
		((h * screen_w / screen_h).max(1), h)
	} else {
		(w, (w * screen_h / screen_w).max(1))
	};
	let part = [(w - part_w) / 2, (h - part_h) / 2, part_w, part_h];
	let [x, y, w, h] = part.map(|n| n as u32);
	Some((x, y, w, h))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_and_paths() {
		let file = |path: &str| Some(Wallpaper::File(path.into()));
		assert_eq!(
			Wallpaper::parse("skyline"),
			Some(Wallpaper::Ours("skyline"))
		);
		assert_eq!(Wallpaper::parse("windows"), Some(Wallpaper::Windows));
		for path in ["C:\\me\\cat.jpg", "d:/cat.png", "\\\\nas\\cat.png"] {
			assert_eq!(Wallpaper::parse(path), file(path));
		}
		for wrong in ["", "skylin", "cat.jpg", "\u{e9}\u{e9}", "a:"] {
			assert_eq!(Wallpaper::parse(wrong), None, "{wrong}");
		}
		for name in OURS {
			let wallpaper = Wallpaper::parse(name).unwrap();
			assert_eq!(wallpaper.text(), name);
		}
		assert!(OURS.contains(&Wallpaper::default().text()));
	}

	#[test]
	fn all_of_ours_are_there() {
		let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/wallpapers");
		let mut found: Vec<String> = std::fs::read_dir(folder)
			.unwrap()
			.map(|f| f.unwrap().file_name().into_string().unwrap())
			.filter_map(|f| Some(f.strip_prefix("memphis-")?.strip_suffix(".png")?.into()))
			.collect();
		found.sort();
		assert_eq!(found, OURS);
	}

	#[test]
	fn fills_every_screen() {
		assert_eq!(part((3840, 2160), (1920, 1080)), Some((0, 0, 3840, 2160)));
		assert_eq!(part((3840, 2160), (1920, 1200)), Some((192, 0, 3456, 2160)));
		assert_eq!(part((3840, 2160), (3440, 1440)), Some((0, 276, 3840, 1607)));
		assert_eq!(
			part((3840, 2160), (1080, 1920)),
			Some((1312, 0, 1215, 2160))
		);
		assert_eq!(part((1, 1), (1920, 1080)), Some((0, 0, 1, 1)));
		assert_eq!(part((5000, 1), (1, 5000)), Some((2499, 0, 1, 1)));
		assert_eq!(part((0, 5), (1920, 1080)), None);
		assert_eq!(part((5, 5), (0, 0)), None);
	}
}
