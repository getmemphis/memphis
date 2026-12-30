//! Tells screen readers what the panel shows, through UI Automation.

#![allow(non_upper_case_globals)]

use std::{cell::RefCell, ptr};

use windows::{
	Win32::{
		Foundation::*,
		System::{Com::SAFEARRAY, Ole::*, Variant::*},
		UI::Accessibility::*,
	},
	core::{BSTR, Error, IUnknown, Interface, PCWSTR, Result, implement},
};

/// In pixels on the desktop.
#[derive(Clone, Copy, Default)]
pub struct Place {
	pub left: f64,
	pub top: f64,
	pub width: f64,
	pub height: f64,
}

pub struct Item {
	pub id: String,
	pub name: String,
	pub detail: String,
	pub place: Place,
}

pub struct Content {
	pub window: HWND,
	pub text: String,
	pub text_place: Place,
	/// Something to know about the results.
	pub help: String,
	/// The visible entries.
	pub items: Vec<Item>,
	pub selected: usize,
	/// The user moved to an entry, so that one is read and not the text.
	pub reading_list: bool,
}

thread_local! {
	static CONTENT: RefCell<Option<Content>> = const { RefCell::new(None) };
}

fn content<T>(ask: impl FnOnce(&Content) -> Option<T>) -> Option<T> {
	CONTENT.with_borrow(|c| ask(c.as_ref()?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
	Window,
	Text,
	List,
	Item(usize),
}

#[implement(
	IRawElementProviderSimple,
	IRawElementProviderFragment,
	IRawElementProviderFragmentRoot,
	IValueProvider,
	ISelectionProvider,
	ISelectionItemProvider,
	Agile = false
)]
struct Element {
	/// An `HWND`. Raw pointers aren't allowed here.
	window: isize,
	part: Part,
}

/// Answers `WM_GETOBJECT`.
pub fn provide(window: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
	let root: IRawElementProviderSimple = Element {
		window: window.0 as isize,
		part: Part::Window,
	}
	.into();
	// SAFETY: passes on what Windows gave us.
	unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &root) }
}

pub fn show(new: Content) {
	let window = new.window.0 as isize;
	let item = |c: &Content| c.items.get(c.selected).map(|i| i.id.clone());
	let (text, before) = content(|c| Some((c.text.clone(), item(c)))).unwrap_or_default();
	let first = content(|_| Some(())).is_none();
	let (typed, selected) = (new.text != text, item(&new) != before);
	let part = match new.reading_list {
		true if !new.items.is_empty() => Part::Item(new.selected),
		_ => Part::Text,
	};
	CONTENT.set(Some(new));
	// SAFETY: always works.
	if !unsafe { UiaClientsAreListening() }.as_bool() {
		return;
	}
	let raise = |part, event| {
		let element: IRawElementProviderSimple = Element { window, part }.into();
		// SAFETY: a plain COM call.
		let _ = unsafe { UiaRaiseAutomationEvent(&element, event) };
	};
	if first || typed || part != Part::Text && selected {
		raise(part, UIA_AutomationFocusChangedEventId);
	}
	if selected && part != Part::Text {
		raise(part, UIA_SelectionItem_ElementSelectedEventId);
	}
	if typed {
		raise(Part::Text, UIA_Text_TextChangedEventId);
	}
}

pub fn hidden() {
	CONTENT.set(None);
}

/// Null, but not an error.
fn nothing<T>() -> Result<T> {
	Err(Error::empty())
}

fn gone() -> Error {
	Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

/// `values` point to numbers, or are COM objects.
fn array(kind: VARENUM, values: &[*const std::ffi::c_void]) -> Result<*mut SAFEARRAY> {
	// SAFETY: as big as there are values. Whoever asked frees it.
	unsafe {
		let array = SafeArrayCreateVector(kind, 0, values.len() as u32);
		if array.is_null() {
			return Err(E_OUTOFMEMORY.into());
		}
		for (at, value) in (0i32..).zip(values) {
			SafeArrayPutElement(array, &at, *value)?;
		}
		Ok(array)
	}
}

impl Element_Impl {
	fn other(&self, part: Part) -> Element {
		Element {
			window: self.window,
			part,
		}
	}

	fn item<T>(&self, ask: impl FnOnce(&Item) -> T) -> Result<T> {
		let Part::Item(at) = self.part else {
			return Err(gone());
		};
		content(|c| c.items.get(at).map(ask)).ok_or_else(gone)
	}
}

impl IRawElementProviderSimple_Impl for Element_Impl {
	fn ProviderOptions(&self) -> Result<ProviderOptions> {
		Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
	}

	fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
		let fits = matches!(
			(self.part, pattern),
			(Part::Text, UIA_ValuePatternId)
				| (Part::List, UIA_SelectionPatternId)
				| (Part::Item(_), UIA_SelectionItemPatternId)
		);
		if !fits {
			return nothing();
		}
		let element: IRawElementProviderSimple = self.other(self.part).into();
		element.cast()
	}

	fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
		let text = |text: &str| VARIANT::from(BSTR::from(text));
		Ok(match property {
			UIA_ControlTypePropertyId => VARIANT::from(match self.part {
				Part::Window => UIA_PaneControlTypeId.0,
				Part::Text => UIA_EditControlTypeId.0,
				Part::List => UIA_ListControlTypeId.0,
				Part::Item(_) => UIA_ListItemControlTypeId.0,
			}),
			UIA_NamePropertyId => match self.part {
				Part::Window => text("Launcher"),
				Part::Text => text("Open something"),
				Part::List => text("Results"),
				Part::Item(_) => text(&self.item(|i| i.name.clone())?),
			},
			UIA_ItemStatusPropertyId if matches!(self.part, Part::Item(_)) => {
				text(&self.item(|i| i.detail.clone())?)
			}
			UIA_HelpTextPropertyId if self.part == Part::Text => {
				text(&content(|c| Some(c.help.clone())).unwrap_or_default())
			}
			UIA_AutomationIdPropertyId => match self.part {
				Part::Window => text("launcher"),
				Part::Text => text("text"),
				Part::List => text("results"),
				Part::Item(_) => text(&self.item(|i| i.id.clone())?),
			},
			UIA_IsEnabledPropertyId => VARIANT::from(true),
			UIA_IsKeyboardFocusablePropertyId => {
				VARIANT::from(matches!(self.part, Part::Text | Part::Item(_)))
			}
			UIA_HasKeyboardFocusPropertyId => VARIANT::from(content(focus) == Some(self.part)),
			_ => return nothing(),
		})
	}

	fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
		if self.part != Part::Window {
			return nothing();
		}
		// SAFETY: our own window.
		unsafe { UiaHostProviderFromHwnd(HWND(self.window as *mut _)) }
	}
}

