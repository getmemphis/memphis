//! Pictures of what a program draws, for `tools/preview.sh`.

use std::{cell::RefCell, env, fs, rc::Rc};

use memphis_core::theme::{DARK, LIGHT, Theme};
use windows::core::Result;

use crate::{Align, Canvas, Font, Image, Rect, Screen, Size, window::Pictures};

const GAP: f32 = 24.0;
const LABEL: f32 = 24.0;
/// Something none of the themes use, so edges and shadows can be seen.
const BACKDROP: u32 = 0x5fe0c8;

/// What each state is drawn in.
pub struct Look {
	pub theme: Theme,
	pub screen: Screen,
	pictures: Rc<RefCell<Pictures>>,
}

/// Draws one state in one look.
pub type State<'a> = (&'a str, &'a dyn Fn(&Look) -> Result<Image>);

/// Draws one picture of `size`.
pub fn draw(look: &Look, size: Size, draw: impl FnOnce(&Canvas)) -> Result<Image> {
	let mut pictures = look.pictures.borrow_mut();
	pictures.draw(size, look.screen.scale(), draw)
}

/// Writes all states in all looks to the file in the first argument. A second
/// one picks the states with that in their name.
pub fn run(states: &[State]) -> Result<()> {
	let mut arguments = env::args().skip(1);
	let file = arguments.next().expect("needs a file to write to");
	let only = arguments.next().unwrap_or_default();

	let looks = [
		("light", LIGHT, 1.0),
		("dark", DARK, 1.0),
		// Aquatic, one of the contrast themes in Windows.
		(
			"contrast",
			Theme::contrast(0x202020, 0xffffff, 0x8ee3f0, 0x263b50),
			1.0,
		),
		("150%", LIGHT, 1.5),
	];
	let pictures = Rc::new(RefCell::new(Pictures::new()?));
	let mut rows = Vec::new();
	for (state, draw) in states.iter().filter(|(name, _)| name.contains(&only)) {
		let mut row = Vec::new();
		for (look, theme, scale) in &looks {
			let look_at = Look {
				theme: *theme,
				screen: Screen::pretend(1920, 1080, *scale),
				pictures: pictures.clone(),
			};
			row.push((format!("{state}, {look}"), draw(&look_at)?));
		}
		rows.push(row);
	}
	if rows.is_empty() {
		let names: Vec<&str> = states.iter().map(|(name, _)| *name).collect();
		panic!("no state called {only:?}, there are: {}", names.join(", "));
	}
	fs::write(file, bmp(&sheet(&mut pictures.borrow_mut(), &rows)?))
		.expect("can't write the picture");
	Ok(())
}

/// Every row below the last one, every look in its own column.
fn sheet(pictures: &mut Pictures, rows: &[Vec<(String, Image)>]) -> Result<Image> {
	let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
	let widths: Vec<f32> = (0..columns)
		.map(|i| rows.iter().map(|r| r[i].1.width).max().unwrap_or(0) as f32)
		.collect();
	let heights: Vec<f32> = rows
		.iter()
		.map(|r| r.iter().map(|(_, i)| i.height).max().unwrap_or(0) as f32)
		.collect();
	let size = Size {
		w: GAP + widths.iter().map(|w| w + GAP).sum::<f32>(),
		h: GAP + heights.iter().map(|h| h + LABEL + GAP).sum::<f32>(),
	};
	pictures.draw(size, 1.0, |canvas| {
		let all = Rect {
			x: 0.0,
			y: 0.0,
			w: size.w,
			h: size.h,
		};
		canvas.fill(all, BACKDROP);
		let mut y = GAP;
		for (row, height) in rows.iter().zip(&heights) {
			let mut x = GAP;
			for ((name, image), width) in row.iter().zip(&widths) {
				let label = Rect {
					x,
					y,
					w: *width,
					h: LABEL,
				};
				canvas.text(name, Font::Note, label, Align::Start, LIGHT.text);
				let place = Rect {
					x,
					y: y + LABEL,
					w: image.width as f32,
					h: image.height as f32,
				};
				canvas.image(image, place);
				x += width + GAP;
			}
			y += height + LABEL + GAP;
		}
	})
}

/// The simplest format there is. `tools/preview.sh` turns it into a png.
fn bmp(image: &Image) -> Vec<u8> {
	const HEADERS: u32 = 54;
	let mut file = b"BM".to_vec();
	let mut add = |numbers: &[u32]| {
		for n in numbers {
			file.extend(n.to_le_bytes());
		}
	};
	add(&[HEADERS + image.pixels.len() as u32, 0, HEADERS]);
	// A negative height means the first row is at the top. Then one plane and
	// 32 bits per pixel, in 16 bits each.
	add(&[40, image.width, (image.height as i32).wrapping_neg() as u32]);
	add(&[1 | 32 << 16, 0, 0, 0, 0, 0, 0]);
	file.extend(&image.pixels);
	file
}
