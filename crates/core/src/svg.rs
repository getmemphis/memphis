//! Reads the drawn icons in `assets/icons`. Not made for other SVG files.

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
	Move(Point),
	Line(Point),
	Curve(Point, Point, Point),
	Arc {
		radius: Point,
		rotation: f32,
		large: bool,
		clockwise: bool,
		to: Point,
	},
	Close,
}

/// A 40 by 40 tile with a glyph on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
	pub background: u32,
	pub shapes: Vec<Shape>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
	pub path: Vec<Segment>,
	/// How far the path is moved.
	pub offset: Point,
	pub fill: Option<u32>,
	/// Drawn 2 wide with round ends.
	pub line: Option<u32>,
}

pub fn path(d: &str) -> Option<Vec<Segment>> {
	let mut numbers = Numbers(d);
	let mut segments = Vec::new();
	let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
	let mut command = numbers.command()?;
	if command != 'M' {
		return None;
	}
	loop {
		let from = if command.is_ascii_lowercase() {
			at
		} else {
			(0.0, 0.0)
		};
		let mut point = || Some((from.0 + numbers.next()?, from.1 + numbers.next()?));
		let segment = match command.to_ascii_uppercase() {
			'M' => Segment::Move(point()?),
			'L' => Segment::Line(point()?),
			'H' => Segment::Line((from.0 + numbers.next()?, at.1)),
			'V' => Segment::Line((at.0, from.1 + numbers.next()?)),
			'C' => Segment::Curve(point()?, point()?, point()?),
			'A' => Segment::Arc {
				radius: (numbers.next()?, numbers.next()?),
				rotation: numbers.next()?,
				large: numbers.flag()?,
				clockwise: numbers.flag()?,
				to: (from.0 + numbers.next()?, from.1 + numbers.next()?),
			},
			'Z' => Segment::Close,
			_ => return None,
		};
		at = match segment {
			Segment::Move(p) => {
				start = p;
				p
			}
			Segment::Line(p) | Segment::Curve(_, _, p) | Segment::Arc { to: p, .. } => p,
			Segment::Close => start,
		};
		segments.push(segment);
		if numbers.is_empty() {
			return Some(segments);
		}
		command = match (numbers.command(), command) {
			(Some(next), _) => next,
			// More numbers without a letter repeat the last one.
			(None, 'M') => 'L',
			(None, 'm') => 'l',
			(None, 'Z' | 'z') => return None,
			(None, same) => same,
		};
	}
}

/// What is left of the path data.
struct Numbers<'a>(&'a str);

impl Numbers<'_> {
	fn skip(&mut self) {
		self.0 = self.0.trim_start_matches([' ', ',', '\n', '\t']);
	}

	fn is_empty(&mut self) -> bool {
		self.skip();
		self.0.is_empty()
	}

	fn command(&mut self) -> Option<char> {
		self.skip();
		let c = self.0.chars().next().filter(char::is_ascii_alphabetic)?;
		self.0 = &self.0[1..];
		Some(c)
	}

	fn next(&mut self) -> Option<f32> {
		self.skip();
		let mut dot = false;
		let end = self.0.char_indices().find(|(at, c)| match c {
			'-' => *at > 0,
			'.' => std::mem::replace(&mut dot, true),
			c => !c.is_ascii_digit(),
		});
		let (number, rest) = self.0.split_at(end.map_or(self.0.len(), |(at, _)| at));
		self.0 = rest;
		number.parse().ok()
	}

	fn flag(&mut self) -> Option<bool> {
		self.skip();
		let flag = match self.0.as_bytes().first()? {
			b'0' => false,
			b'1' => true,
			_ => return None,
		};
		self.0 = &self.0[1..];
		Some(flag)
	}
}

pub fn tile(svg: &str) -> Option<Tile> {
	let mut tags = svg.split('<');
	let background = color(attribute(tags.find(|t| t.starts_with("rect "))?, "fill")?)?;
	let shapes = tags.filter(|t| t.starts_with("path ")).map(|tag| {
		// The glyph is always moved by 8, its fill by another 1.5.
		let fill = attribute(tag, "transform").is_some();
		let offset = if fill { 9.5 } else { 8.0 };
		Some(Shape {
			path: path(attribute(tag, "d")?)?,
			offset: (offset, offset),
			fill: attribute(tag, "fill").and_then(color),
			line: attribute(tag, "stroke").and_then(color),
		})
	});
	Some(Tile {
		background,
		shapes: shapes.collect::<Option<_>>()?,
	})
}

