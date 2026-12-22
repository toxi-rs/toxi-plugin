use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // Baked into both the host and the plugin, and compared at load time.
    // A plugin built by a different rustc hands over trait objects whose
    // vtable layout the host has no reason to agree with.
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=TOXI_PLUGIN_RUSTC_VERSION={version}");
}