/// What a screen reader should read.
fn focus(content: &Content) -> Option<Part> {
	Some(match content.reading_list {
		true if content.selected < content.items.len() => Part::Item(content.selected),
		_ => Part::Text,
	})
}

impl IRawElementProviderFragment_Impl for Element_Impl {
	fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
		let count = content(|c| Some(c.items.len())).unwrap_or(0);
		let part = match (self.part, direction) {
			(Part::Window, NavigateDirection_FirstChild) => Part::Text,
			(Part::Window, NavigateDirection_LastChild) => Part::List,
			(Part::Text | Part::List, NavigateDirection_Parent) => Part::Window,
			(Part::Text, NavigateDirection_NextSibling) => Part::List,
			(Part::List, NavigateDirection_PreviousSibling) => Part::Text,
			(Part::List, NavigateDirection_FirstChild) if count > 0 => Part::Item(0),
			(Part::List, NavigateDirection_LastChild) if count > 0 => Part::Item(count - 1),
			(Part::Item(_), NavigateDirection_Parent) => Part::List,
			(Part::Item(at), NavigateDirection_NextSibling) if at + 1 < count => Part::Item(at + 1),
			(Part::Item(at), NavigateDirection_PreviousSibling) if at > 0 => Part::Item(at - 1),
			_ => return nothing(),
		};
		Ok(self.other(part).into())
	}

	fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
		let id = match self.part {
			// Windows makes the one of the window.
			Part::Window => return Ok(ptr::null_mut()),
			Part::Text => 1,
			Part::List => 2,
			Part::Item(at) => 10 + at as i32,
		};
		let ids = [UiaAppendRuntimeId as i32, id];
		array(
			VT_I4,
			&[(&raw const ids[0]).cast(), (&raw const ids[1]).cast()],
		)
	}

	fn BoundingRectangle(&self) -> Result<UiaRect> {
		let place = match self.part {
			Part::Window => return Ok(UiaRect::default()),
			Part::Text => content(|c| Some(c.text_place)),
			Part::Item(_) => Some(self.item(|i| i.place)?),
			Part::List => content(|c| {
				let (first, last) = (c.items.first()?.place, c.items.last()?.place);
				Some(Place {
					height: last.top + last.height - first.top,
					..first
				})
			}),
		};
		let place = place.unwrap_or_default();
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
		Ok(self.other(Part::Window).into())
	}
}

impl IRawElementProviderFragmentRoot_Impl for Element_Impl {
	fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
		let inside =
			|p: &Place| x >= p.left && x < p.left + p.width && y >= p.top && y < p.top + p.height;
		let part = content(|c| {
			let item = c
				.items
				.iter()
				.position(|i| inside(&i.place))
				.map(Part::Item);
			item.or(inside(&c.text_place).then_some(Part::Text))
		});
		Ok(self.other(part.unwrap_or(Part::Window)).into())
	}

	fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
		match content(focus) {
			Some(part) => Ok(self.other(part).into()),
			None => nothing(),
		}
	}
}

impl IValueProvider_Impl for Element_Impl {
	fn SetValue(&self, _: &PCWSTR) -> Result<()> {
		Err(E_NOTIMPL.into())
	}

	fn Value(&self) -> Result<BSTR> {
		Ok(content(|c| Some(BSTR::from(&c.text))).unwrap_or_default())
	}

	fn IsReadOnly(&self) -> Result<windows::core::BOOL> {
		Ok(false.into())
	}
}

impl ISelectionProvider_Impl for Element_Impl {
	fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
		let selected = content(|c| (c.selected < c.items.len()).then_some(c.selected));
		let items = selected.map(|at| IRawElementProviderSimple::from(self.other(Part::Item(at))));
		let items: Vec<_> = items.iter().map(|i| i.as_raw().cast_const()).collect();
		array(VT_UNKNOWN, &items)
	}

	fn CanSelectMultiple(&self) -> Result<windows::core::BOOL> {
		Ok(false.into())
	}

	fn IsSelectionRequired(&self) -> Result<windows::core::BOOL> {
		Ok(false.into())
	}
}

impl ISelectionItemProvider_Impl for Element_Impl {
	fn Select(&self) -> Result<()> {
		Err(E_NOTIMPL.into())
	}

	fn AddToSelection(&self) -> Result<()> {
		Err(E_NOTIMPL.into())
	}

	fn RemoveFromSelection(&self) -> Result<()> {
		Err(E_NOTIMPL.into())
	}

	fn IsSelected(&self) -> Result<windows::core::BOOL> {
		let selected = content(|c| Some(c.selected));
		Ok((selected.map(Part::Item) == Some(self.part)).into())
	}

	fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
		Ok(self.other(Part::List).into())
	}
}
