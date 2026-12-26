# quick-preview

A standalone, silent video preview using Switchblade's FilmCraft-backed player.

```sh
cargo run --release -- /path/to/video.mp4
```

The borderless window shows its transport on hover. Space pauses or plays; click or
drag the seek bar to jump. Double click the picture, press F or Enter, or use the
expand button to fill the usable display area. Escape returns to the original size
or closes the window; Q quits. Playback loops. Audio is deferred.

`show(PreviewOptions)` is the host entry point. The current FilmCraft adapter uses
Switchblade's `sb-media` source checkout; making that dependency portable is the
next packaging step before use in another repository.
