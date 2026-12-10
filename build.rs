//! Puts the app icon into the Windows executable (decision 014). Other platforms get
//! nothing here: on macOS the bundle carries the icon (`scripts/bundle-macos.sh`).
// Cargo reads a build script's instructions from its standard output.
#![allow(clippy::print_stdout)]

fn main() {
    println!("cargo:rerun-if-changed=packaging/icon/duckly.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("packaging/icon/duckly.ico");
    // Without a resource compiler (some cross builds) the app still builds, without
    // its icon; the warning says why.
    if let Err(error) = resource.compile() {
        println!("cargo:warning=the Windows executable has no app icon: {error}");
    }
}
