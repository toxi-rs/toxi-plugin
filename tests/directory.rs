//! Loading a directory where not every library is good.

use std::path::PathBuf;

use toxi_plugin::{PluginConfig, PluginManager};

/// The demo_plugin example as a cdylib. Asks cargo where it put it, since the
/// build dir layout differs between cargo versions.
fn demo_library() -> PathBuf {
    let out = std::process::Command::new(env!("CARGO"))
        .args(["build", "--example", "demo_plugin", "--message-format=json"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run cargo");
    assert!(out.status.success(), "could not build the demo plugin");
    let suffix = std::env::consts::DLL_SUFFIX;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if !line.contains("\"reason\":\"compiler-artifact\"") || !line.contains("demo_plugin") {
            continue;
        }
        if let Some(rest) = line.split("\"filenames\":[").nth(1) {
            for f in rest.split(']').next().unwrap_or("").split(',') {
                let f = f.trim().trim_matches('"');
                if f.ends_with(suffix) {
                    return PathBuf::from(f.replace("\\\\", "\\"));
                }
            }
        }
    }
    panic!("cargo did not report the demo plugin library");
}

#[test]
fn one_bad_library_does_not_stop_the_others() {
    let demo = demo_library();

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
