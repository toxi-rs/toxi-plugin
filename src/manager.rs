//! Registering plugins, switching them on, and firing hooks at them.

use std::path::Path;
use std::sync::Arc;

use libloading::Library;
use toxi_core::{Error, Result};

use crate::loader::{DirectoryLoad, LoadFailure};
use crate::{HookResult, Plugin, PluginConfig, PluginHook, PluginInfo, PluginLoader};

/// A registered plugin and what the manager knows about it.
///
/// `plugin` is declared before `library` so it is dropped first. The other way
/// round unmaps the code the plugin's destructor is about to run.
struct PluginEntry {
    id: String,
    plugin: Arc<dyn Plugin>,
    enabled: bool,
    // on_load has run and on_unload has not
    loaded: bool,
    #[allow(dead_code)]
    library: Option<Arc<Library>>,
}

/// What [`PluginManager::load_plugins_from_directory`] did, file by file.
#[derive(Debug, Default)]
pub struct LoadReport {
    /// Ids of the plugins registered, in load order.
    pub registered: Vec<String>,
    /// Libraries that did not load, or declared an id already taken, each
    /// with its path and the reason.
    pub failures: Vec<LoadFailure>,
}

/// Owns the registered plugins and which of them are switched on.
///
/// The enabled flag lives here rather than on the plugin, so
/// [`list_plugins`](Self::list_plugins) reports the truth whatever a
/// plugin's own `info()` says. Plugins are kept in registration order,
/// which is the order hooks reach them.
#[derive(Default)]
pub struct PluginManager {
    plugins: Vec<PluginEntry>,
    config: PluginConfig,
}

impl PluginManager {
    /// Create a new plugin manager with the given configuration.
    pub fn new(config: PluginConfig) -> Self {
        Self {
            plugins: Vec::new(),
            config,
        }
    }

    /// Load and register every plugin in a directory.
    ///
    /// A library that fails to load, or declares an id that is already
    /// registered, is skipped and listed in [`LoadReport::failures`] with
    /// its path; the rest still load. `Err` only when the directory itself
    /// cannot be read.
    ///
    /// Only loads. `on_load` runs in [`initialize`](Self::initialize), or
    /// when the plugin is first enabled if that comes later.
    ///
    /// # Safety
    ///
    /// Executes native code from the directory.
    pub unsafe fn load_plugins_from_directory<P: AsRef<Path>>(
        &mut self,
        path: P,
    ) -> Result<LoadReport> {
        let loader = PluginLoader::new();
        let DirectoryLoad { plugins, failures } = unsafe { loader.load_from_directory(path) }?;
        let mut report = LoadReport { registered: Vec::new(), failures };
        for entry in plugins {
            let file = entry.path().to_path_buf();
            let (plugin, library) = entry.into_parts();
            let id = plugin.info().id;
            match self.insert(plugin, Some(library)) {
                Ok(()) => report.registered.push(id),
                Err(error) => report.failures.push(LoadFailure { path: file, error }),
            }
        }
        report.failures.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(report)
    }

    /// Register a plugin built into the host.
    pub fn register_plugin(&mut self, plugin: Arc<dyn Plugin>) -> Result<()> {
        self.insert(plugin, None)
    }

    fn insert(&mut self, plugin: Arc<dyn Plugin>, library: Option<Arc<Library>>) -> Result<()> {
        let id = plugin.info().id;
        if self.index(&id).is_some() {
            return Err(Error::InternalServerError(format!(
                "Plugin with id '{id}' already exists"
            )));
        }
        self.plugins.push(PluginEntry {
            id,
            plugin,
            enabled: false,
            loaded: false,
            library,
        });
        Ok(())
    }

    fn index(&self, plugin_id: &str) -> Option<usize> {
        self.plugins.iter().position(|entry| entry.id == plugin_id)
    }

    fn require(&self, plugin_id: &str) -> Result<usize> {
        self.index(plugin_id)
            .ok_or_else(|| Error::NotFound(format!("Plugin '{plugin_id}' not found")))
    }

    /// `on_load`, the first time only.
    async fn ensure_loaded(&mut self, index: usize) -> Result<()> {
        let entry = &mut self.plugins[index];
        if !entry.loaded {
            entry.plugin.on_load().await?;
            entry.loaded = true;
        }
        Ok(())
    }

