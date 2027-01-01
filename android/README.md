# NoteCraft for Android

The Android app: the same egui window as the desktop, in an APK for 64-bit ARM phones and
tablets with Android 8 (API 26) or later. An x86_64 APK can be built for emulators.

The app is built by the **ArtCraft Android builder shell**, adapted to NoteCraft's own Android
identity and build workflow. The shell adds the builder's Android integrations without changing
the package id, launch activity, output paths or release signing contract.

## How it is put together

- **The activity** is `NoteCraftActivity` ([`java/`](java/com/alientechsoftware/notecraft)), a
  small subclass of Android's own `android.app.NativeActivity`
  ([`AndroidManifest.xml`](AndroidManifest.xml)). It loads `libnotecraft_android.so`, built from
  this crate, and calls its `android_main` ([`src/activity.rs`](src/activity.rs)). The Java side
  holds only what Rust cannot reach without it: the system clipboard, the view the soft keyboard
  and TalkBack talk to (`InputView`), the ArtCraft SAF picker (`SafBridge`), and access to shared
  storage. Rust calls its methods through JNI ([`crates/ui-egui/src/java.android.rs`](../crates/ui-egui/src/java.android.rs));
  `build.sh` compiles the Java sources with `javac` and `d8` into `classes.dex`.
- **The window** is eframe's native-activity backend drawing with wgpu. The builder shell starts
  it on **OpenGL ES** for predictable Android driver support and records a startup marker so an
  interrupted launch does not leave a stale half-initialised graphics stack. It runs
  `NoteCraftApp` from `crates/ui-egui`, with small hook points so Android dialogs enable
  themselves when the SAF picker is available. Narrower than 600 points the window uses the
  phone layout ([`crates/ui-egui/src/compact.rs`](../crates/ui-egui/src/compact.rs)).
- **Storage** ([`src/storage.rs`](src/storage.rs)): settings and logs in the app's internal
  storage; notebooks in `Android/data/com.alientechsoftware.notecraft/files/NoteCraft`, which can
  be copied off the device over USB.
- **The Welcome notebook** ([`src/welcome.rs`](src/welcome.rs)): both editions travel in one APK
  asset, are unpacked into internal storage once per version, and the first-use wizard copies the
  chosen edition into the notebooks folder, as on the desktop.
- **Back** closes a dialog, the File screen, the Tags Summary or the page templates, then turns a full-window page back
  into the notebooks list.
- **The soft keyboard** opens while a block of the page has the caret, and for text boxes. It
  composes through `InputView`'s input connection: suggestions, autocorrect, swipe typing and input
  methods that convert (Chinese, Japanese, Korean) send the words being composed, which the page
  shows underlined until they are committed ([`crates/ui-egui/src/softkeyboard.rs`](../crates/ui-egui/src/softkeyboard.rs)).
- **TalkBack** reads egui's accessibility tree through the vendored `accesskit_winit`
  ([`vendor/accesskit_winit/NOTECRAFT.md`](../vendor/accesskit_winit/NOTECRAFT.md)), hosted on
  `InputView`.
- **Folders anywhere.** With "All files access" (Android 11 and later) or the storage permission
  (Android 8 to 10), Open, Import, Add file and Change notebooks folder browse the phone's storage
  in the window itself ([`crates/ui-egui/src/browse.rs`](../crates/ui-egui/src/browse.rs)), so a
  folder Syncthing or a cloud app keeps in step opens as on the desktop.
- **ArtCraft SAF picker (`src/saf.rs`, `SafBridge.java`).** `rfd` dialogs on Android (Save a
  Picture As, PDF/export destinations, and other file dialogs) open Android's own Storage Access
  Framework picker. Picked documents are staged under the app's external `media/` folder and
  saved files are streamed back to the chosen `content://` URI when the app writes them. Folder
  destinations need ordinary filesystem access, so when "All files access" is missing the picker
  asks for it first and then opens the folder chooser. The
  blocking picker is safe because the vendored `android-activity`
  ([`vendor/android-activity/ARTCRAFT.md`](../vendor/android-activity/ARTCRAFT.md)) can enqueue
  lifecycle callbacks instead of stalling the Java main thread while the Rust frame waits.
