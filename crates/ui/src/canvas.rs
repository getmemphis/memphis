use std::iter;

use memphis_core::{
	svg::{Point, Segment, Shape, Tile},
	theme::Theme,
};
use windows::{
	Win32::Graphics::{Direct2D::Common::*, Direct2D::*, DirectWrite::*, Dxgi::Common::*},
	core::{HSTRING, Interface, Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

static OUTFIT: &[u8] = include_bytes!("../../../assets/fonts/Outfit-Bold.ttf");

/// In pixels at 100% scaling, like everything here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
	pub x: f32,
	pub y: f32,
	pub w: f32,
	pub h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
	/// Outfit Bold 24.
	Title,
	/// Segoe UI Variable 16.
	Body,
	/// Segoe UI Variable 16, semibold.
	Strong,
	/// Segoe UI Variable 14.
	Note,
	/// Segoe UI Variable 12.
	Small,
	/// Outfit Bold 64.
	Huge,
	/// Outfit Bold 16, for single digits.
	Number,
	/// Segoe UI Variable 14, semibold.
	NoteStrong,
	/// Outfit Bold 36.
	Large,
	/// Outfit Bold 28.
	Heading,
	/// Consolas 12, which every Windows has.
	Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
	Start,
	Center,
	End,
}

/// Characters of a text to draw bold, underlined and in another color.
#[derive(Clone, Copy)]
pub struct Marks<'a> {
	pub positions: &'a [usize],
	pub color: u32,
}

/// A picture with premultiplied BGRA pixels.
pub struct Image {
	pub width: u32,
	pub height: u32,
	pub pixels: Vec<u8>,
}

/// Fonts and factories, kept while a window is open.
pub(crate) struct Tools {
	pub d2d: ID2D1Factory,
	dwrite: IDWriteFactory5,
	loader: IDWriteInMemoryFontFileLoader,
	formats: [IDWriteTextFormat; 11],
	/// Lines with round ends and corners.
	round: ID2D1StrokeStyle,
}

impl Tools {
	pub fn new() -> Result<Self> {
		// SAFETY: plain COM calls. The font data is static.
		unsafe {
			let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
			let round = D2D1_STROKE_STYLE_PROPERTIES {
				startCap: D2D1_CAP_STYLE_ROUND,
				endCap: D2D1_CAP_STYLE_ROUND,
				dashCap: D2D1_CAP_STYLE_ROUND,
				lineJoin: D2D1_LINE_JOIN_ROUND,
				miterLimit: 1.0,
				..Default::default()
			};
			let round = d2d.CreateStrokeStyle(&round, None)?;
			let dwrite: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
			let loader = dwrite.CreateInMemoryFontFileLoader()?;
			dwrite.RegisterFontFileLoader(&loader)?;
			let file = loader.CreateInMemoryFontFileReference(
				&dwrite,
				OUTFIT.as_ptr().cast(),
				OUTFIT.len() as u32,
				None,
			)?;
			let builder = dwrite.CreateFontSetBuilder()?;
			builder.AddFontFile(&file)?;
			let own = dwrite.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;

			let mut system = None;
			dwrite.GetSystemFontCollection(false, &mut system, false)?;
			let system = system.expect("Windows always has a font collection");
			// Windows 10 doesn't have the variable one.
			let segoe = |name: &str| -> Result<HSTRING> {
				let (mut index, mut exists) = (0, Default::default());
				let name = HSTRING::from(name);
				system.FindFamilyName(&name, &mut index, &mut exists)?;
				Ok(if exists.as_bool() {
					name
				} else {
					"Segoe UI".into()
				})
			};
			let text = segoe("Segoe UI Variable Text")?;
			let small = segoe("Segoe UI Variable Small")?;
			let own: IDWriteFontCollection = own.cast()?;
			let format = |from: Option<&IDWriteFontCollection>, family: &HSTRING, weight, size| {
				let format = dwrite.CreateTextFormat(
					family,
					from,
					weight,
					DWRITE_FONT_STYLE_NORMAL,
					DWRITE_FONT_STRETCH_NORMAL,
					size,
					w!("en-us"),
				)?;
				format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
				format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
				Result::Ok(format)
			};
			let formats = [
				format(Some(&own), &"Outfit".into(), DWRITE_FONT_WEIGHT_BOLD, 24.0)?,
				format(None, &text, DWRITE_FONT_WEIGHT_NORMAL, 16.0)?,
				format(None, &text, DWRITE_FONT_WEIGHT_SEMI_BOLD, 16.0)?,
				format(None, &text, DWRITE_FONT_WEIGHT_NORMAL, 14.0)?,
				format(None, &small, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
				format(Some(&own), &"Outfit".into(), DWRITE_FONT_WEIGHT_BOLD, 64.0)?,
				format(Some(&own), &"Outfit".into(), DWRITE_FONT_WEIGHT_BOLD, 16.0)?,
				format(None, &text, DWRITE_FONT_WEIGHT_SEMI_BOLD, 14.0)?,
				format(Some(&own), &"Outfit".into(), DWRITE_FONT_WEIGHT_BOLD, 36.0)?,
				format(Some(&own), &"Outfit".into(), DWRITE_FONT_WEIGHT_BOLD, 28.0)?,
				format(None, &"Consolas".into(), DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
			];
			Ok(Self {
				d2d,
				dwrite,
				loader,
				formats,
				round,
			})
		}
	}
}

impl Drop for Tools {
	fn drop(&mut self) {
		// SAFETY: registered in `new`.
		let _ = unsafe { self.dwrite.UnregisterFontFileLoader(&self.loader) };
	}
}

/// Where a window's content is drawn.
pub struct Canvas<'a> {
	pub(crate) target: &'a ID2D1RenderTarget,
	pub(crate) tools: &'a Tools,
}

impl Canvas<'_> {
	fn brush(&self, color: u32) -> Option<ID2D1SolidColorBrush> {
		let part = |shift: u32| (color >> shift & 0xff) as f32 / 255.0;
		let color = D2D1_COLOR_F {
			r: part(16),
			g: part(8),
			b: part(0),
			a: 1.0,
		};
		// SAFETY: a plain COM call.
		unsafe { self.target.CreateSolidColorBrush(&color, None) }.ok()
	}

