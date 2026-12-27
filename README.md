# quick-preview

A standalone, silent video preview using Switchblade's FilmCraft-backed player.

```sh
cargo run --release -- /path/to/video.mp4
```

## Windowless FilmCraft playback

The library also exposes `Session` for apps that own their own window and event loop.
Build with `default-features = false` to omit eframe and wgpu. `Session::new`
starts FilmCraft decoding; poll `take_frame` for RGBA frames, and use `seek` and
`set_playing` for transport. Probe duration off the UI thread with
`Session::duration`. The host controls drawing, keys, and window animation.

## Use from another Rust project

Add the library crate as a dependency:

```toml
[dependencies]
quick-preview = { path = "/Users/nom/src/quick-preview/crates/quick-preview" }
```

Then open a preview from the macOS main thread:

```rust
quick_preview::show(quick_preview::PreviewOptions::new("/path/to/video.mp4"))?;
```

`show` runs the window's event loop and returns when the window closes. The CLI in
this repository is a small example of consuming the library. The library pins
Switchblade's `sb-media` crate to a specific Git revision for FilmCraft playback.

The borderless window shows its transport on hover. Space pauses or plays; click or
drag the seek bar to jump. Double click the picture, press F or Enter, or use the
expand button to snap across the entire display without a macOS fullscreen
Space or window animation. The Dock and menu bar auto-hide, as in Switchblade's
fast fullscreen. Double click again or press Escape to return to the original size;
Escape closes the window at its original size. Q quits.
Drag the video to move the window. Playback loops. Audio is deferred.

The window's first appearance grows into place over 180 ms. Fullscreen toggles
still snap immediately.

Hovering the seekbar shows a small live preview of that point in the clip. The
preview uses a separate FilmCraft player, so it does not disturb the main video.
Both the preview and seekbar clicks land on the preceding indexed keyframe when
the container has a sync-sample table. Without one, FilmCraft requests the target
frame through its decoder.


## Embedded egui viewer

Enable the `ui` feature with default features disabled for a host that already
owns its event loop. Construct `Preview::new(options)` on a worker (it probes
the file), then call `preview.draw(root)` inside egui's `Context::run_ui`.
The host supplies pointer input and handles the Maximized and StartDrag viewport
commands. Reserve host shortcuts by omitting keyboard events. The standalone
window delegates to the same drawing code.
