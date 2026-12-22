//! Registering plugins, switching them on, and firing hooks at them.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use libloading::Library;
use toxi_core::{Error, Result};

use crate::{HookResult, Plugin, PluginConfig, PluginHook, PluginInfo, PluginLoader};

/// A registered plugin and what the manager knows about it.
///
/// `plugin` is declared before `library` so it is dropped first. The other way
/// round unmaps the code the plugin's destructor is about to run.
struct PluginEntry {
    plugin: Arc<dyn Plugin>,
    enabled: bool,
    #[allow(dead_code)]
    library: Option<Arc<Library>>,
}

/// Owns the registered plugins and which of them are switched on.
///
/// The enabled flag lives here rather than on the plugin, so
/// [`list_plugins`](Self::list_plugins) reports the truth whatever a
/// plugin's own `info()` says.
#[derive(Default)]
pub struct PluginManager {
    plugins: HashMap<String, PluginEntry>,
    config: PluginConfig,
}

impl PluginManager {
    /// Create a new plugin manager with the given configuration.
    pub fn new(config: PluginConfig) -> Self {
        Self {
            plugins: HashMap::new(),
            config,
        }
    }

    /// Load and register every plugin in a directory, returning how many.
    ///
    /// Only loads. Call [`initialize`](Self::initialize) afterwards to run the
    /// lifecycle and switch on whatever the config lists.
    ///
    /// # Safety
    ///
    /// Executes native code from the directory.
    pub unsafe fn load_plugins_from_directory<P: AsRef<Path>>(
        &mut self,
        path: P,
    ) -> Result<usize> {
        let loader = PluginLoader::new();
        let loaded = unsafe { loader.load_from_directory(path) }?;
        let count = loaded.len();
        for entry in loaded {
            let (plugin, library) = entry.into_parts();
            self.insert(plugin, Some(library))?;
        }
        Ok(count)
    }

    /// Register a plugin built into the host.
    pub fn register_plugin(&mut self, plugin: Arc<dyn Plugin>) -> Result<()> {
        self.insert(plugin, None)
    }

