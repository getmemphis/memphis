use std::{ptr, slice};

use windows::{
	Win32::{
		Foundation::*,
		Graphics::{Direct2D::Common::*, Direct2D::*, Dxgi::Common::*, Gdi::*},
		System::{LibraryLoader::GetModuleHandleW, Memory::*},
		UI::{HiDpi::*, WindowsAndMessaging::*},
	},
	core::{HSTRING, Interface, Result},
};

use crate::{
	canvas::{Canvas, Image, Tools},
	settings::text_scale,
};

/// In pixels at 100% scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
	pub w: f32,
	pub h: f32,
}

/// A monitor to show something on.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
	area: RECT,
	/// From the monitor and the user's text size.
	scale: f32,
}

impl Screen {
	pub fn of(monitor: HMONITOR) -> Result<Self> {
		let mut info = MONITORINFO {
			cbSize: size_of::<MONITORINFO>() as u32,
			..Default::default()
		};
		let (mut dpi, mut same) = (96, 96);
		// SAFETY: plain Win32 calls with pointers to locals.
		unsafe {
			GetMonitorInfoW(monitor, &mut info).ok()?;
			GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)?;
		}
		Ok(Self {
			area: info.rcMonitor,
			scale: dpi as f32 / 96.0 * text_scale(),
		})
	}

	/// One that doesn't exist, for previews.
	pub fn pretend(width: i32, height: i32, scale: f32) -> Self {
		Self {
			area: RECT {
				right: width,
				bottom: height,
				..Default::default()
			},
			scale,
		}
	}

	pub fn scale(&self) -> f32 {
		self.scale
	}

	pub fn size(&self) -> Size {
		Size {
			w: (self.area.right - self.area.left) as f32 / self.scale,
			h: (self.area.bottom - self.area.top) as f32 / self.scale,
		}
	}
}

/// A window without a frame that floats above everything. It has any shape,
/// since whatever isn't drawn stays see-through.
pub struct Panel {
	window: HWND,
	shown: bool,
	/// Only while it is needed, to use no memory otherwise.
	drawing: Option<Drawing>,
}

struct Drawing {
	target: ID2D1DCRenderTarget,
	tools: Tools,
	picture: Option<Picture>,
}

impl Panel {
	/// `handler` gets the messages of the window.
	pub fn new(class: &str, title: &str, handler: WNDPROC) -> Result<Self> {
		let (class, title) = (HSTRING::from(class), HSTRING::from(title));
		// SAFETY: every string outlives its call.
		unsafe {
			let instance = GetModuleHandleW(None)?.into();
			RegisterClassW(&WNDCLASSW {
				lpfnWndProc: handler,
				hInstance: instance,
				hCursor: LoadCursorW(None, IDC_ARROW)?,
				lpszClassName: windows::core::PCWSTR(class.as_ptr()),
				..Default::default()
			});
			let window = CreateWindowExW(
				WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
				&class,
				&title,
				WS_POPUP,
				0,
				0,
				0,
				0,
				None,
				None,
				Some(instance),
				None,
			)?;
			Ok(Self {
				window,
				shown: false,
				drawing: None,
			})
		}
	}

	pub fn window(&self) -> HWND {
		self.window
	}

	pub fn is_shown(&self) -> bool {
		self.shown
	}

	/// Draws the window and shows it, centred with its top 12% down.
	pub fn show(&mut self, screen: &Screen, size: Size, draw: impl FnOnce(&Canvas)) -> Result<()> {
		let area = screen.area;
		let width = (size.w * screen.scale).ceil() as i32;
		let x = area.left + (area.right - area.left - width) / 2;
		let y = area.top + (area.bottom - area.top) * 12 / 100;
		self.show_at((x, y), size, screen.scale, draw)
	}

	/// Draws the window and shows it with its top left at `at`, in pixels.
	pub fn show_at(
		&mut self,
		at: (i32, i32),
		size: Size,
		scale: f32,
		draw: impl FnOnce(&Canvas),
	) -> Result<()> {
		self.prepare()?;
		let drawing = self.drawing.as_mut().expect("made above");
		let pixels = SIZE {
			cx: (size.w * scale).ceil() as i32,
			cy: (size.h * scale).ceil() as i32,
		};
		let position = POINT { x: at.0, y: at.1 };
		// SAFETY: plain Win32 calls with pointers to locals.
		unsafe {
			let dc = drawing.draw(pixels, scale, draw)?;
			let blend = BLENDFUNCTION {
				BlendOp: AC_SRC_OVER as u8,
				SourceConstantAlpha: 255,
				AlphaFormat: AC_SRC_ALPHA as u8,
				..Default::default()
			};
			UpdateLayeredWindow(
				self.window,
				None,
				Some(&position),
				Some(&pixels),
				Some(dc),
				Some(&POINT::default()),
				COLORREF(0),
				Some(&blend),
				ULW_ALPHA,
			)?;
			let _ = ShowWindow(self.window, SW_SHOWNA);
		}
		self.shown = true;
		Ok(())
	}

	/// Gets ready to measure before anything was drawn.
	pub fn prepare(&mut self) -> Result<()> {
		if self.drawing.is_none() {
			self.drawing = Some(Drawing::new()?);
		}
		Ok(())
	}

