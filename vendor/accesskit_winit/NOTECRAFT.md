# NoteCraft patch

This is `accesskit_winit` 0.34.2, the version egui-winit 0.37 uses, distributed
under the Apache-2.0 license in `LICENSE-APACHE`. It is the bridge between
egui's accessibility tree and the platform's screen reader.

One change, in the Android backend:

- `src/platform_impl/android.rs` finds the view TalkBack explores. The released
  crate reads GameActivity's `mSurfaceView` field and nothing else, so it can
  only run under GameActivity. NoteCraft's activity
  (`android/java/com/alientechsoftware/notecraft/NoteCraftActivity.java`) is a
  NativeActivity, and its `getAccessibilityHost()` returns the view to use
  instead: the same view the soft keyboard talks to. With it, TalkBack reads and
  operates NoteCraft (NoteCraft #673). When the activity returns no view, the
  adapter does nothing: NoteCraft does that on an x86 device running its arm64
  library through ARM translation, which cannot call the native methods
  `accesskit_android` registers and crashed there.

The crate is patched in through `[patch.crates-io]` in the root `Cargo.toml`.
Drop this copy when an accesskit_winit release lets the application name the
view, and egui uses that release.
