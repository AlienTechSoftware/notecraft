//! Windows only: gives the .exe its file icon and its version information, so Explorer, the task
//! bar entry and the Properties dialog show NoteCraft. The version is the workspace version.
//! On any other system this does nothing, and the `winresource` crate is not even built.

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=NOTECRAFT_ASSETS");
    // The shared assets checkout: .cargo/config.toml sets NOTECRAFT_ASSETS for every cargo run.
    let assets = std::env::var("NOTECRAFT_ASSETS").unwrap_or_else(|_| "../../.notecraft-assets".into());
    let icon = std::path::Path::new(&assets).join("shared").join("app-icon").join("notecraft.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon.to_string_lossy());
    res.set("ProductName", "NoteCraft");
    res.set("FileDescription", "NoteCraft command line (alpha)");
    res.set("LegalCopyright", "MIT OR Apache-2.0");
    if let Err(e) = res.compile() {
        // Without the resource the program still works, only with the default file icon.
        println!("cargo:warning=could not embed the icon: {e}");
    }
}

#[cfg(not(windows))]
fn main() {}
