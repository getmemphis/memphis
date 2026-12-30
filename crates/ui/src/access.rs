//! Tells screen readers what is in a window, through UI Automation. For
//! windows that are a row or list of things to press.

#![allow(non_upper_case_globals)]

use std::{cell::RefCell, collections::HashMap, ptr};

use windows::{
	Win32::{
		Foundation::*,
		System::{Com::SAFEARRAY, Ole::*, Variant::*},
		UI::{Accessibility::*, WindowsAndMessaging::*},
	},
	core::{BSTR, Error, IUnknown, Interface, PCWSTR, Result, implement},
};

/// A screen reader pressed the control with the number in `wparam`.
pub const PRESSED: u32 = WM_APP + 32;
/// It moved the slider with the number in `wparam` to the value in `lparam`.
pub const MOVED: u32 = WM_APP + 33;

/// It wrote something into the field with the number in `wparam`. A
/// `Box<String>` is in `lparam`.
pub const TYPED: u32 = WM_APP + 34;

/// In pixels on the desktop.
#[derive(Clone, Copy, Default)]
pub struct Place {
	pub left: f64,
	pub top: f64,
	pub width: f64,
	pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	/// Only says something.
	Text,
	Button,
	/// Switched on or off.
	Switch(bool),
	/// 0 to 100.
	Slider(u8),
	/// For text, which is the status. Secret ones are only told as dots.
	Field {
		secret: bool,
	},
}

pub struct Control {
	/// Stays the same as long as it means the same.
	pub id: String,
	pub name: String,
	/// More about how it is right now.
	pub status: String,
	pub kind: Kind,
	pub place: Place,
}

pub struct Content {
	pub name: String,
	pub controls: Vec<Control>,
	/// Has the keyboard.
	pub focus: Option<usize>,
}

thread_local! {
	static WINDOWS: RefCell<HashMap<isize, Content>> = RefCell::new(HashMap::new());
}

#[implement(
	IRawElementProviderSimple,
	IRawElementProviderFragment,
	IRawElementProviderFragmentRoot,
	IInvokeProvider,
	IToggleProvider,
	IRangeValueProvider,
	IValueProvider,
	Agile = false
)]
struct Element {
	/// An `HWND`. Raw pointers aren't allowed here.
	window: isize,
	/// None for the window itself.
	control: Option<usize>,
}

/// Answers `WM_GETOBJECT`, if `lparam` is `UiaRootObjectId`.
pub fn provide(window: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
	let root: IRawElementProviderSimple = Element {
		window: window.0 as isize,
		control: None,
	}
	.into();
	// SAFETY: passes on what Windows gave us.
	unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &root) }
}

pub fn show(window: HWND, new: Content) {
	let window = window.0 as isize;
	let focused = |c: &Content| Some(c.controls.get(c.focus?)?.id.clone());
	let now = focused(&new);
	let focus = new.focus;
	let old = WINDOWS.with_borrow_mut(|w| w.insert(window, new));
	let moved = now.is_some() && now != old.as_ref().and_then(focused);
	// SAFETY: always works.
	if moved && unsafe { UiaClientsAreListening() }.as_bool() {
		let element: IRawElementProviderSimple = Element {
			window,
			control: focus,
		}
		.into();
		// SAFETY: a plain COM call.
		let _ = unsafe { UiaRaiseAutomationEvent(&element, UIA_AutomationFocusChangedEventId) };
	}
}

pub fn hidden(window: HWND) {
	WINDOWS.with_borrow_mut(|w| w.remove(&(window.0 as isize)));
}

/// Reads a text out, instead of an earlier one that is still being read.
pub fn announce(window: HWND, text: &str) {
	// SAFETY: plain COM calls.
	unsafe {
		if UiaClientsAreListening().as_bool() {
			let element: IRawElementProviderSimple = Element {
				window: window.0 as isize,
				control: None,
			}
			.into();
			let _ = UiaRaiseNotificationEvent(
				&element,
				NotificationKind_Other,
				NotificationProcessing_ImportantMostRecent,
				&BSTR::from(text),
				&BSTR::from("memphis"),
			);
		}
	}
}

