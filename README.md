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

## Loading from a shared library

A plugin can also live in its own crate and be loaded at runtime from a
`.so`, `.dylib` or `.dll`. Build it as a `cdylib` and export the
declaration:

```toml
[lib]
crate-type = ["cdylib"]
```

```rust
toxi_plugin::declare_plugins!(Audit);
```

That is all the plugin side needs. `Audit` is the same `impl Plugin` as
above, with no other toxi machinery around it. One library can declare
several plugins: `declare_plugins!(Audit, Metrics::new())`.

The host points the manager at a directory:

```rust
let mut manager = create_manager(PluginConfig {
    enabled_plugins: vec!["audit".into()],
    ..Default::default()
});

unsafe { manager.load_plugins_from_directory("./plugins") }?;
manager.initialize().await?;
```

`load_plugins_from_directory` is `unsafe` because it runs native code of
the directory's choosing. It only loads and registers. `initialize` then
runs `on_load` for every plugin and enables the ones `enabled_plugins`
names; only enabled plugins receive hooks. `shutdown` reverses it.

The manager holds each library open for as long as the plugins out of it
are alive, since their code and vtables live there.

Host and plugin must be built by the same rustc and against the same
version of `toxi-plugin`. Both are baked into the declaration and compared
at load time, and a mismatch is refused with a message saying which side
has what. So is a library that exports no declaration.

If you would rather skip the macro, write the `toxi_plugin_declaration`
static yourself; `toxi_plugin::abi` is the whole contract.

A plugin cannot add routes. It gets no router, only the hooks above.

[Docs](https://rust-toxi.dev/docs/toxi-plugin) ·
[Repo](https://github.com/toxi-rs/toxi-plugin) ·
[Changelog](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)
