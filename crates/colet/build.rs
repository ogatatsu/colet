fn main() {
    // Colet's icon, as resource 1, which GPUI shows in the title bar and the taskbar, and its manifest,
    // without which comctl32 6 is not loaded and starting fails.
    embed_resource::compile("resources/colet.rc", embed_resource::NONE).manifest_required().unwrap();
    println!("cargo:rerun-if-changed=resources");
}
