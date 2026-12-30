//! Reads pictures, in every format Windows knows.

use memphis_core::wallpaper::{Wallpaper, part};
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Imaging::*,
		System::Com::*,
		UI::WindowsAndMessaging::{
			SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
		},
	},
	core::{HSTRING, Result},
};

macro_rules! ours {
	($wanted:expr, $($name:literal),*) => {
		match $wanted {
			$($name => Some(include_bytes!(
				concat!("../../../assets/wallpapers/memphis-", $name, ".png")
			).as_slice()),)*
			_ => None,
		}
	};
}

fn ours(name: &str) -> Option<&'static [u8]> {
	ours!(
		name,
		"afterhours",
		"arcade",
		"arches",
		"echo",
		"gallery",
		"quarters",
		"skyline",
		"terrazzo",
		"tiles"
	)
}

/// The path of the one picked in Windows. Empty if it is just a color.
fn of_windows() -> String {
	let mut path = [0u16; 1024];
	// SAFETY: the buffer is as big as said.
	let _ = unsafe {
		SystemParametersInfoW(
			SPI_GETDESKWALLPAPER,
			path.len() as u32,
			Some(path.as_mut_ptr().cast()),
			SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
		)
	};
	let end = path.iter().position(|c| *c == 0).unwrap_or(0);
	String::from_utf16_lossy(&path[..end])
}

/// The pixels for a screen of this size, from the top left, as BGRX.
pub fn load(wallpaper: &Wallpaper, screen: (u32, u32)) -> Result<Vec<u8>> {
	// SAFETY: plain COM calls. The stream only reads what lives forever.
	unsafe {
		let factory: IWICImagingFactory =
			CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
		let from_file = |path: &str| {
			factory.CreateDecoderFromFilename(
				&HSTRING::from(path),
				None,
				GENERIC_READ,
				WICDecodeMetadataCacheOnDemand,
			)
		};
		let decoder = match wallpaper {
			Wallpaper::File(path) => from_file(path)?,
			Wallpaper::Windows => from_file(&of_windows())?,
			Wallpaper::Ours(name) => {
				let stream = factory.CreateStream()?;
				stream.InitializeFromMemory(ours(name).ok_or(E_INVALIDARG)?)?;
				let when = WICDecodeMetadataCacheOnDemand;
				factory.CreateDecoderFromStream(&stream, std::ptr::null(), when)?
			}
		};
		let frame = decoder.GetFrame(0)?;
		let (mut w, mut h) = (0, 0);
		frame.GetSize(&mut w, &mut h)?;
		let (x, y, w, h) = part((w, h), screen).ok_or(E_INVALIDARG)?;
		let clipped = factory.CreateBitmapClipper()?;
		let area = WICRect {
			X: x as i32,
			Y: y as i32,
			Width: w as i32,
			Height: h as i32,
		};
		clipped.Initialize(&frame, &area)?;
		let colors = factory.CreateFormatConverter()?;
		colors.Initialize(
			&clipped,
			&GUID_WICPixelFormat32bppBGR,
			WICBitmapDitherTypeNone,
			None,
			0.0,
			WICBitmapPaletteTypeCustom,
		)?;
		let scaled = factory.CreateBitmapScaler()?;
		let how = WICBitmapInterpolationModeFant;
		scaled.Initialize(&colors, screen.0, screen.1, how)?;
		let mut pixels = vec![0; screen.0 as usize * screen.1 as usize * 4];
		scaled.CopyPixels(std::ptr::null(), screen.0 * 4, &mut pixels)?;
		Ok(pixels)
	}
}
