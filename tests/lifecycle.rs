//! The manager's lifecycle and hook chain, seen from a plugin.

use std::sync::{Arc, Mutex};

use serde_json::json;
use toxi_plugin::{HookResult, Plugin, PluginConfig, PluginHook, PluginInfo, PluginManager};

type Log = Arc<Mutex<Vec<String>>>;

struct Recorder {
    id: &'static str,
    log: Log,
}

impl Recorder {
    fn new(id: &'static str, log: &Log) -> Arc<Self> {
        Arc::new(Self { id, log: log.clone() })
    }
    fn note(&self, what: &str) {
        self.log.lock().unwrap().push(format!("{}:{what}", self.id));
    }
}

#[async_trait::async_trait]
impl Plugin for Recorder {
    fn info(&self) -> PluginInfo {
        PluginInfo::new(self.id, self.id, "1.0.0", "", "test")
    }
    async fn on_load(&self) -> toxi_core::Result<()> {
        self.note("load");
        Ok(())
    }
    async fn on_enable(&self) -> toxi_core::Result<()> {
        self.note("enable");
        Ok(())
    }
    async fn on_disable(&self) -> toxi_core::Result<()> {
        self.note("disable");
        Ok(())
    }
    async fn on_unload(&self) -> toxi_core::Result<()> {
        self.note("unload");
        Ok(())
    }
}

fn events(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

#[tokio::test]
async fn a_plugin_registered_after_initialize_is_still_loaded() {
    let log = Log::default();
    let mut manager = PluginManager::new(PluginConfig::default());
    manager.register_plugin(Recorder::new("early", &log)).unwrap();
    manager.initialize().await.unwrap();

    manager.register_plugin(Recorder::new("late", &log)).unwrap();
    manager.enable_plugin("late").await.unwrap();

    assert_eq!(events(&log), ["early:load", "late:load", "late:enable"]);
}

#[tokio::test]
async fn on_load_runs_once() {
    let log = Log::default();
    let mut manager = PluginManager::new(PluginConfig::default());
    manager.register_plugin(Recorder::new("p", &log)).unwrap();
    manager.initialize().await.unwrap();
    manager.initialize().await.unwrap();
    manager.enable_plugin("p").await.unwrap();
    assert_eq!(events(&log), ["p:load", "p:enable"]);
}

#[tokio::test]
async fn enabling_twice_runs_on_enable_once() {
    let log = Log::default();
    let mut manager = PluginManager::new(PluginConfig {
        enabled_plugins: vec!["p".to_string(), "p".to_string()],
        ..Default::default()
    });
    manager.register_plugin(Recorder::new("p", &log)).unwrap();
    manager.initialize().await.unwrap();
    manager.enable_plugin("p").await.unwrap();
    manager.disable_plugin("p").await.unwrap();
    manager.disable_plugin("p").await.unwrap();
    assert_eq!(events(&log), ["p:load", "p:enable", "p:disable"]);
}

#[tokio::test]
async fn shutdown_unloads_only_what_was_loaded() {
    let log = Log::default();
    let mut manager = PluginManager::new(PluginConfig::default());
    manager.register_plugin(Recorder::new("p", &log)).unwrap();
    manager.shutdown().await.unwrap();
    assert!(events(&log).is_empty(), "{:?}", events(&log));
}

/// Adds one to the number a `Custom` hook carries.
struct AddOne(&'static str);

#[async_trait::async_trait]
impl Plugin for AddOne {
    fn info(&self) -> PluginInfo {
        PluginInfo::new(self.0, self.0, "1.0.0", "", "test")
    }
    async fn hook(&self, hook: PluginHook) -> HookResult {
        match hook {
            PluginHook::Custom { data, .. } => {
                HookResult::Transform(json!(data.as_i64().unwrap() + 1))
            }
            _ => HookResult::Continue,
        }
    }
}

struct Quiet;

#[async_trait::async_trait]
impl Plugin for Quiet {
    fn info(&self) -> PluginInfo {
        PluginInfo::new("quiet", "quiet", "1.0.0", "", "test")
    }
}

#[tokio::test]
async fn transforms_chain_in_registration_order() {
    let mut manager = PluginManager::new(PluginConfig::default());
    for id in ["a", "b", "c"] {
        manager.register_plugin(Arc::new(AddOne(id))).unwrap();
    }
    // a plugin that only continues keeps the value so far
    manager.register_plugin(Arc::new(Quiet)).unwrap();
    for id in ["a", "b", "c", "quiet"] {
        manager.enable_plugin(id).await.unwrap();
    }

    let result = manager
        .execute_hook(PluginHook::Custom { name: "count".into(), data: json!(0) })
        .await
        .unwrap();
    match result {
        HookResult::Transform(v) => assert_eq!(v, json!(3)),
        other => panic!("expected Transform(3), got {other:?}"),
    }

    let ids: Vec<_> = manager.list_plugins().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["a", "b", "c", "quiet"]);
}
