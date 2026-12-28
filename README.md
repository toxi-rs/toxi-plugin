# toxi-plugin

Add plugins to a Toxi application. A plugin gets called when the app starts
and stops, and whenever your app fires a hook, such as before a request or
after a user signs in. Plugins can be compiled into the app or loaded at
runtime from shared libraries.

## Install

```toml
[dependencies]
toxi-plugin = "4"
async-trait = "0.1"
```

Or through the facade:

```toml
toxi = { version = "4", features = ["plugin"] }
```

## Quick start

Write a plugin, register it, enable it and fire a hook.

```rust
use std::sync::Arc;
use toxi_plugin::{create_manager, HookResult, Plugin, PluginConfig, PluginHook, PluginInfo};

struct Audit;

#[async_trait::async_trait]
impl Plugin for Audit {
    fn info(&self) -> PluginInfo {
        PluginInfo::new("audit", "Audit", "1.0.0", "logs every request", "you")
    }

    async fn hook(&self, hook: PluginHook) -> HookResult {
        if let PluginHook::PreRequest { path, method } = hook {
            eprintln!("{method} {path}");
        }
        HookResult::Continue
    }
}

let rt = tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build()
    .unwrap();

rt.block_on(async {
    let mut manager = create_manager(PluginConfig::default());
    manager.register_plugin(Arc::new(Audit)).unwrap();
    manager.enable_plugin("audit").await.unwrap();

    let result = manager
        .execute_hook(PluginHook::PreRequest {
            path: "/users".to_string(),
            method: "GET".to_string(),
        })
        .await
        .unwrap();
    assert!(matches!(result, HookResult::Continue));
});
```

Only `info` is required. Every other `Plugin` method has a default that
does nothing.

## Plugin info

`PluginInfo::new(id, name, version, description, author)` fills in the
rest with defaults. The fields are public, so you can change them:

```rust
# use toxi_plugin::PluginInfo;
let mut info = PluginInfo::new("audit", "Audit", "1.0.0", "", "you");
info.license = "Apache-2.0".to_string();
info.repository = Some("https://example.invalid/audit".to_string());
```

The `id` is how you refer to the plugin in the manager. Ids must be unique.

## Hooks

Your app fires hooks by calling `manager.execute_hook(hook)`, from a
middleware, a handler, or wherever the event happens. Toxi does not fire
them for you.

| Hook | Fields |
|---|---|
| `PreRequest` | `path`, `method` |
| `PostResponse` | `path`, `method`, `status` |
| `OnAuth` | `user_id` |
| `OnLogout` | `user_id` |
| `OnModelCreate` | `model`, `id` |
| `OnModelUpdate` | `model`, `id` |
| `OnModelDelete` | `model`, `id` |
| `Custom` | `name`, `data: serde_json::Value` |

Each enabled plugin answers with a `HookResult`:

| Result | What happens |
|---|---|
| `Continue` | the next plugin is called |
| `Transform(Value)` | the next plugin is called, and this value is the result unless a later plugin transforms it again |
| `Stop` | no more plugins are called |
| `Response(String)` | returned to your code right away |
| `Error(toxi_core::Error)` | returned to your code right away |

`execute_hook` returns `Ok` with the result, even for `Error`, so your code
decides what to do. Plugins are called in the order they were registered.

`Transform` values chain. On a `Custom` hook the next plugin receives the
transformed value as `data`, so each plugin builds on the one before. A
plugin that answers `Continue` keeps the value so far, and the last
`Transform` is what `execute_hook` returns. The other hooks carry no value
to replace, so each plugin sees the same hook and the last `Transform`
still comes back.

```rust
use std::sync::Arc;
use serde_json::json;
use toxi_plugin::{create_manager, HookResult, Plugin, PluginConfig, PluginHook, PluginInfo};

struct AddOne(&'static str);

#[async_trait::async_trait]
impl Plugin for AddOne {
    fn info(&self) -> PluginInfo {
        PluginInfo::new(self.0, self.0, "1.0.0", "", "you")
    }

    async fn hook(&self, hook: PluginHook) -> HookResult {
        match hook {
            PluginHook::Custom { data, .. } => HookResult::Transform(json!(data.as_i64().unwrap() + 1)),
            _ => HookResult::Continue,
        }
    }
}

# tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
let mut manager = create_manager(PluginConfig::default());
for id in ["first", "second"] {
    manager.register_plugin(Arc::new(AddOne(id))).unwrap();
    manager.enable_plugin(id).await.unwrap();
}
let result = manager
    .execute_hook(PluginHook::Custom { name: "count".into(), data: json!(0) })
    .await
    .unwrap();
assert!(matches!(result, HookResult::Transform(v) if v == json!(2)));
# });
```