	pub fn fill(&self, rect: Rect, color: u32) {
		if let Some(brush) = self.brush(color) {
			// SAFETY: a plain COM call.
			unsafe { self.target.FillRectangle(&edges(rect), &brush) };
		}
	}

	pub fn fill_rounded(&self, rect: Rect, corner: f32, color: u32) {
		if let Some(brush) = self.brush(color) {
			// SAFETY: a plain COM call.
			unsafe {
				self.target
					.FillRoundedRectangle(&rounded(rect, corner), &brush)
			};
		}
	}

	/// The line lies inside `rect`.
	pub fn outline_rounded(&self, rect: Rect, corner: f32, width: f32, color: u32) {
		let half = width / 2.0;
		let line = Rect {
			x: rect.x + half,
			y: rect.y + half,
			w: rect.w - width,
			h: rect.h - width,
		};
		if let Some(brush) = self.brush(color) {
			let line = rounded(line, corner - half);
			// SAFETY: a plain COM call.
			unsafe { self.target.DrawRoundedRectangle(&line, &brush, width, None) };
		}
	}

	/// The same with dashes, for places where something can go.
	pub fn dashed_rounded(&self, rect: Rect, corner: f32, width: f32, color: u32) {
		let half = width / 2.0;
		let line = Rect {
			x: rect.x + half,
			y: rect.y + half,
			w: rect.w - width,
			h: rect.h - width,
		};
		let dashes = D2D1_STROKE_STYLE_PROPERTIES {
			dashStyle: D2D1_DASH_STYLE_CUSTOM,
			miterLimit: 1.0,
			..Default::default()
		};
		// SAFETY: plain COM calls.
		unsafe {
			let style = self.tools.d2d.CreateStrokeStyle(&dashes, Some(&[3.0, 2.0]));
			if let (Some(brush), Ok(style)) = (self.brush(color), style) {
				let line = rounded(line, corner - half);
				self.target
					.DrawRoundedRectangle(&line, &brush, width, &style);
			}
		}
	}

	/// Nothing outside of `rect` is drawn by `draw`.
	pub fn clipped(&self, rect: Rect, draw: impl FnOnce()) {
		// SAFETY: always taken back below.
		unsafe {
			self.target
				.PushAxisAlignedClip(&edges(rect), D2D1_ANTIALIAS_MODE_ALIASED);
			draw();
			self.target.PopAxisAlignedClip();
		}
	}