- **Android display and touch settings (`crates/ui-egui/src/android_fullscreen.rs`).** Options >
  General has an Android card for the ArtCraft builder settings: Fullscreen (Immersive Mode),
  Redraw screen when virtual keyboard is open, and the right-click hold delay (135–4000 ms). The
  fullscreen and keyboard preferences persist in `artcraft_prefs`; the hold delay is read by the
  touch router and saved under the app's private data. The launcher icon is ArtCraft's adaptive
  style: a vector brand-purple background, foreground koala artwork on the 108dp safe zone,
  monochrome layer and legacy density mipmaps in `android/res`.
- **Local MCP endpoint (`src/mcp_http.rs`).** While the window is open, the builder starts
  NoteCraft's MCP server over HTTP on `127.0.0.1:27880` (falling back to a free port), with a
  random bearer token written to `mcp.json` beside `NoteCraft` in
  `Android/data/com.alientechsoftware.notecraft/files/`. It exposes the same engine commands and
  live-window tools as the desktop control channel. It is loopback-only unless `MCP_BIND_HOST` is
  set; the permission in the manifest is only for that local socket.
- **System fonts (`src/system_fonts.rs`).** The builder adds the device's `/system/fonts` and
  `/product/fonts` as lowest-priority egui fallbacks only for scripts NoteCraft's bundled faces
  cannot draw, so bundled CJK, emoji, Arabic, Hebrew and Indic faces are not duplicated in memory.
  It also links system and user fonts into `$HOME/.fonts` with a minimal `fonts.conf` in
  app-private storage.
- **Performance profile (`src/perf_profile.rs`).** At startup the shell reads RAM and CPU
  topology and publishes conservative worker caps (`RAYON_NUM_THREADS`, `OMP_NUM_THREADS`, etc.)
  before the app's worker pools start.
- **Mobile text bar (`src/mobile_text_bar.rs`).** A small Cut/Copy/Paste/Delete bar appears over
  selected egui text fields on touch devices without a hardware keyboard.
- **Unsafe code:** Android finds `android_main` by its unmangled name, and `#[unsafe(no_mangle)]`
  counts as unsafe code, so the crate allows it on that one function. The JNI bridge modules
  (`src/saf.rs`, `src/system_fonts.rs`) carry narrow module-level allowances for the raw pointers
  `AndroidApp` hands out; everything else follows the workspace rules. The vendored
  `android-activity`, winit, eframe and accesskit_winit are upstream code and keep their own
  unsafe code.

What is missing is listed under Android in [`docs/gaps.md`](../docs/gaps.md).

## Build

Set up once with [`SKILLS/nc-devx/scripts/setup.android.sh`](../SKILLS/nc-devx/scripts/setup.android.sh)
(Linux or WSL2), then from the repository root:

```bash
bash android/build.sh   # dist/android/notecraft-<version>-android-arm64.apk
bash android/test.sh    # checks the APK
NOTECRAFT_ANDROID_ABI=x86_64 bash android/build.sh   # ...-android-x86_64.apk, for an emulator
bash android/smoke.sh   # installs the APK on a running emulator or phone and exercises it
```

`smoke.sh` uninstalls NoteCraft first, which deletes its own storage on that device: use a test
device. It writes what it checked to `dist/android/smoke-report.txt`. On an x86_64 emulator the
arm64 APK runs through ARM translation, where TalkBack's bridge is off, so it checks only that
the APK starts there; the x86_64 APK gets the whole check. When a start hangs before the window
opens, it keeps NoteCraft's log and thread stacks in `dist/android/smoke-hang-*.txt`, then tries
once more from a cold start and reports the hang as a warning; a second hang fails the check.

`build.sh` uses the same staging as before (workspace version, both Welcome notebook editions,
licences, launcher icon, Java `classes.dex`) and signs with the key in `ANDROID_KEYSTORE` when it
is set, and otherwise with a key made for that build only (see [`docs/releasing.md`](../docs/releasing.md), Android signing).
[`ci-setup.sh`](ci-setup.sh) prepares a GitHub runner; the CI workflow runs clippy for the arm64
target and the Packaging workflow builds, checks and uploads the APK, which the nightly release
publishes. Its `android-smoke` job runs `smoke.sh` on an x86_64 emulator.

## Run on a device

```bash
adb install -r dist/android/notecraft-<version>-android-arm64.apk
adb shell am start -n com.alientechsoftware.notecraft/.NoteCraftActivity
adb logcat -s NoteCraft
```

More in [`SKILLS/nc-devx/references/android.md`](../SKILLS/nc-devx/references/android.md).
