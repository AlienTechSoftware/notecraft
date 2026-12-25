# NoteCraft patch

This is `winit` 0.30.13, the version egui and eframe 0.37 use, distributed under
the Apache-2.0 license in `LICENSE`. It is kept here because winit 0.30.13 does
not report two kinds of Wayland input that NoteCraft needs on Linux, and no
0.30.x release will add them: the 0.30 backport of pinch gestures
(rust-windowing/winit#4778) was closed without being merged.

Two changes in the Wayland backend:

- `src/platform_impl/linux/wayland/seat/pointer/pointer_gesture.rs` reports
  touchpad pinch and rotation (`zwp_pointer_gestures_v1`) as
  `WindowEvent::PinchGesture` and `WindowEvent::RotationGesture`, so a pinch
  zooms the page (NoteCraft #64). It follows #4778.
- `src/platform_impl/linux/wayland/seat/tablet.rs` reports pen tablets
  (`zwp_tablet_manager_v2`) as touches with pressure, so a pen draws with
  pressure (NoteCraft #8). The pen's barrel buttons are mouse buttons, the
  lower one the middle and the upper one the right: a client that binds the
  tablet protocol gets them as tool buttons, and without this they did
  nothing, where every other program had a right click. The eraser end of a
  pen is a tool of type `eraser`: its touches have bit 41 (`ERASER_TOUCH_BIT`)
  set in their id, because winit 0.30's `Touch` has no field for the tool.
  egui-winit passes the id on unchanged, and NoteCraft reads the bit in
  `crates/ui-egui/src/stylus.rs`.

Three changes are in the Android backend:

- `src/platform_impl/android/mod.rs` gives a touch a force only when Android
  says the tool is a stylus or its eraser end. The released crate gave every
  contact a force, fingers included, so NoteCraft took every finger for a pen:
  a tap on the page in Type picked up the pen (NoteCraft #665), and fingers
  could not be told from the pen (#667, #670). A contact Android marks as a
  palm, by its tool type or by lifting it with `FLAG_CANCELED`, is reported as
  cancelled rather than ended. Its tests compile only for Android:
  `cargo check --lib --tests --target aarch64-linux-android --no-default-features --features android-native-activity,rwh_06`.
- The same file leaves hover events unhandled. With TalkBack on, a finger
  exploring the screen arrives as hover events; the released crate swallowed
  them, so the screen reader's view never heard them. Unhandled, Android passes
  them on to the activity's views (NoteCraft #673).
- The same file reports modifier keys (`WindowEvent::ModifiersChanged`) from
  the meta state each Android key event carries. The released crate never did,
  so with a hardware keyboard Ctrl+C, Ctrl+V, Ctrl+A and the other shortcuts
  typed their letter instead (NoteCraft #671).

Two changes are in the Windows backend:

- `src/platform_impl/windows/event_loop.rs` gives a touch a force only when
  Windows says the pointer is a pen. The released crate also passed on a
  finger's `POINTER_TOUCH_INFO::pressure`, which is 512 by default, so NoteCraft
  took every finger for a pen: two fingers scrolling drew strokes between them
  (NoteCraft #901). `util.rs` no longer loads `GetPointerTouchInfo`. Read from
  the code, not yet checked on a device.
- The same file gives a touching pen that measures pressure a force of 0 when it
  reads 0, as a light landing can. The released crate gave none, so the pen was
  taken for a finger.

`src/event.rs` and `src/changelog/unreleased.md` document the events on Wayland
and Windows. macOS, X11 and the web build behave as the released crate does.

The copy is kept out of the workspace, so its tests run from its own folder, on Linux:

```sh
cd vendor/winit && cargo test --lib --features wayland,x11 --target-dir target -- tablet pointer_gesture
```

`cargo xtask pre-push` builds the copy as part of the app but does not run these tests.

When egui moves to a winit release that reports these events on Wayland and
gives an Android or Windows finger no force, remove this copy and its line in the
workspace `[patch.crates-io]`.
