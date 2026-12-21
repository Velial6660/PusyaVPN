fn main() {
    // The VPN core creates a network adapter and changes routes, so the app
    // always runs as administrator. `PUSYA_NO_ADMIN=1` builds without that
    // requirement (used for `cargo test`).
    println!("cargo:rerun-if-env-changed=PUSYA_NO_ADMIN");
    let mut manifest = include_str!("app.manifest").to_string();
    if std::env::var_os("PUSYA_NO_ADMIN").is_some() {
        manifest = manifest.replace("requireAdministrator", "asInvoker");
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run tauri build script");
}