	fn layout(&self, text: &str, font: Font, size: (f32, f32)) -> Result<IDWriteTextLayout> {
		let text: Vec<u16> = text.encode_utf16().collect();
		let format = &self.tools.formats[font as usize];
		// SAFETY: plain COM calls.
		unsafe {
			let dwrite = &self.tools.dwrite;
			let layout = dwrite.CreateTextLayout(&text, format, size.0.max(0.0), size.1)?;
			let sign = dwrite.CreateEllipsisTrimmingSign(format)?;
			let trimming = DWRITE_TRIMMING {
				granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
				..Default::default()
			};
			layout.SetTrimming(&trimming, &sign)?;
			Ok(layout)
		}
	}

	/// One line, centred vertically. Ends in dots if it is too long.
	pub fn text(&self, text: &str, font: Font, rect: Rect, align: Align, color: u32) {
		let none = Marks {
			positions: &[],
			color,
		};
		self.marked_text(text, font, rect, align, color, none);
	}

	pub fn marked_text(
		&self,
		text: &str,
		font: Font,
		rect: Rect,
		align: Align,
		color: u32,
		marks: Marks,
	) {
		let draw = || -> Result<()> {
			let layout = self.layout(text, font, (rect.w, rect.h))?;
			// SAFETY: plain COM calls.
			unsafe {
				layout.SetTextAlignment(match align {
					Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
					Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
					Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
				})?;
				if let Some(brush) = self
					.brush(marks.color)
					.filter(|_| !marks.positions.is_empty())
				{
					let mut start = 0;
					for (at, c) in text.chars().enumerate() {
						let range = DWRITE_TEXT_RANGE {
							startPosition: start,
							length: c.len_utf16() as u32,
						};
						start += range.length;
						if marks.positions.binary_search(&at).is_ok() {
							layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
							layout.SetUnderline(true, range)?;
							layout.SetDrawingEffect(&brush, range)?;
						}
					}
				}
				if let Some(brush) = self.brush(color) {
					self.target.DrawTextLayout(
						Vector2 {
							x: rect.x,
							y: rect.y,
						},
						&layout,
						&brush,
						D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
					);
				}
			}
			Ok(())
		};
		// A text that can't be drawn is left out.
		let _ = draw();
	}

	pub fn width(&self, text: &str, font: Font) -> f32 {
		let measure = || -> Result<f32> {
			let layout = self.layout(text, font, (f32::MAX, 0.0))?;
			let mut metrics = DWRITE_TEXT_METRICS::default();
			// SAFETY: a plain COM call.
			unsafe { layout.GetMetrics(&mut metrics)? };
			Ok(metrics.widthIncludingTrailingWhitespace)
		};
		measure().unwrap_or(0.0)
	}

	/// The byte position in `text` that is closest to `x`.
	pub fn position_at(&self, text: &str, font: Font, x: f32) -> usize {
		let find = || -> Result<usize> {
			let layout = self.layout(text, font, (f32::MAX, 1.0))?;
			let (mut after, mut inside) = Default::default();
			let mut metrics = DWRITE_HIT_TEST_METRICS::default();
			// SAFETY: plain COM calls with pointers to locals.
			unsafe { layout.HitTestPoint(x, 0.0, &mut after, &mut inside, &mut metrics)? };
			let mut units = metrics.textPosition as usize;
			if after.as_bool() {
				units += metrics.length as usize;
			}
			let mut chars = text.chars();
			while units > 0 {
				let Some(c) = chars.next() else { break };
				units = units.saturating_sub(c.len_utf16());
			}
			Ok(text.len() - chars.as_str().len())
		};
		find().unwrap_or(text.len())
	}

	/// An icon with its top left at `at`. `color` is only used for contrast
	/// themes, which don't have tiles.
	pub fn tile(&self, tile: &Tile, at: Point, size: f32, theme: &Theme, color: u32) {
		let scale = size / 40.0;
		if !theme.plain_icons {
			let whole = Rect {
				x: at.0,
				y: at.1,
				w: size,
				h: size,
			};
			self.fill_rounded(whole, 9.0 * scale, tile.background);
		}
		let own = |c| if theme.plain_icons { color } else { c };
		let shapes = tile.shapes.iter();
		let shapes = shapes.filter(|s| !theme.plain_icons || s.line.is_some());
		self.shapes(shapes, at, scale, own);
	}

	/// An icon without a tile. Contrast themes leave `fill` out.
	pub fn line_icon(&self, icon: &[Shape], at: Point, size: f32, line: u32, fill: Option<u32>) {
		let colored = icon.iter().filter_map(|s| match (s.line, fill) {
			(Some(_), _) => Some((s, line)),
			(None, fill) => Some((s, fill?)),
		});
		for (shape, color) in colored {
			self.shapes(iter::once(shape), at, size / 24.0, |_| color);
		}
	}

