//! Drawing and windows shared by the memphis programs.
#![cfg(windows)]

pub mod access;
mod ask;
mod canvas;
pub mod clipboard;
mod icon;
pub mod power;
pub mod power_events;
pub mod preview;
mod program_name;
mod settings;
pub mod sound;
mod window;

pub use canvas::{Align, Canvas, Font, Image, Marks, Rect};
pub use icon::{icon_image, load_icon};
pub use program_name::program_name;
pub use settings::{text_scale, theme};
pub use window::{Panel, Screen, Size};