/// Null, but not an error.
fn nothing<T>() -> Result<T> {
	Err(Error::empty())
}

fn gone() -> Error {
	Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

impl Element {
	fn content<T>(&self, ask: impl FnOnce(&Content) -> Option<T>) -> Option<T> {
		WINDOWS.with_borrow(|w| ask(w.get(&self.window)?))
	}

	fn ask<T>(&self, ask: impl FnOnce(&Control) -> T) -> Result<T> {
		let at = self.control.ok_or_else(gone)?;
		self.content(|c| c.controls.get(at).map(ask))
			.ok_or_else(gone)
	}

	fn other(&self, control: Option<usize>) -> Element {
		Element {
			window: self.window,
			control,
		}
	}
}

impl IRawElementProviderSimple_Impl for Element_Impl {
	fn ProviderOptions(&self) -> Result<ProviderOptions> {
		Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
	}

	fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
		let fits = matches!(
			(self.ask(|c| c.kind), pattern),
			(Ok(Kind::Button), UIA_InvokePatternId)
				| (Ok(Kind::Switch(_)), UIA_TogglePatternId)
				| (Ok(Kind::Slider(_)), UIA_RangeValuePatternId)
				| (Ok(Kind::Field { .. }), UIA_ValuePatternId)
		);
		if !fits {
			return nothing();
		}
		let element: IRawElementProviderSimple = self.other(self.control).into();
		element.cast()
	}

	fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
		let text = |text: &str| VARIANT::from(BSTR::from(text));
		if self.control.is_none() {
			return Ok(match property {
				UIA_ControlTypePropertyId => VARIANT::from(UIA_ToolBarControlTypeId.0),
				UIA_NamePropertyId => {
					text(&self.content(|c| Some(c.name.clone())).unwrap_or_default())
				}
				_ => return nothing(),
			});
		}
		Ok(match property {
			UIA_ControlTypePropertyId => VARIANT::from(match self.ask(|c| c.kind)? {
				Kind::Text => UIA_TextControlTypeId.0,
				Kind::Button | Kind::Switch(_) => UIA_ButtonControlTypeId.0,
				Kind::Slider(_) => UIA_SliderControlTypeId.0,
				Kind::Field { .. } => UIA_EditControlTypeId.0,
			}),
			UIA_NamePropertyId => text(&self.ask(|c| c.name.clone())?),
			UIA_ItemStatusPropertyId => text(&self.ask(|c| c.status.clone())?),
			UIA_IsPasswordPropertyId => {
				VARIANT::from(self.ask(|c| c.kind == Kind::Field { secret: true })?)
			}
			UIA_AutomationIdPropertyId => text(&self.ask(|c| c.id.clone())?),
			UIA_IsEnabledPropertyId => VARIANT::from(true),
			UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
			UIA_HasKeyboardFocusPropertyId => {
				VARIANT::from(self.content(|c| c.focus) == self.control)
			}
			_ => return nothing(),
		})
	}

	fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
		if self.control.is_some() {
			return nothing();
		}
		// SAFETY: our own window.
		unsafe { UiaHostProviderFromHwnd(HWND(self.window as *mut _)) }
	}
}

