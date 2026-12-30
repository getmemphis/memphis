use windows::{
	Win32::{Foundation::*, Graphics::Gdi::*, UI::Shell::*},
	core::{HSTRING, Result},
};

use crate::Image;

/// The icon Windows shows for a file or app. Slow, and needs COM.
pub fn load_icon(path: &HSTRING, pixels: i32) -> Result<Image> {
	// SAFETY: the buffer has the size the header says, and the bitmap is freed
	// after its last use.
	unsafe {
		let item: IShellItemImageFactory = SHCreateItemFromParsingName(path, None)?;
		let size = SIZE {
			cx: pixels,
			cy: pixels,
		};
		let bitmap = item.GetImage(size, SIIGBF_ICONONLY)?;
		let mut info = BITMAP::default();
		let known = GetObjectW(
			bitmap.into(),
			size_of_val(&info) as i32,
			Some((&raw mut info).cast()),
		);
		let (width, height) = (info.bmWidth, info.bmHeight.abs());
		let mut pixels = vec![0; (width * height * 4) as usize];
		let header = BITMAPINFOHEADER {
			biSize: size_of::<BITMAPINFOHEADER>() as u32,
			biWidth: width,
			// From top to bottom.
			biHeight: -height,
			biPlanes: 1,
			biBitCount: 32,
			biCompression: BI_RGB.0,
			..Default::default()
		};
		let screen = GetDC(None);
		let lines = GetDIBits(
			screen,
			bitmap,
			0,
			height as u32,
			Some(pixels.as_mut_ptr().cast()),
			&mut BITMAPINFO {
				bmiHeader: header,
				..Default::default()
			},
			DIB_RGB_COLORS,
		);
		ReleaseDC(None, screen);
		let _ = DeleteObject(bitmap.into());
		if known == 0 || lines == 0 {
			return Err(E_FAIL.into());
		}
		premultiply(&mut pixels);
		Ok(Image {
			width: width as u32,
			height: height as u32,
			pixels,
		})
	}
}

/// The shell doesn't say which kind of pixels it gives.
fn premultiply(pixels: &mut [u8]) {
	let (pixels, _) = pixels.as_chunks_mut::<4>();
	if pixels.iter().all(|p| p[3] == 0) {
		// Without transparency.
		pixels.iter_mut().for_each(|p| p[3] = 255);
	} else if pixels.iter().any(|p| p[..3].iter().any(|c| *c > p[3])) {
		for [b, g, r, a] in pixels {
			for color in [b, g, r] {
				*color = (u16::from(*color) * u16::from(*a) / 255) as u8;
			}
		}
	}
}
