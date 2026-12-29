fn main() {
    // Colet's icon, as resource 1, which GPUI shows in the title bar and the taskbar, its manifest,
    // without which comctl32 6 is not loaded and starting fails, and its version, from Cargo.toml.
    let part = |name| std::env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap();
    let numbers = format!("COLET_NUMBERS={},{},{},0", part("MAJOR"), part("MINOR"), part("PATCH"));
    let version = format!("COLET_VERSION=\"{}\"", std::env::var("CARGO_PKG_VERSION").unwrap());
    embed_resource::compile("resources/colet.rc", [numbers, version]).manifest_required().unwrap();
    println!("cargo:rerun-if-changed=resources");
}
