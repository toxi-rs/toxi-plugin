# toxi-plugin

Lets an application register plugins that get called at points in its
lifecycle: load, enable, startup, shutdown, and a hook fired around
requests, auth and model writes.

```toml
[dependencies]
toxi-plugin = "4"
```

Through the facade it is the `plugin` feature, which left `default` in
4.0.0:

```toml
toxi = { version = "4", features = ["plugin"] }
```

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
            println!("{method} {path}");
        }
        HookResult::Continue
    }
}

let mut manager = create_manager(PluginConfig::default());
manager.register_plugin(Arc::new(Audit))?;
manager.enable_plugin("audit").await?;
manager.execute_hook(PluginHook::PreRequest {
    path: "/users".into(),
    method: "GET".into(),
}).await?;
```

The hooks are `PreRequest`, `PostResponse`, `OnAuth`, `OnLogout`,
`OnModelCreate`, `OnModelUpdate`, `OnModelDelete` and a `Custom` variant
carrying JSON. A hook returns `Continue`, `Stop`, `Response` or `Error`.

## Compiled in, not loaded at runtime

Plugins are registered in code with `register_plugin`. Loading a `.so`,
`.dylib` or `.dll` is not implemented: `PluginLoader::scan_directory` finds
the files and `load_from_file` returns an error for every one of them, so
`load_plugins_from_directory` always comes back empty. Treat this as a
lifecycle hook registry inside your binary.

A plugin cannot add routes either. It gets no router, only the hooks above.

[Docs](https://rust-toxi.dev/docs/toxi-plugin) ·
[Repo](https://github.com/toxi-rs/toxi-plugin) ·
[Changelog](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)
