fn main() {
    slint_build::compile("ui/app.slint").expect("Slint build failed");
    println!("cargo:rerun-if-changed=pulse.rc");
    println!("cargo:rerun-if-changed=app.ico");
    // The icon, version info and manifest are Windows things; a Linux build has none of them.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    embed_resource::compile("pulse.rc", embed_resource::NONE).manifest_optional().unwrap();
    // Runs without admin rights. The Acer interface needs them, so the installed Pulse runs
    // through its scheduled task (as administrator, no UAC prompt), and the setup and the
    // uninstaller ask Windows themselves.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}/pulse.manifest", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=pulse.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker'");
}