## Managing plugins

| Method | What it does |
|---|---|
| `register_plugin(Arc<dyn Plugin>)` | adds a plugin, switched off |
| `enable_plugin(id).await` | runs `on_load` if it has not run yet, then `on_enable`, then switches it on; does nothing if already on |
| `disable_plugin(id).await` | runs `on_disable`, then switches it off; does nothing if already off |
| `is_enabled(id)` | whether it is on |
| `get_plugin(id)` | the plugin, if registered |
| `list_plugins()` | info for every plugin, with `enabled` filled in |
| `execute_hook(hook).await` | calls every enabled plugin |

Only enabled plugins receive hooks.

## Lifecycle

```text
register_plugin / load_plugins_from_directory   add plugins
initialize    on_load for every plugin, then enable the ids
              listed in PluginConfig::enabled_plugins
startup       on_startup for every enabled plugin
  ... execute_hook while the app runs ...
shutdown      on_shutdown and on_disable for every enabled plugin,
              then on_unload for every loaded plugin
```

`initialize` returns an error if an `on_load` fails or `enabled_plugins`
names a plugin that is not registered.

Each hook runs once per plugin. `on_load` runs before anything else the
manager calls on a plugin: in `initialize` for plugins registered by then,
or in `enable_plugin` for a plugin registered later. Calling `initialize`
again after registering more plugins loads only the new ones.
`on_enable` and `on_disable` run only when the state actually changes.

```rust
use toxi_plugin::PluginConfig;

let config = PluginConfig::default();
assert!(config.enabled_plugins.is_empty());
assert_eq!(config.plugin_directory, "./plugins");
```

`plugin_directory` is for your own use. Pass it to
`load_plugins_from_directory` yourself.

## Loading plugins from shared libraries

Build the plugin as its own crate with `crate-type = ["cdylib"]` and
declare what it exports:

```rust,ignore
// in the plugin crate; ignored here because it builds as a cdylib
use toxi_plugin::{Plugin, PluginInfo};

pub struct Audit;

#[async_trait::async_trait]
impl Plugin for Audit {
    fn info(&self) -> PluginInfo {
        PluginInfo::new("audit", "Audit", "1.0.0", "logs every request", "you")
    }
}

toxi_plugin::declare_plugins!(Audit);
```

Then load the directory from the app:

```rust,no_run
use toxi_plugin::{create_manager, PluginConfig};

let rt = tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build()
    .unwrap();

rt.block_on(async {
    let mut manager = create_manager(PluginConfig {
        enabled_plugins: vec!["audit".to_string()],
        plugin_directory: "./plugins".to_string(),
    });

    let report = unsafe { manager.load_plugins_from_directory("./plugins") }.unwrap();
    println!("registered {:?}", report.registered);
    for failed in &report.failures {
        eprintln!("skipped {}: {}", failed.path.display(), failed.error);
    }

    manager.initialize().await.unwrap();
    manager.startup().await.unwrap();
});
```

Loading is `unsafe` because it runs code from the library. Things to know:

- Only load libraries you trust, from a directory only you can write to.
- Build the app and every plugin with the same Rust compiler and the same
  version of `toxi-plugin`. The loader refuses a mismatch.
- Do not set a custom `#[global_allocator]` in the app if you load plugins.
- A library that does not load (not a plugin, built with another
  compiler, a duplicate id) is skipped and listed in `report.failures`
  with its path and the reason. The others still load.
- A loaded library stays loaded until the process exits. To update a
  plugin, restart.

See [docs/dynamic-loading.md](https://github.com/toxi-rs/toxi-plugin/blob/main/docs/dynamic-loading.md) for the loader API,
the exported symbol and writing the declaration by hand.

## What plugins cannot do

Plugins receive hooks. They cannot add routes or middleware. If a plugin
needs to answer a request, route to a handler that calls `execute_hook` and
acts on the result. `HookResult::Response` carries text; your code builds
the HTTP response around it.

## Feature flags

None.

[Docs](https://rust-toxi.dev/docs/toxi-plugin) ·
[Repo](https://github.com/toxi-rs/toxi-plugin) ·
[Changelog](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)
