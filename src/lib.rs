//! Plugin system for Toxi.
//!
//! Register plugins compiled into your app, or load them at runtime from
//! shared libraries. A plugin is any type implementing [`Plugin`].
//!
//! ```rust
//! use toxi_plugin::{Plugin, PluginInfo};
//!
//! struct Hello;
//!
//! #[async_trait::async_trait]
//! impl Plugin for Hello {
//!     fn info(&self) -> PluginInfo {
//!         PluginInfo::new("hello", "Hello", "0.1.0", "", "me")
//!     }
//! }
//!
//! assert_eq!(Hello.info().id, "hello");
//! ```
//!
//! Register it with a [`PluginManager`] and enable it to start receiving
//! hooks. To load it at runtime instead, build it as a `cdylib`, export it
//! with [`declare_plugins!`] and point the manager at the directory.
//!
//! The app and its dynamic plugins must be built with the same rustc and
//! the same version of this crate, and share one global allocator.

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
pub use loader::{DirectoryLoad, LoadFailure, LoadedPlugin, PluginLoader};
/// Re-export of the plugin manager.
pub use manager::{LoadReport, PluginManager};

/// Plugin configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfig {
    /// Plugin ids [`PluginManager::initialize`] switches on. An id here
    /// that is not registered stops `initialize` with an error.
    pub enabled_plugins: Vec<String>,
    /// Where the host keeps its plugin libraries. Carried for the host's
    /// convenience: the manager never reads it, and
    /// [`PluginManager::load_plugins_from_directory`] takes the path to
    /// scan as an argument.
    pub plugin_directory: String,
}

/// An empty plugin list and `./plugins` to scan.
impl Default for PluginConfig {
    fn default() -> Self {
        Self {
            enabled_plugins: Vec::new(),
            plugin_directory: "./plugins".to_string(),
        }
    }
}

/// Helper function to create a plugin manager.
///
/// Same as [`PluginManager::new`].
///
/// ```rust
/// use toxi_plugin::{create_manager, PluginConfig};
///
/// let manager = create_manager(PluginConfig::default());
/// assert!(manager.list_plugins().is_empty());
/// ```
pub fn create_manager(config: PluginConfig) -> PluginManager {
    PluginManager::new(config)
}

// The README and docs/ pages are compiled by `cargo test --doc`.
#[cfg(doctest)]
mod prose {
    #[doc = include_str!("../README.md")]
    pub struct Readme;

    #[doc = include_str!("../docs/dynamic-loading.md")]
    pub struct DynamicLoading;
}
