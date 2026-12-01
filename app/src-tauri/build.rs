fn main() {
    // Fathom for Windows embeds the sensor helper (windows/fathom-sensors)
    // when CI points FATHOM_SENSORS_EXE at the published exe. Without it the
    // app builds as before and shows saved results only.
    println!("cargo:rustc-check-cfg=cfg(fathom_helper)");
    println!("cargo:rerun-if-env-changed=FATHOM_SENSORS_EXE");
    if let Ok(path) = std::env::var("FATHOM_SENSORS_EXE") {
        let path = std::path::Path::new(&path);
        if path.is_file() {
            let abs = path.canonicalize().expect("FATHOM_SENSORS_EXE");
            println!("cargo:rerun-if-changed={}", abs.display());
            println!("cargo:rustc-env=FATHOM_SENSORS_PATH={}", abs.display());
            println!("cargo:rustc-cfg=fathom_helper");
        } else {
            panic!("FATHOM_SENSORS_EXE={} does not exist", path.display());
        }
    }

    // On Windows, embed a manifest that asks for administrator rights at start.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows-app-manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("failed to run tauri-build");
}