/// An icon without a tile, 24 wide. Its colors are up to whoever draws it, so
/// `fill` and `line` only say which of the two a shape has.
pub fn line(svg: &str) -> Option<Vec<Shape>> {
	let tags = svg.split('<').filter(|t| t.starts_with("path "));
	let shapes = tags.map(|tag| {
		let fill = attribute(tag, "transform").is_some();
		let offset = if fill { 1.5 } else { 0.0 };
		Some(Shape {
			path: path(attribute(tag, "d")?)?,
			offset: (offset, offset),
			fill: fill.then_some(0),
			line: (!fill).then_some(0),
		})
	});
	shapes.collect()
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
	let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
	tag[start..].split('"').next()
}

fn color(text: &str) -> Option<u32> {
	u32::from_str_radix(text.strip_prefix('#')?, 16).ok()
}

#[cfg(test)]
mod tests {
	use super::{Segment::*, *};

	#[test]
	fn reads_every_line_icon() {
		let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/line");
		for file in std::fs::read_dir(folder).unwrap() {
			let file = file.unwrap().path();
			let shapes = line(&std::fs::read_to_string(&file).unwrap());
			let lines = shapes.map(|s| s.iter().filter(|s| s.line.is_some()).count());
			assert!(lines.is_some_and(|n| n > 0), "{}", file.display());
		}
	}

	#[test]
	fn reads_all_commands() {
		assert_eq!(
			path("M4 5h2v-1H3V9l1-1L2.5.5zM1,2").unwrap(),
			[
				Move((4.0, 5.0)),
				Line((6.0, 5.0)),
				Line((6.0, 4.0)),
				Line((3.0, 4.0)),
				Line((3.0, 9.0)),
				Line((4.0, 8.0)),
				Line((2.5, 0.5)),
				Close,
				Move((1.0, 2.0)),
			]
		);
		assert_eq!(
			path("M1 1c1 0 2 1 2 2C0 0 1 1 5 5").unwrap(),
			[
				Move((1.0, 1.0)),
				Curve((2.0, 1.0), (3.0, 2.0), (3.0, 3.0)),
				Curve((0.0, 0.0), (1.0, 1.0), (5.0, 5.0)),
			]
		);
	}

	#[test]
	fn arcs_end_where_they_should() {
		let arc = |clockwise, large, to| Arc {
			radius: (8.0, 8.0),
			rotation: 0.0,
			large,
			clockwise,
			to,
		};
		// Flags may stick to the next number.
		assert_eq!(
			path("M4 12a8 8 0 1 0 16 0A8 8 0 013 4").unwrap(),
			[
				Move((4.0, 12.0)),
				arc(false, true, (20.0, 12.0)),
				arc(true, false, (3.0, 4.0)),
			]
		);
	}

	#[test]
	fn repeated_numbers_repeat_the_command() {
		assert_eq!(
			path("M1 1 2 2l1 0 0 1").unwrap(),
			[
				Move((1.0, 1.0)),
				Line((2.0, 2.0)),
				Line((3.0, 2.0)),
				Line((3.0, 3.0)),
			]
		);
	}

	#[test]
	fn after_closing_it_goes_on_from_the_start() {
		assert_eq!(path("M5 5h1zl1 1").unwrap().last(), Some(&Line((6.0, 6.0))));
	}

	#[test]
	fn broken_data_gives_none() {
		for d in [
			"4 5",
			"M4",
			"M4 5Q1 1 2 2",
			"M4 5L",
			"M4 5L1 x",
			"M4 5a8 8 0 2 0 1 1",
			"L1 1",
		] {
			assert_eq!(path(d), None, "{d}");
		}
		assert_eq!(tile("<svg></svg>"), None);
		assert_eq!(
			tile("<svg><rect fill=\"#FFFFFF\"/><path d=\"M4\"/></svg>"),
			None
		);
	}

	#[test]
	fn every_icon_can_be_read() {
		let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/tile");
		let mut count = 0;
		for file in std::fs::read_dir(folder).unwrap() {
			let file = file.unwrap().path();
			let tile = tile(&std::fs::read_to_string(&file).unwrap());
			let tile = tile.unwrap_or_else(|| panic!("{}", file.display()));
			assert!(
				tile.shapes.iter().any(|s| s.line.is_some()),
				"{}",
				file.display()
			);
			assert!(
				tile.shapes
					.iter()
					.all(|s| s.line.is_some() || s.fill.is_some())
			);
			count += 1;
		}
		assert!(count >= 68);
	}
}
