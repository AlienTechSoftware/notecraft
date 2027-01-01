# NoteCraft patch

This is `eframe` 0.37.0, the egui window NoteCraft runs in. The crate is offered
under MIT or Apache-2.0; NoteCraft takes it under Apache-2.0, whose text is in
`LICENSE-APACHE`.

Changes:

- `src/web/web_painter_cpu.rs` and `src/web/software_raster.rs` (new), with
  `WebOptions::software`: a CPU painter onto a 2D canvas, so the web build still
  draws in a browser that can create neither a WebGPU nor a WebGL context.
  Paint callbacks are skipped. `apps/notecraft-web` tests the rasterizer
  natively.
- `src/lib.rs` no longer refuses the `accesskit` feature together with
  `android-native-activity`. The check was there because `accesskit_winit` could
  only find GameActivity's view. NoteCraft's vendored copy of `accesskit_winit`
  (`vendor/accesskit_winit/NOTECRAFT.md`) asks the activity for its view instead,
  so the Android APK, a NativeActivity, gets egui's accessibility tree for
  TalkBack (NoteCraft #673).
- `src/native/wgpu_integration.rs` gives each child window (a deferred or immediate
  viewport) its own AccessKit adapter, as eframe does for the root window, so a
  second note window or Quick Note exposes controls to Windows UI Automation
  (NoteCraft #576); a real screen reader has not been verified. The adapter must exist before a window is first
  shown, so the child is created hidden and shown once the adapter is in place.
- `src/native/macos.rs` places the native window controls on the left (NoteCraft #794).

The crate is patched in through `[patch.crates-io]` in the root `Cargo.toml`.
Drop this copy together with the `accesskit_winit` one, when an `accesskit_winit`
release lets the application name the view and egui uses that release.