    /// Look up a registered plugin.
    pub fn get_plugin(&self, plugin_id: &str) -> Option<&Arc<dyn Plugin>> {
        self.index(plugin_id).map(|i| &self.plugins[i].plugin)
    }

    /// Whether a plugin is registered and switched on.
    pub fn is_enabled(&self, plugin_id: &str) -> bool {
        self.index(plugin_id)
            .map(|i| self.plugins[i].enabled)
            .unwrap_or(false)
    }

    /// Enable a plugin so it starts receiving hooks.
    ///
    /// Runs `on_load` first if it has not run yet, then `on_enable`.
    /// Enabling a plugin that is already on does nothing.
    pub async fn enable_plugin(&mut self, plugin_id: &str) -> Result<()> {
        let index = self.require(plugin_id)?;
        if self.plugins[index].enabled {
            return Ok(());
        }
        self.ensure_loaded(index).await?;
        let entry = &mut self.plugins[index];
        entry.plugin.on_enable().await?;
        entry.enabled = true;
        Ok(())
    }

    /// Disable a plugin so it stops receiving hooks.
    ///
    /// Disabling a plugin that is already off does nothing.
    pub async fn disable_plugin(&mut self, plugin_id: &str) -> Result<()> {
        let index = self.require(plugin_id)?;
        let entry = &mut self.plugins[index];
        if !entry.enabled {
            return Ok(());
        }
        entry.plugin.on_disable().await?;
        entry.enabled = false;
        Ok(())
    }

    /// Execute a hook across every enabled plugin, in registration order.
    ///
    /// Disabled and unregistered plugins see nothing. A `Transform` is
    /// carried down the chain: a plugin that answers `Continue` after it
    /// leaves it as the result, and on a `Custom` hook the next plugin
    /// receives the transformed value as `data`. The last `Transform` is
    /// what comes back.
    pub async fn execute_hook(&self, hook: PluginHook) -> Result<HookResult> {
        let mut result = HookResult::Continue;

        let enabled: Vec<&Arc<dyn Plugin>> = self
            .plugins
            .iter()
            .filter(|entry| entry.enabled)
            .map(|entry| &entry.plugin)
            .collect();

        // the final plugin takes the hook, earlier ones clone it
        let last = enabled.len().saturating_sub(1);
        let mut hook = Some(hook);
        for (index, plugin) in enabled.into_iter().enumerate() {
            let current = if index == last {
                hook.take().expect("hook is consumed exactly once")
            } else {
                hook.as_ref().expect("hook is present").clone()
            };

            match plugin.hook(current).await {
                HookResult::Continue => {}
                HookResult::Transform(value) => {
                    if let Some(PluginHook::Custom { data, .. }) = hook.as_mut() {
                        *data = value.clone();
                    }
                    result = HookResult::Transform(value);
                }
                HookResult::Stop => return Ok(HookResult::Stop),
                done @ (HookResult::Response(_) | HookResult::Error(_)) => return Ok(done),
            }
        }

        Ok(result)
    }

    /// Get a list of all plugins, each carrying its real enabled state.
    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        self.plugins
            .iter()
            .map(|entry| {
                let mut info = entry.plugin.info();
                info.enabled = entry.enabled;
                info
            })
            .collect()
    }

    /// Run `on_load` for every registered plugin that has not had it, then
    /// enable the ones the config names.
    ///
    /// Safe to call again after registering more plugins: nothing runs
    /// twice.
    pub async fn initialize(&mut self) -> Result<()> {
        for index in 0..self.plugins.len() {
            self.ensure_loaded(index).await?;
        }

        for plugin_id in self.config.enabled_plugins.clone() {
            self.enable_plugin(&plugin_id).await?;
        }

        Ok(())
    }

    /// Run `on_startup` for every enabled plugin.
    pub async fn startup(&self) -> Result<()> {
        for entry in self.plugins.iter().filter(|entry| entry.enabled) {
            entry.plugin.on_startup().await?;
        }
        Ok(())
    }

    /// Disable what is enabled, then unload everything that was loaded.
    pub async fn shutdown(&mut self) -> Result<()> {
        for entry in self.plugins.iter_mut().filter(|entry| entry.enabled) {
            entry.plugin.on_shutdown().await?;
            entry.plugin.on_disable().await?;
            entry.enabled = false;
        }
        for entry in self.plugins.iter_mut().filter(|entry| entry.loaded) {
            entry.plugin.on_unload().await?;
            entry.loaded = false;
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
