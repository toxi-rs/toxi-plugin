//! Plugin system for Toxi.
//!
//! Hosts register plugins compiled in, or load them at runtime out of
//! shared libraries. A plugin is any type implementing [`Plugin`]; nothing
//! else about the plugin crate is prescribed.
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
//! Register it with a [`PluginManager`], enable it, and it starts receiving
//! hooks. To ship the same type as a `cdylib` instead, export the
//! declaration with [`declare_plugins!`] and point the manager at the
//! directory holding the library.
//!
//! Host and plugin must share one rustc, one version of this crate and one
//! global allocator. The loader compares the first two and refuses a
//! mismatch; the third it cannot see, and the README says what that means.
//!
//! There is no hot reload, and a plugin gets the hooks rather than the
//! router.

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

/// The README is compiled by `cargo test --doc`, so an example that stops
/// compiling fails the build rather than the reader.
#[cfg(doctest)]
mod prose {
    #[doc = include_str!("../README.md")]
    pub struct Readme;
}