	/// Asks for sizes of what is shown.
	pub fn measure<T>(&self, ask: impl FnOnce(&Canvas) -> T) -> Option<T> {
		let drawing = self.drawing.as_ref()?;
		let target = drawing.target.cast().ok()?;
		Some(ask(&Canvas {
			target: &target,
			tools: &drawing.tools,
		}))
	}

	/// Frees everything that was needed for drawing. What is on screen stays,
	/// and the next picture takes a bit longer.
	pub fn rest(&mut self) {
		if self.drawing.take().is_some() {
			return_memory();
		}
	}

	/// Also frees everything that was needed for drawing.
	pub fn hide(&mut self) {
		self.shown = false;
		// SAFETY: our own window.
		let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
		self.drawing = None;
		return_memory();
	}
}

/// Draws without a window.
pub(crate) struct Pictures(Drawing);

impl Pictures {
	/// Loads the fonts, which is slow. Keep it for all pictures.
	pub fn new() -> Result<Self> {
		Ok(Self(Drawing::new()?))
	}

	pub fn draw(&mut self, size: Size, scale: f32, draw: impl FnOnce(&Canvas)) -> Result<Image> {
		let pixels = SIZE {
			cx: (size.w * scale).ceil() as i32,
			cy: (size.h * scale).ceil() as i32,
		};
		self.0.draw(pixels, scale, draw)?;
		let picture = self.0.picture.as_ref().expect("just drawn");
		let length = pixels.cx as usize * pixels.cy as usize * 4;
		// SAFETY: 32 bits per pixel, so rows have no padding. The bitmap lives
		// as long as the picture, and GdiFlush waits until it is finished.
		let bytes = unsafe {
			let _ = GdiFlush();
			slice::from_raw_parts(picture.bits, length).to_vec()
		};
		Ok(Image {
			width: pixels.cx as u32,
			height: pixels.cy as u32,
			pixels: bytes,
		})
	}
}

/// Gives memory that was freed back to Windows, which keeps it otherwise.
fn return_memory() {
	// HEAP_OPTIMIZE_RESOURCES_INFORMATION: version 1, no flags.
	let options = [1u32, 0];
	// SAFETY: `options` is as big as said. Fails harmlessly.
	unsafe {
		let _ = HeapSetInformation(
			None,
			HeapOptimizeResources,
			Some((&raw const options).cast()),
			size_of_val(&options),
		);
	}
}

impl Drawing {
	fn new() -> Result<Self> {
		let tools = Tools::new()?;
		let options = D2D1_RENDER_TARGET_PROPERTIES {
			// Needs no graphics device, and none of its memory.
			r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
			pixelFormat: D2D1_PIXEL_FORMAT {
				format: DXGI_FORMAT_B8G8R8A8_UNORM,
				alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
			},
			..Default::default()
		};
		// SAFETY: a plain COM call.
		let target = unsafe { tools.d2d.CreateDCRenderTarget(&options)? };
		Ok(Self {
			target,
			tools,
			picture: None,
		})
	}

	fn draw(&mut self, size: SIZE, scale: f32, draw: impl FnOnce(&Canvas)) -> Result<HDC> {
		if self.picture.as_ref().is_none_or(|p| p.size != size) {
			self.picture = None;
			self.picture = Some(Picture::new(size)?);
		}
		let dc = self.picture.as_ref().expect("made above").dc;
		let target: ID2D1RenderTarget = self.target.cast()?;
		// SAFETY: the picture outlives the drawing.
		unsafe {
			let area = RECT {
				left: 0,
				top: 0,
				right: size.cx,
				bottom: size.cy,
			};
			self.target.BindDC(dc, &area)?;
			target.SetDpi(96.0 * scale, 96.0 * scale);
			target.BeginDraw();
			target.Clear(Some(&D2D1_COLOR_F::default()));
			// ClearType needs to know what is behind the text.
			target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
			draw(&Canvas {
				target: &target,
				tools: &self.tools,
			});
			target.EndDraw(None, None)?;
		}
		Ok(dc)
	}
}

/// A bitmap in memory that can be drawn on.
struct Picture {
	dc: HDC,
	bitmap: HBITMAP,
	bits: *const u8,
	size: SIZE,
}

impl Picture {
	fn new(size: SIZE) -> Result<Self> {
		let info = BITMAPINFO {
			bmiHeader: BITMAPINFOHEADER {
				biSize: size_of::<BITMAPINFOHEADER>() as u32,
				biWidth: size.cx,
				// Negative means the first row is at the top.
				biHeight: -size.cy,
				biPlanes: 1,
				biBitCount: 32,
				biCompression: BI_RGB.0,
				..Default::default()
			},
			..Default::default()
		};
		// SAFETY: both are freed in `drop`.
		unsafe {
			let mut bits = ptr::null_mut();
			let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
			let dc = CreateCompatibleDC(None);
			SelectObject(dc, bitmap.into());
			Ok(Self {
				dc,
				bitmap,
				bits: bits.cast(),
				size,
			})
		}
	}
}

impl Drop for Picture {
	fn drop(&mut self) {
		// SAFETY: made in `new`. The DC goes first, it still uses the bitmap.
		unsafe {
			let _ = DeleteDC(self.dc);
			let _ = DeleteObject(self.bitmap.into());
		}
	}
}
