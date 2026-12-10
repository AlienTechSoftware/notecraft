# NoteCraft for Android

The Android app: the same egui window as the desktop, in an APK for 64-bit ARM phones and
tablets with Android 8 (API 26) or later. An x86_64 APK can be built for emulators.

## How it is put together

- **The activity** is `NoteCraftActivity` ([`java/`](java/com/alientechsoftware/notecraft)), a
  small subclass of Android's own `android.app.NativeActivity`
  ([`AndroidManifest.xml`](AndroidManifest.xml)). It loads `libnotecraft_android.so`, built from
  this crate, and calls its `android_main` ([`src/activity.rs`](src/activity.rs)). The Java side
  holds only what Rust cannot reach without it: the system clipboard, the view the soft keyboard
  and TalkBack talk to (`InputView`), and access to shared storage. Rust calls its static methods
  through JNI ([`crates/ui-egui/src/java.android.rs`](../crates/ui-egui/src/java.android.rs));
  nothing in Java calls into Rust. `build.sh` compiles it with `javac` and `d8` into `classes.dex`.
- **The window** is eframe's native-activity backend drawing with wgpu (Vulkan, or OpenGL ES 3).
  It runs `NoteCraftApp` from `crates/ui-egui`, unchanged. Narrower than 600 points the window uses
  the phone layout ([`crates/ui-egui/src/compact.rs`](../crates/ui-egui/src/compact.rs)).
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
- **Folders other apps share** (issue #862). File > Open > Link a folder opens Android's folder
  picker (`ACTION_OPEN_DOCUMENT_TREE`) and keeps the access with a persisted permission. The
  folder is copied into the notebooks folder and the copy is synced both ways
  ([`crates/store/src/mirror.rs`](../crates/store/src/mirror.rs),
  [`crates/ui-egui/src/linked.rs`](../crates/ui-egui/src/linked.rs)); the Java side only lists,
  reads, writes, makes and removes documents
  ([`crates/ui-egui/src/shared_folder.android.rs`](../crates/ui-egui/src/shared_folder.android.rs)).
  See [`docs/how-to/sync-a-notebook.md`](../docs/how-to/sync-a-notebook.md).
- **Folders anywhere.** With "All files access" (Android 11 and later) or the storage permission
  (Android 8 to 10), Open, Import, Add file and Change notebooks folder browse the phone's storage
  in the window itself ([`crates/ui-egui/src/browse.rs`](../crates/ui-egui/src/browse.rs)), so a
  folder Syncthing or a cloud app keeps in step opens as on the desktop.
- **Unsafe code:** one attribute. Android finds `android_main` by its unmangled name, and
  `#[unsafe(no_mangle)]` counts as unsafe code. The crate denies unsafe code and allows it on that
  one function ([`Cargo.toml`](Cargo.toml) says why). The JNI calls use the `jni` crate's safe
  API. The vendored winit, eframe and accesskit_winit are upstream code and keep their own unsafe
  code.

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

`build.sh` signs with the key in `ANDROID_KEYSTORE` when it is set, and otherwise with a key made
for that build only (see [`docs/releasing.md`](../docs/releasing.md), Android signing).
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
