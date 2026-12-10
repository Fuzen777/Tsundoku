fn main() {
    // tauri-build does not emit rerun-if-changed for icons, so watch them explicitly to keep the
    // embedded Windows resource icon and runtime window icon fresh after icon regeneration.
    for icon in [
        "icons/icon.ico",
        "icons/icon.png",
        "icons/32x32.png",
        "icons/128x128.png",
        "icons/128x128@2x.png",
    ] {
        println!("cargo::rerun-if-changed={icon}");
    }
    tauri_build::build()
}
