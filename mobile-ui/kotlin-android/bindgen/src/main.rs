//! `uniffi-bindgen` for `notecraft-android-bridge`: generates its Kotlin bindings from the built
//! library, for example
//! `cargo run -p notecraft-android-bindgen -- generate libnotecraft_bridge.so --language kotlin --out-dir out`
//! (`mobile-ui/kotlin-android/app/build.gradle.kts` runs it).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

fn main() {
    uniffi::uniffi_bindgen_main()
}
