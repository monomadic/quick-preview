use std::path::{Path, PathBuf};

use sb_media::SeekablePlayer;

/// FilmCraft playback without a window or event loop. Hosts own drawing and input.
pub struct Session {
    path: PathBuf,
    width: u32,
    height: u32,
    player: Option<SeekablePlayer>,
    position: f64,
    playing: bool,
}

impl Session {
    pub fn new(path: impl Into<PathBuf>, width: u32, height: u32, at: f64) -> Option<Self> {
        let path = path.into();
        let player = SeekablePlayer::spawn(&path, width, height, at, None)?;
        Some(Self {
            path,
            width,
            height,
            player: Some(player),
            position: at,
            playing: true,
        })
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn position(&self) -> f64 {
        self.position
    }
    pub fn playing(&self) -> bool {
        self.playing
    }
    pub fn failed(&self) -> bool {
        self.player.as_ref().is_some_and(SeekablePlayer::failed)
    }

    /// Returns the newest decoded RGBA frame and its presentation position.
    pub fn take_frame(&mut self) -> Option<(Vec<u8>, f64)> {
        let player = self.player.as_ref()?;
        let frame = player.take_frame()?;
        self.position = player.position();
        if !self.playing {
            self.player = None;
        }
        Some((frame, self.position))
    }

    pub fn set_playing(&mut self, playing: bool) {
        if playing == self.playing {
            return;
        }
        self.playing = playing;
        self.player = if playing {
            SeekablePlayer::spawn(&self.path, self.width, self.height, self.position, None)
        } else {
            None
        };
    }

    pub fn seek(&mut self, time: f64) {
        self.position = time.max(0.0);
        if let Some(player) = &self.player {
            player.seek(self.position, false);
        } else {
            self.player =
                SeekablePlayer::spawn(&self.path, self.width, self.height, self.position, None);
        }
    }

    /// Probe metadata outside the host's rendering loop.
    pub fn duration(path: &Path) -> Option<f64> {
        sb_media::probe(path)?.duration
    }
}
