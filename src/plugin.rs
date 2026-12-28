//! What a plugin is, and what it gets told about.
//!
//! [`Plugin`] is the whole surface. A plugin is not handed the router, a
//! request or a response: it is told that something happened and answers
//! with a [`HookResult`].

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use toxi_core::{Error, Result};

// Don't import the types that cause conflicts


/// What a plugin implements.
///
/// Only [`info`](Plugin::info) has no default. Implement the lifecycle
/// methods and [`hook`](Plugin::hook) you care about and leave the rest.
///
/// The manager runs them in this order: `on_load` for everything
/// registered, `on_enable` for what the config names, `on_startup`, then
/// `hook` for as long as the application runs, then `on_shutdown`,
/// `on_disable` and `on_unload`. Only an enabled plugin receives
/// `on_startup` and `hook`. Each runs once per plugin: `on_load` before
/// anything else (late registrations get it when first enabled), and
/// `on_enable`/`on_disable` only when the state changes.
///
/// ```rust
/// use toxi_plugin::{HookResult, Plugin, PluginHook, PluginInfo};
///
/// struct Counter;
///
/// #[async_trait::async_trait]
/// impl Plugin for Counter {
///     fn info(&self) -> PluginInfo {
///         PluginInfo::new("counter", "Counter", "1.0.0", "counts", "you")
///     }
///
///     async fn hook(&self, hook: PluginHook) -> HookResult {
///         match hook {
///             PluginHook::OnModelCreate { model, .. } => {
///                 HookResult::Transform(serde_json::json!({ "created": model }))
///             }
///             _ => HookResult::Continue,
///         }
///     }
/// }
/// ```
#[async_trait]
pub trait Plugin: Send + Sync {
    /// Get plugin information
    fn info(&self) -> PluginInfo;
    
    /// Called when the plugin is loaded
    async fn on_load(&self) -> Result<()> {
        Ok(())
    }
    
    /// Called when the plugin is unloaded
    async fn on_unload(&self) -> Result<()> {
        Ok(())
    }
    
    /// Called when the plugin is enabled
    async fn on_enable(&self) -> Result<()> {
        Ok(())
    }
    
    /// Called when the plugin is disabled
    async fn on_disable(&self) -> Result<()> {
        Ok(())
    }
    
    /// Called before the application starts
    async fn on_startup(&self) -> Result<()> {
        Ok(())
    }
    
    /// Called after the application shuts down
    async fn on_shutdown(&self) -> Result<()> {
        Ok(())
    }
    
    /// Hook into various parts of the application lifecycle
    async fn hook(&self, _hook: PluginHook) -> HookResult {
        HookResult::Continue
    }
}

/// Information about a plugin.
///
/// [`PluginInfo::new`] fills in the five that matter and leaves the rest at
/// MIT, no links and not enabled. Every field is public, so set the others
/// after. `enabled` is what [`PluginManager::list_plugins`] overwrites with
/// the manager's own flag, so what a plugin returns here does not decide
/// whether it is switched on.
///
/// [`PluginManager::list_plugins`]: crate::PluginManager::list_plugins
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    /// Unique plugin identifier.
    pub id: String,
    /// Human-readable plugin name.
    pub name: String,
    /// Plugin version string.
    pub version: String,
    /// Short description of the plugin.
    pub description: String,
    /// Plugin author name.
    pub author: String,
    /// Plugin license identifier.
    pub license: String,
    /// Optional homepage URL.
    pub homepage: Option<String>,
    /// Optional repository URL.
    pub repository: Option<String>,
    /// Whether the plugin is currently enabled.
    pub enabled: bool,
}

impl PluginInfo {
    /// Create a new `PluginInfo` with the given fields.
    pub fn new(id: &str, name: &str, version: &str, description: &str, author: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            version: version.to_string(),
            description: description.to_string(),
            author: author.to_string(),
            license: "MIT".to_string(),
            homepage: None,
            repository: None,
            enabled: false,
        }
    }
}

/// Something that happened, handed to every enabled plugin.
///
/// Nothing in Toxi fires these. The application calls
/// [`PluginManager::execute_hook`](crate::PluginManager::execute_hook)
/// where the event happens.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PluginHook {
    /// Called before a request is processed
    PreRequest { path: String, method: String },
    
    /// Called after a response is generated
    PostResponse { path: String, method: String, status: u16 },
    
    /// Called when a user authenticates
    OnAuth { user_id: String },
    
    /// Called when a user logs out
    OnLogout { user_id: String },
    
    /// Called when a model is created
    OnModelCreate { model: String, id: String },
    
    /// Called when a model is updated
    OnModelUpdate { model: String, id: String },
    
    /// Called when a model is deleted
    OnModelDelete { model: String, id: String },
    
    /// Custom hook with arbitrary data
    Custom { name: String, data: serde_json::Value },
}

/// What a plugin says back.
///
/// `Continue` and `Transform` carry on down the chain, and a `Transform`
/// stays the result until a later one replaces it (on a `Custom` hook the
/// next plugin gets it as `data`); `Stop` ends it;
/// `Response` and `Error` end it and are returned as they are. An `Error`
/// here is a value, not an `Err`: `execute_hook` still returns `Ok`.
// Changed to avoid Debug requirement on ToxiResponse
#[derive(Debug)]
pub enum HookResult {
    /// Continue with normal execution
    Continue,
    
    /// Stop execution and return early
    Stop,
    
    /// Return a modified response - using a placeholder to avoid Debug issue
    Response(String),
    
    /// Return an error
    Error(Error),
    
    /// Transform data in the hook chain
    Transform(serde_json::Value),
}