    fn insert(&mut self, plugin: Arc<dyn Plugin>, library: Option<Arc<Library>>) -> Result<()> {
        let info = plugin.info();

        match self.plugins.entry(info.id.clone()) {
            std::collections::hash_map::Entry::Occupied(_) => Err(Error::InternalServerError(
                format!("Plugin with id '{}' already exists", info.id),
            )),
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(PluginEntry {
                    plugin,
                    enabled: false,
                    library,
                });
                Ok(())
            }
        }
    }

    /// Look up a registered plugin.
    pub fn get_plugin(&self, plugin_id: &str) -> Option<&Arc<dyn Plugin>> {
        self.plugins.get(plugin_id).map(|entry| &entry.plugin)
    }

    /// Whether a plugin is registered and switched on.
    pub fn is_enabled(&self, plugin_id: &str) -> bool {
        self.plugins
            .get(plugin_id)
            .map(|entry| entry.enabled)
            .unwrap_or(false)
    }

    /// Enable a plugin so it starts receiving hooks.
    pub async fn enable_plugin(&mut self, plugin_id: &str) -> Result<()> {
        let plugin = self
            .plugins
            .get(plugin_id)
            .map(|entry| entry.plugin.clone())
            .ok_or_else(|| Error::NotFound(format!("Plugin '{plugin_id}' not found")))?;

        plugin.on_enable().await?;
        if let Some(entry) = self.plugins.get_mut(plugin_id) {
            entry.enabled = true;
        }
        Ok(())
    }

    /// Disable a plugin so it stops receiving hooks.
    pub async fn disable_plugin(&mut self, plugin_id: &str) -> Result<()> {
        let plugin = self
            .plugins
            .get(plugin_id)
            .map(|entry| entry.plugin.clone())
            .ok_or_else(|| Error::NotFound(format!("Plugin '{plugin_id}' not found")))?;

        plugin.on_disable().await?;
        if let Some(entry) = self.plugins.get_mut(plugin_id) {
            entry.enabled = false;
        }
        Ok(())
    }

    /// Execute a hook across every enabled plugin.
    ///
    /// Disabled and unregistered plugins see nothing. The plugins live in a
    /// `HashMap`, so the order is neither registration order nor stable
    /// between runs; a chain that depends on who goes first wants one
    /// plugin, not several.
    ///
    /// Enabled plugins are collected first so the hook value moves into
    /// the final plugin instead of being cloned once per plugin. With
    /// payload-carrying hooks (`Custom` holds a JSON value) that last
    /// clone is the most expensive one, and it was pure waste.
    pub async fn execute_hook(&self, hook: PluginHook) -> Result<HookResult> {
        let mut result = HookResult::Continue;

        let enabled: Vec<&Arc<dyn Plugin>> = self
            .plugins
            .values()
            .filter(|entry| entry.enabled)
            .map(|entry| &entry.plugin)
            .collect();

        let last = enabled.len().saturating_sub(1);
        let mut hook = Some(hook);
        for (index, plugin) in enabled.into_iter().enumerate() {
            // The final plugin takes ownership; earlier plugins clone.
            // Early `return` paths below simply drop the unused value.
            let current = if index == last {
                hook.take().expect("hook is consumed exactly once")
            } else {
                hook.as_ref().expect("hook is present").clone()
            };
            result = plugin.hook(current).await;

            match result {
                HookResult::Stop => break,
                HookResult::Response(_) => return Ok(result),
                HookResult::Error(_) => return Ok(result),
                _ => continue,
            }
        }

        Ok(result)
    }

    /// Get a list of all plugins, each carrying its real enabled state.
    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        self.plugins
            .values()
            .map(|entry| {
                let mut info = entry.plugin.info();
                info.enabled = entry.enabled;
                info
            })
            .collect()
    }

    /// Run `on_load` for every registered plugin, then enable the ones the
    /// config names.
    pub async fn initialize(&mut self) -> Result<()> {
        for entry in self.plugins.values() {
            entry.plugin.on_load().await?;
        }

        for plugin_id in self.config.enabled_plugins.clone() {
            self.enable_plugin(&plugin_id).await?;
        }

        Ok(())
    }

    /// Run `on_startup` for every enabled plugin.
    pub async fn startup(&self) -> Result<()> {
        for entry in self.plugins.values().filter(|entry| entry.enabled) {
            entry.plugin.on_startup().await?;
        }
        Ok(())
    }

    /// Disable what is enabled, then unload everything.
    pub async fn shutdown(&mut self) -> Result<()> {
        for entry in self.plugins.values().filter(|entry| entry.enabled) {
            entry.plugin.on_shutdown().await?;
            entry.plugin.on_disable().await?;
        }
        for entry in self.plugins.values_mut() {
            entry.enabled = false;
        }
        for entry in self.plugins.values() {
            entry.plugin.on_unload().await?;
        }
        Ok(())
    }
}

/// Create a plugin manager (convenience alias).
pub fn create_manager(config: PluginConfig) -> PluginManager {
    PluginManager::new(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counter;

    #[async_trait::async_trait]
    impl Plugin for Counter {
        fn info(&self) -> PluginInfo {
            PluginInfo::new("counter", "Counter", "1.0.0", "counts", "test")
        }

        async fn hook(&self, _hook: PluginHook) -> HookResult {
            HookResult::Transform(serde_json::json!("seen"))
        }
    }

    #[tokio::test]
    async fn enabled_plugins_receive_hooks() {
        let mut manager = PluginManager::new(PluginConfig {
            enabled_plugins: vec!["counter".to_string()],
            ..Default::default()
        });
        manager.register_plugin(Arc::new(Counter)).unwrap();

        // Before initialize nothing is on, so the hook reaches nobody.
        let idle = manager
            .execute_hook(PluginHook::OnAuth {
                user_id: "u1".to_string(),
            })
            .await
            .unwrap();
        assert!(matches!(idle, HookResult::Continue));

        manager.initialize().await.unwrap();
        assert!(manager.is_enabled("counter"));
        assert!(manager.list_plugins()[0].enabled);

        let active = manager
            .execute_hook(PluginHook::OnAuth {
                user_id: "u1".to_string(),
            })
            .await
            .unwrap();
        assert!(matches!(active, HookResult::Transform(_)));

        manager.disable_plugin("counter").await.unwrap();
        assert!(!manager.is_enabled("counter"));
    }
}
