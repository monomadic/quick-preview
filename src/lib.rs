//! A small, silent video preview window backed by Switchblade's FilmCraft player.
//! The player remains behind this crate's window boundary so clients only pass a path.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct PreviewOptions {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub autoplay: bool,
}

impl PreviewOptions {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            width: 960,
            height: 540,
            autoplay: true,
        }
    }
}

mod window;
pub use window::show;