	fn shapes<'s>(
		&self,
		shapes: impl Iterator<Item = &'s Shape>,
		at: Point,
		scale: f32,
		color: impl Fn(u32) -> u32,
	) {
		let mut before = Matrix3x2::default();
		// SAFETY: plain COM calls. The old transform comes back below.
		unsafe { self.target.GetTransform(&mut before) };
		for shape in shapes {
			let Ok(path) = self.geometry(&shape.path) else {
				continue;
			};
			let place = Matrix3x2 {
				m11: scale,
				m12: 0.0,
				m21: 0.0,
				m22: scale,
				m31: at.0 + shape.offset.0 * scale,
				m32: at.1 + shape.offset.1 * scale,
			};
			// SAFETY: as above.
			unsafe {
				self.target.SetTransform(&(place * before));
				if let Some(brush) = shape.fill.and_then(|c| self.brush(color(c))) {
					self.target.FillGeometry(&path, &brush, None);
				}
				if let Some(brush) = shape.line.and_then(|c| self.brush(color(c))) {
					self.target
						.DrawGeometry(&path, &brush, 2.0, &self.tools.round);
				}
			}
		}
		// SAFETY: as above.
		unsafe { self.target.SetTransform(&before) };
	}

	fn geometry(&self, path: &[Segment]) -> Result<ID2D1PathGeometry> {
		let point = |p: Point| Vector2 { x: p.0, y: p.1 };
		// SAFETY: plain COM calls. Every figure is ended before the next.
		unsafe {
			let geometry = self.tools.d2d.CreatePathGeometry()?;
			let sink = geometry.Open()?;
			let mut open = false;
			for segment in path {
				match *segment {
					Segment::Move(p) => {
						if open {
							sink.EndFigure(D2D1_FIGURE_END_OPEN);
						}
						sink.BeginFigure(point(p), D2D1_FIGURE_BEGIN_FILLED);
						open = true;
					}
					Segment::Line(p) => sink.AddLine(point(p)),
					Segment::Curve(a, b, p) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
						point1: point(a),
						point2: point(b),
						point3: point(p),
					}),
					Segment::Arc {
						radius,
						rotation,
						large,
						clockwise,
						to,
					} => sink.AddArc(&D2D1_ARC_SEGMENT {
						point: point(to),
						size: D2D_SIZE_F {
							width: radius.0,
							height: radius.1,
						},
						rotationAngle: rotation,
						sweepDirection: if clockwise {
							D2D1_SWEEP_DIRECTION_CLOCKWISE
						} else {
							D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
						},
						arcSize: if large {
							D2D1_ARC_SIZE_LARGE
						} else {
							D2D1_ARC_SIZE_SMALL
						},
					}),
					Segment::Close => {
						sink.EndFigure(D2D1_FIGURE_END_CLOSED);
						open = false;
					}
				}
			}
			if open {
				sink.EndFigure(D2D1_FIGURE_END_OPEN);
			}
			sink.Close()?;
			Ok(geometry)
		}
	}

	pub fn image(&self, image: &Image, rect: Rect) {
		let size = D2D_SIZE_U {
			width: image.width,
			height: image.height,
		};
		let row = image.width * 4;
		if image.pixels.len() < (row * image.height) as usize {
			return;
		}
		let properties = D2D1_BITMAP_PROPERTIES {
			pixelFormat: D2D1_PIXEL_FORMAT {
				format: DXGI_FORMAT_B8G8R8A8_UNORM,
				alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
			},
			dpiX: 96.0,
			dpiY: 96.0,
		};
		// SAFETY: there are enough pixels, checked above.
		unsafe {
			let pixels = Some(image.pixels.as_ptr().cast());
			if let Ok(bitmap) = self.target.CreateBitmap(size, pixels, row, &properties) {
				let mode = D2D1_BITMAP_INTERPOLATION_MODE_LINEAR;
				self.target
					.DrawBitmap(&bitmap, Some(&edges(rect)), 1.0, mode, None);
			}
		}
	}
}

fn edges(rect: Rect) -> D2D_RECT_F {
	D2D_RECT_F {
		left: rect.x,
		top: rect.y,
		right: rect.x + rect.w,
		bottom: rect.y + rect.h,
	}
}

fn rounded(rect: Rect, corner: f32) -> D2D1_ROUNDED_RECT {
	D2D1_ROUNDED_RECT {
		rect: edges(rect),
		radiusX: corner,
		radiusY: corner,
	}
}
