use windows::{
	Win32::Graphics::{Direct2D::Common::*, Direct2D::*, DirectWrite::*},
	core::{HSTRING, Interface, Result, w},
};

static OUTFIT: &[u8] = include_bytes!("../../../assets/fonts/Outfit-Bold.ttf");

/// `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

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
	/// Segoe UI Variable 12.
	Small,
}

/// Fonts and factories, kept while a window is open.
pub(crate) struct Tools {
	pub d2d: ID2D1Factory,
	dwrite: IDWriteFactory5,
	loader: IDWriteInMemoryFontFileLoader,
	formats: [IDWriteTextFormat; 4],
}

impl Tools {
	pub fn new() -> Result<Self> {
		// SAFETY: plain COM calls. The font data is static.
		unsafe {
			let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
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
				format(None, &small, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
			];
			Ok(Self {
				d2d,
				dwrite,
				loader,
				formats,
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
	fn brush(&self, color: Color) -> Option<ID2D1SolidColorBrush> {
		let part = |shift: u32| (color.0 >> shift & 0xff) as f32 / 255.0;
		let color = D2D1_COLOR_F {
			r: part(16),
			g: part(8),
			b: part(0),
			a: 1.0,
		};
		// SAFETY: a plain COM call.
		unsafe { self.target.CreateSolidColorBrush(&color, None) }.ok()
	}

	pub fn fill_rounded(&self, rect: Rect, corner: f32, color: Color) {
		if let Some(brush) = self.brush(color) {
			// SAFETY: a plain COM call.
			unsafe {
				self.target
					.FillRoundedRectangle(&rounded(rect, corner), &brush)
			};
		}
	}

	/// The line lies inside `rect`.
	pub fn outline_rounded(&self, rect: Rect, corner: f32, width: f32, color: Color) {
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

	/// One line of text, centred vertically in `rect` and cut off at its end.
	pub fn text(&self, text: &str, font: Font, rect: Rect, color: Color) {
		let text: Vec<u16> = text.encode_utf16().collect();
		if let Some(brush) = self.brush(color) {
			// SAFETY: a plain COM call.
			unsafe {
				self.target.DrawText(
					&text,
					&self.tools.formats[font as usize],
					&edges(rect),
					&brush,
					D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
					DWRITE_MEASURING_MODE_NATURAL,
				)
			};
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