impl IRawElementProviderFragment_Impl for Element_Impl {
	fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
		let count = self.content(|c| Some(c.controls.len())).unwrap_or(0);
		let to = match (self.control, direction) {
			(None, NavigateDirection_FirstChild) if count > 0 => Some(0),
			(None, NavigateDirection_LastChild) if count > 0 => Some(count - 1),
			(Some(_), NavigateDirection_Parent) => None,
			(Some(at), NavigateDirection_NextSibling) if at + 1 < count => Some(at + 1),
			(Some(at), NavigateDirection_PreviousSibling) if at > 0 => Some(at - 1),
			_ => return nothing(),
		};
		Ok(self.other(to).into())
	}

	fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
		// Windows makes the one of the window.
		let Some(at) = self.control else {
			return Ok(ptr::null_mut());
		};
		let ids = [UiaAppendRuntimeId as i32, 1 + at as i32];
		// SAFETY: as big as there are ids. Whoever asked frees it.
		unsafe {
			let array = SafeArrayCreateVector(VT_I4, 0, ids.len() as u32);
			if array.is_null() {
				return Err(E_OUTOFMEMORY.into());
			}
			for (at, id) in (0i32..).zip(&ids) {
				SafeArrayPutElement(array, &at, (&raw const *id).cast())?;
			}
			Ok(array)
		}
	}

	fn BoundingRectangle(&self) -> Result<UiaRect> {
		if self.control.is_none() {
			return Ok(UiaRect::default());
		}
		let place = self.ask(|c| c.place)?;
		Ok(UiaRect {
			left: place.left,
			top: place.top,
			width: place.width,
			height: place.height,
		})
	}

	fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
		Ok(ptr::null_mut())
	}

	fn SetFocus(&self) -> Result<()> {
		Ok(())
	}

	fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
		Ok(self.other(None).into())
	}
}

impl IRawElementProviderFragmentRoot_Impl for Element_Impl {
	fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
		let inside =
			|p: &Place| x >= p.left && x < p.left + p.width && y >= p.top && y < p.top + p.height;
		let at = self.content(|c| c.controls.iter().position(|c| inside(&c.place)));
		Ok(self.other(at).into())
	}

	fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
		match self.content(|c| c.focus) {
			Some(at) => Ok(self.other(Some(at)).into()),
			None => nothing(),
		}
	}
}

impl Element {
	/// Later, so the screen reader doesn't have to wait for it.
	fn post(&self, message: u32, value: isize) -> Result<()> {
		let at = self.control.ok_or_else(gone)?;
		let window = HWND(self.window as *mut _);
		// SAFETY: accepts any handle.
		unsafe { PostMessageW(Some(window), message, WPARAM(at), LPARAM(value)) }
	}
}

impl IInvokeProvider_Impl for Element_Impl {
	fn Invoke(&self) -> Result<()> {
		self.post(PRESSED, 0)
	}
}

impl IToggleProvider_Impl for Element_Impl {
	fn Toggle(&self) -> Result<()> {
		self.post(PRESSED, 0)
	}

	fn ToggleState(&self) -> Result<ToggleState> {
		Ok(match self.ask(|c| c.kind)? {
			Kind::Switch(true) => ToggleState_On,
			_ => ToggleState_Off,
		})
	}
}

impl IValueProvider_Impl for Element_Impl {
	fn SetValue(&self, value: &PCWSTR) -> Result<()> {
		// SAFETY: Windows gives a text that ends.
		let text = unsafe { value.to_string() }.unwrap_or_default();
		let text = Box::into_raw(Box::new(text));
		let sent = self.post(TYPED, text as isize);
		if sent.is_err() {
			// SAFETY: made above, and nobody got it.
			drop(unsafe { Box::from_raw(text) });
		}
		sent
	}

	fn Value(&self) -> Result<BSTR> {
		self.ask(|c| BSTR::from(&c.status))
	}

	fn IsReadOnly(&self) -> Result<windows::core::BOOL> {
		Ok(false.into())
	}
}

impl IRangeValueProvider_Impl for Element_Impl {
	fn SetValue(&self, value: f64) -> Result<()> {
		self.post(MOVED, value.clamp(0.0, 100.0) as isize)
	}

	fn Value(&self) -> Result<f64> {
		Ok(match self.ask(|c| c.kind)? {
			Kind::Slider(value) => value.into(),
			_ => 0.0,
		})
	}

	fn IsReadOnly(&self) -> Result<windows::core::BOOL> {
		Ok(false.into())
	}

	fn Maximum(&self) -> Result<f64> {
		Ok(100.0)
	}

	fn Minimum(&self) -> Result<f64> {
		Ok(0.0)
	}

	fn LargeChange(&self) -> Result<f64> {
		Ok(10.0)
	}

	fn SmallChange(&self) -> Result<f64> {
		Ok(2.0)
	}
}
