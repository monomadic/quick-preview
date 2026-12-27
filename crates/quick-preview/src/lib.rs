//! A small, silent video preview window backed by Switchblade's FilmCraft player.
//!
//! Add `quick-preview` as a path dependency, then call [`show`] on the macOS
//! main thread. It opens a window and runs its event loop until the window closes.
//!
//! ```no_run
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     quick_preview::show(quick_preview::PreviewOptions::new("clip.mp4"))?;
//!     Ok(())
//! }
//! ```

use std::path::PathBuf;

/// Settings for one preview window. Video starts playing silently by default.
#[derive(Clone, Debug)]
pub struct PreviewOptions {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub autoplay: bool,
}

impl PreviewOptions {
    /// Preview a local video file at 960 × 540, with autoplay enabled.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            width: 960,
            height: 540,
            autoplay: true,
        }
    }
}

#[cfg(feature = "ui")]
mod window;
#[cfg(feature = "ui")]
pub use window::Preview;
#[cfg(feature = "window")]
pub use window::show;
mod session;
pub use session::Session;
