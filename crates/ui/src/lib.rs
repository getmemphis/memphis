//! Drawing and windows shared by the memphis programs.
#![cfg(windows)]

pub mod access;
mod canvas;
mod icon;
pub mod preview;
mod settings;
mod window;

pub use canvas::{Align, Canvas, Font, Image, Marks, Rect};
pub use icon::load_icon;
pub use settings::{text_scale, theme};
pub use window::{Panel, Screen, Size};
