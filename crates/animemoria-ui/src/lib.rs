mod client;
mod crop;
mod document;
mod form;
mod palette;
mod pan;
mod still;
mod timeline;
#[cfg(target_os = "macos")]
mod title_bar_macos;
#[cfg(windows)]
mod title_bar_windows;
mod video;

pub use client::{Client, ClientError};
pub use crop::{Crop, CropDrag, Fit, Grip, Shape};
pub use document::{Document, EditError, Kind, open, output_path};
pub use form::{Form, FormError};
pub use palette::{Palette, apply_appearance};
pub use pan::{Composite, PanSource, PanView, compose_pan, extract};
pub use still::Still;
pub use timeline::{Hold, Timeline};
#[cfg(target_os = "macos")]
pub use title_bar_macos::sync_title_bar;
#[cfg(windows)]
pub use title_bar_windows::sync_title_bar;
pub use video::{GifChoice, Video};
