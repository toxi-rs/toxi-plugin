//! Plugin system for Toxi
//!
//! Hosts load plugins out of shared libraries, or register them in process.
//! A plugin is any type implementing [`Plugin`]; nothing else about the
//! plugin crate is prescribed. To ship one as a `cdylib`, export the
//! declaration with [`declare_plugins!`]:
//!
//! ```ignore
//! struct Hello;
//!
//! #[async_trait::async_trait]
//! impl toxi_plugin::Plugin for Hello {
//!     fn info(&self) -> toxi_plugin::PluginInfo {
//!         toxi_plugin::PluginInfo::new("hello", "Hello", "0.1.0", "", "me")
//!     }
//! }
//!
//! toxi_plugin::declare_plugins!(Hello);
//! ```
//!
//! Host and plugin must share one rustc and one version of this crate. The
//! loader compares both and refuses a mismatch.

use serde::{Deserialize, Serialize};

/// The host/library contract a plugin `cdylib` is built against.
pub mod abi;
/// Plugin trait and type definitions.
pub mod plugin;
/// Plugin loading from disk.
pub mod loader;
/// Plugin lifecycle management.
pub mod manager;

/// Re-export of plugin types.
pub use plugin::{Plugin, PluginInfo, PluginHook, HookResult};
/// Re-export of the loading ABI.
pub use abi::{
    PluginDeclaration, PluginRegistrar, PLUGIN_ABI_VERSION, PLUGIN_API_VERSION,
    PLUGIN_DECLARATION_SYMBOL, RUSTC_VERSION,
};
/// Re-export of the plugin loader.
pub use loader::{LoadedPlugin, PluginLoader};
/// Re-export of the plugin manager.
pub use manager::PluginManager;

/// Plugin configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfig {
    /// List of enabled plugin IDs.
    pub enabled_plugins: Vec<String>,
    /// Directory to scan for plugin files.
    pub plugin_directory: String,
    /// Whether to automatically reload plugins on file changes.
    pub auto_reload: bool,
}

/// Returns a default configuration with an empty plugin list, `./plugins` directory, and auto-reload disabled.
impl Default for PluginConfig {
    fn default() -> Self {
        Self {
            enabled_plugins: Vec::new(),
            plugin_directory: "./plugins".to_string(),
            auto_reload: false,
        }
    }
}

/// Helper function to create a plugin manager
pub fn create_manager(config: PluginConfig) -> PluginManager {
    PluginManager::new(config)
}
