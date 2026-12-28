//! A plugin built as a `cdylib`, for the directory loading tests.
//! `cargo build --example demo_plugin` puts it in target/debug/examples.

use toxi_plugin::{Plugin, PluginInfo};

pub struct Demo;

#[async_trait::async_trait]
impl Plugin for Demo {
    fn info(&self) -> PluginInfo {
        PluginInfo::new("demo", "Demo", "1.0.0", "loaded from a library", "toxi")
    }
}

toxi_plugin::declare_plugins!(Demo);
