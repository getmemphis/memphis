use memphis_core::tray::cut_out;
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::*,
		UI::{Shell::*, WindowsAndMessaging::*},
	},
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
		let image = read(bitmap);
		let _ = DeleteObject(bitmap.into());
		let mut image = image?;
		premultiply(&mut image.pixels);
		Ok(image)
	}
}

/// What is in an icon that someone else owns, at its own size.
pub fn icon_image(icon: HICON) -> Result<Image> {
	// SAFETY: the bitmaps are ours, and freed after their last use.
	unsafe {
		let mut info = ICONINFO::default();
		GetIconInfo(icon, &mut info)?;
		let (mask, color) = (read(info.hbmMask), read(info.hbmColor));
		let _ = DeleteObject(info.hbmMask.into());
		let _ = DeleteObject(info.hbmColor.into());
		let mut mask = mask?;
		let mut image = match color {
			Ok(color) => color,
			// Without colors, they are in the lower half of the mask.
			Err(_) => {
				let half = mask.pixels.len() / 2;
				Image {
					width: mask.width,
					height: mask.height / 2,
					pixels: mask.pixels.split_off(half),
				}
			}
		};
		cut_out(&mut image.pixels, &mask.pixels);
		Ok(image)
	}
}

/// The pixels of a bitmap, from top to bottom.
unsafe fn read(bitmap: HBITMAP) -> Result<Image> {
	/// Nobody needs bigger ones, and an app could ask for a lot of memory.
	const MOST: i32 = 1024;
	// SAFETY: the buffer has the size the header says.
	unsafe {
		let mut info = BITMAP::default();
		let known = GetObjectW(
			bitmap.into(),
			size_of_val(&info) as i32,
			Some((&raw mut info).cast()),
		);
		let (width, height) = (info.bmWidth, info.bmHeight.abs());
		if known == 0 || !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) {
			return Err(E_FAIL.into());
		}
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
		if lines == 0 {
			return Err(E_FAIL.into());
		}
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
