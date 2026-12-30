//! Loading a directory where not every library is good.

use std::path::PathBuf;

use toxi_plugin::{PluginConfig, PluginManager};

/// The demo_plugin example, which cargo builds alongside the tests.
fn demo_library() -> PathBuf {
    let debug = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    let name = format!(
        "{}demo_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    debug.join("examples").join(name)
}

#[test]
fn one_bad_library_does_not_stop_the_others() {
    let demo = demo_library();
    if !demo.exists() {
        // cargo test builds examples but doesn't always copy the cdylib out
        let ok = std::process::Command::new(env!("CARGO"))
            .args(["build", "--example", "demo_plugin"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok && demo.exists(), "could not build the demo plugin: {}", demo.display());
    }

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mixed-plugins");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ext = std::env::consts::DLL_EXTENSION;
    std::fs::copy(&demo, dir.join(format!("b-good.{ext}"))).unwrap();
    std::fs::write(dir.join(format!("a-broken.{ext}")), b"not a library").unwrap();
    std::fs::write(dir.join(format!("c-broken.{ext}")), b"nor this").unwrap();

    let mut manager = PluginManager::new(PluginConfig::default());
    let report = unsafe { manager.load_plugins_from_directory(&dir) }.unwrap();

    assert_eq!(report.registered, ["demo"]);
    let failed: Vec<_> = report
        .failures
        .iter()
        .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(failed, [format!("a-broken.{ext}"), format!("c-broken.{ext}")]);
    assert!(report.failures[0].error.to_string().contains("a-broken"));
    assert!(manager.get_plugin("demo").is_some());

    // same library again: the id is taken, reported against that file
    let again = unsafe { manager.load_plugins_from_directory(&dir) }.unwrap();
    assert!(again.registered.is_empty());
    assert_eq!(again.failures.len(), 3);
}
