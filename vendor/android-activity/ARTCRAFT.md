# ArtCraft Android builder patch

This is `android-activity` 0.6.1 (MIT OR Apache-2.0), the NativeActivity glue winit 0.30
uses. The copy differs from the released crate in two small, builder-owned ways:

- **Non-blocking JNI lifecycle callbacks while the Rust main thread is parked.** The
  builder's Storage Access Framework bridge blocks the egui update loop while Android's
  system document picker is open. The released glue waits on its condition variables for
  the Rust thread to consume lifecycle callbacks (`onPause`, `onResume`, window changes,
  save-state), so opening a picker could stall the Java main thread and trigger an ANR
  after about five seconds. `set_nonblocking_callbacks(true)` (exported from this crate)
  makes those callbacks enqueue their command and return promptly; the parked thread
  applies the queued state in order when it resumes pumping events. Input-queue and window
  updates deduplicate their queued commands so a newer callback cannot be lost while a
  picker is open.
- **Hardware keyboard state.** `hardware_keyboard_connected()` reads the platform's current
  `Configuration` through the remembered asset manager (with a short cache), so the
  builder's touch text bar can stay out of the way when a physical keyboard is attached.

The patch is carried here because the Android shell owns these two integration points and
should not depend on a patched copy in another repository. Remove this copy and its
`[patch.crates-io]` entry when upstream `android-activity` supports non-blocking callbacks
or the builder stops using a blocking system picker.
