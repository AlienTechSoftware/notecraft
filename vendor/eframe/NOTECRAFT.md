# NoteCraft patch

This is `eframe` 0.37.0, the egui window NoteCraft runs in. The crate is offered
under MIT or Apache-2.0; NoteCraft takes it under Apache-2.0, whose text is in
`LICENSE-APACHE`.

One change:

- `src/lib.rs` no longer refuses the `accesskit` feature together with
  `android-native-activity`. The check was there because `accesskit_winit` could
  only find GameActivity's view. NoteCraft's vendored copy of `accesskit_winit`
  (`vendor/accesskit_winit/NOTECRAFT.md`) asks the activity for its view instead,
  so the Android APK, a NativeActivity, gets egui's accessibility tree for
  TalkBack (NoteCraft #673). Nothing else in the crate changed.

The crate is patched in through `[patch.crates-io]` in the root `Cargo.toml`.
Drop this copy together with the `accesskit_winit` one, when an `accesskit_winit`
release lets the application name the view and egui uses that release.
