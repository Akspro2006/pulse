fn main() {
    slint_build::compile("ui/app.slint").expect("Slint build failed");
    embed_resource::compile("pulse.rc", embed_resource::NONE).manifest_optional().unwrap();
    // Runs without admin rights. The Acer interface needs them, so the installed Pulse runs
    // through its scheduled task (as administrator, no UAC prompt), and the setup and the
    // uninstaller ask Windows themselves.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker'");
    println!("cargo:rerun-if-changed=pulse.rc");
    println!("cargo:rerun-if-changed=app.ico");
}
