# toxi-plugin

Lets an application register plugins that get called at points in its
lifecycle: load, enable, startup, shutdown, and a hook fired around
requests, auth and model writes. A plugin can be compiled into the host, or
loaded at runtime out of a shared library.

```toml
[dependencies]
toxi-plugin = "4"
```

Through the facade it is the `plugin` feature, which left `default` in
4.0.0:

```toml
toxi = { version = "4", features = ["plugin"] }
```

## Contents

- [Writing a plugin](#writing-a-plugin)
- [The hooks](#the-hooks)
- [The manager](#the-manager)
- [Lifecycle](#lifecycle)
- [Loading from a shared library](#loading-from-a-shared-library)
- [The ABI](#the-abi)
- [Writing the declaration by hand](#writing-the-declaration-by-hand)
- [Why loading is unsafe](#why-loading-is-unsafe)
- [What this does not do](#what-this-does-not-do)

## Writing a plugin

A plugin is any type implementing [`Plugin`]. Nothing else about your crate
is prescribed. Only `info` has no default; every other method does nothing
and returns success.

```rust
use toxi_plugin::{HookResult, Plugin, PluginHook, PluginInfo};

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

let info = Audit.info();
assert_eq!(info.id, "audit");
// A fresh PluginInfo is MIT, with no links and not enabled. The manager
// owns the enabled flag; see list_plugins below.
assert_eq!(info.license, "MIT");
assert_eq!(info.homepage, None);
assert!(!info.enabled);
```

`PluginInfo::new(id, name, version, description, author)` fills the rest in,
and the remaining fields are public, so set them after if you want:

```rust
# use toxi_plugin::PluginInfo;
let mut info = PluginInfo::new("audit", "Audit", "1.0.0", "", "you");
info.license = "Apache-2.0".to_string();
info.repository = Some("https://example.invalid/audit".to_string());
```

The `id` is the key. It is what `enable_plugin`, `disable_plugin`,
`get_plugin` and `is_enabled` take, and two plugins with the same id cannot
both be registered.

## The hooks

`Plugin::hook` is handed a [`PluginHook`] and answers with a
[`HookResult`].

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

| Result | What `execute_hook` does |
|---|---|
| `Continue` | goes on to the next enabled plugin |
| `Transform(Value)` | goes on to the next enabled plugin, carrying the value as the running result |
| `Stop` | stops the chain, and `Stop` is the answer |
| `Response(String)` | returns immediately with that result |
| `Error(toxi_core::Error)` | returns immediately with that result |

`execute_hook` returns `Ok(HookResult)`. An `Error` variant is a result, not
an `Err`: the caller decides what to do about it.

Two things to know before you lean on the chain. The plugins are held in a
`HashMap`, so the order they are called in is not the order they were
registered in and is not stable between runs. And the hook value is cloned
for every plugin but the last, which takes ownership, so a `Custom` hook
carrying a large JSON payload is copied once per enabled plugin before it.

Nothing in Toxi fires these hooks for you. `execute_hook` is a method on the
manager and your application calls it, from a middleware, a handler or
wherever the event happens.

## The manager

```rust
use std::sync::Arc;
use toxi_plugin::{create_manager, HookResult, Plugin, PluginConfig, PluginHook, PluginInfo};

# struct Audit;
# #[async_trait::async_trait]
# impl Plugin for Audit {
#     fn info(&self) -> PluginInfo {
#         PluginInfo::new("audit", "Audit", "1.0.0", "", "you")
#     }
#     async fn hook(&self, _hook: PluginHook) -> HookResult { HookResult::Continue }
# }
let rt = tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build()
    .unwrap();

rt.block_on(async {
    let mut manager = create_manager(PluginConfig::default());
    manager.register_plugin(Arc::new(Audit)).unwrap();

    // Registered, but off. Only enabled plugins receive hooks.
    assert!(!manager.is_enabled("audit"));

    manager.enable_plugin("audit").await.unwrap();
    assert!(manager.is_enabled("audit"));

    let result = manager
        .execute_hook(PluginHook::PreRequest {
            path: "/users".to_string(),
            method: "GET".to_string(),
        })
        .await
        .unwrap();
    assert!(matches!(result, HookResult::Continue));

    // list_plugins reports the manager's flag, not the plugin's own.
    assert!(manager.list_plugins()[0].enabled);

    manager.disable_plugin("audit").await.unwrap();
    assert!(!manager.is_enabled("audit"));
});
```

`create_manager(config)` is `PluginManager::new(config)`.
`PluginManager::default()` also works and uses `PluginConfig::default()`.

| Method | Notes |
|---|---|
| `register_plugin(Arc<dyn Plugin>)` | `Err` if a plugin with that id is already registered |
| `get_plugin(id) -> Option<&Arc<dyn Plugin>>` | registered or not, enabled or not |
| `is_enabled(id) -> bool` | false for an id that is not registered |
| `enable_plugin(id).await` | runs `on_enable`, then sets the flag. `Err(NotFound)` for an unknown id, and the flag stays off if `on_enable` fails |
| `disable_plugin(id).await` | runs `on_disable`, then clears the flag |
| `execute_hook(hook).await` | enabled plugins only |
| `list_plugins() -> Vec<PluginInfo>` | each one's `enabled` overwritten with the manager's flag |

The enabled flag lives in the manager, not in `PluginInfo`. `info()` is
called fresh on every `list_plugins`, so a plugin returning a hand-built
`PluginInfo` cannot lie about whether it is switched on.

`PluginConfig` has two fields:

```rust
use toxi_plugin::PluginConfig;

let config = PluginConfig::default();
assert!(config.enabled_plugins.is_empty());
assert_eq!(config.plugin_directory, "./plugins");
```

`enabled_plugins` is the list `initialize` switches on. `plugin_directory`
is a value the host reads and passes to `load_plugins_from_directory`
itself; the manager does not read it.

## Lifecycle

```text
load_plugins_from_directory   open each library, register what it declares
register_plugin               the same, for a plugin compiled in

initialize                    on_load for every registered plugin,
                              then enable_plugin for every id in
                              PluginConfig::enabled_plugins

startup                       on_startup for every enabled plugin

   ... execute_hook, for as long as the application runs ...

shutdown                      on_shutdown then on_disable for every
                              enabled plugin, clear every flag,
                              then on_unload for every plugin
```

`initialize` reports a failure rather than swallowing it: an `on_load` that
returns `Err`, or an `enabled_plugins` entry naming a plugin that is not
registered, stops it and the error comes back. `shutdown` takes
`&mut self`, because it clears the flags.

## Loading from a shared library

A plugin can live in its own crate and be loaded at runtime from a `.so`,
`.dylib` or `.dll`. Build it as a `cdylib` and export the declaration:

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
toxi-plugin = "4"
async-trait = "0.1"
```

```rust,ignore
use toxi_plugin::{HookResult, Plugin, PluginHook, PluginInfo};

pub struct Audit;

#[async_trait::async_trait]
impl Plugin for Audit {
    fn info(&self) -> PluginInfo {
        PluginInfo::new("audit", "Audit", "1.0.0", "logs every request", "you")
    }
}

toxi_plugin::declare_plugins!(Audit);
```

That is the whole plugin side. `Audit` is the same `impl Plugin` as before,
with no other Toxi machinery around it. One library can declare several
plugins, and each entry is an expression, so a value and a constructor call
both work:

```rust,ignore
toxi_plugin::declare_plugins!(Audit, Metrics::new());
```

The host points the manager at a directory:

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

    let count = unsafe { manager.load_plugins_from_directory("./plugins") }.unwrap();
    println!("registered {count} plugins");

    manager.initialize().await.unwrap();
    manager.startup().await.unwrap();
});
```

`load_plugins_from_directory` returns how many plugins it registered, which
is not the number of files: one library may declare several. It only loads
and registers. `initialize` runs the lifecycle.

`PluginLoader` is the layer underneath, if you want the plugins without a
manager:

```rust
use toxi_plugin::PluginLoader;

let loader = PluginLoader::new();

// Only `.so`, `.dylib` and `.dll`, sorted by path. A directory that is
// not there is not an error, it is no plugins.
let found = loader.scan_directory("/nonexistent-plugin-dir").unwrap();
assert!(found.is_empty());
```

`load_from_file` and `load_from_directory` are both `unsafe` and both
return `Vec<LoadedPlugin>`. A library that fails to open, exports no
declaration, fails a version check or declares no plugins is reported, not
skipped.

[`LoadedPlugin`] is a plugin paired with the library it came out of:

| Method | |
|---|---|
| `plugin() -> &Arc<dyn Plugin>` | the plugin |
| `into_parts() -> (Arc<dyn Plugin>, Arc<Library>)` | both halves |

Hold on to the library. The plugin's code, its vtable and its destructor all
live inside it, so dropping it while the plugin is still alive unmaps the
code the process is about to run. `LoadedPlugin` declares the plugin before
the library so the plugin is dropped first, and the manager keeps the
library beside every plugin it registered. `into_parts` hands you both and
makes that your problem.

## The ABI

A plugin library exports one symbol holding one struct.

```rust
use toxi_plugin::{PLUGIN_ABI_VERSION, PLUGIN_API_VERSION, PLUGIN_DECLARATION_SYMBOL, RUSTC_VERSION};

assert_eq!(PLUGIN_DECLARATION_SYMBOL, b"toxi_plugin_declaration\0");
assert_eq!(PLUGIN_ABI_VERSION, 1);

// This crate's own version, and the compiler that built it. Both sides
// bake these in, and the loader compares them.
assert_eq!(PLUGIN_API_VERSION, env!("CARGO_PKG_VERSION"));
assert!(RUSTC_VERSION.starts_with("rustc "));
```

| Item | What it is |
|---|---|
| `PLUGIN_DECLARATION_SYMBOL` | `b"toxi_plugin_declaration\0"`, the symbol the loader looks up |
| `PLUGIN_ABI_VERSION` | `u32`, bumped when the shape of `PluginDeclaration` changes |
| `PLUGIN_API_VERSION` | this crate's `CARGO_PKG_VERSION` |
| `RUSTC_VERSION` | the `rustc --version` string, filled in by the build script |
| `PluginDeclaration` | `#[repr(C)]`, the four fields below |
| `PluginRegistrar` | the trait the host passes in, with one method, `register(Box<dyn Plugin>)` |

`PluginDeclaration` is:

```rust,ignore
#[repr(C)]
pub struct PluginDeclaration {
    pub abi_version: u32,
    pub rustc_version: &'static str,
    pub plugin_api_version: &'static str,
    pub register: unsafe extern "C" fn(&mut dyn PluginRegistrar),
}
```

`repr(C)` pins the field order so the host can read the struct before it has
agreed with the library about anything else. It does not make the contents
C: `&'static str` and `&mut dyn PluginRegistrar` are Rust fat pointers with
no C equivalent, which is why both sides are pinned to one compiler rather
than to a stable layout.

The loader checks three things, in this order, and refuses on the first
mismatch with a message naming the file, what disagreed, and both values:

1. `abi_version` against `PLUGIN_ABI_VERSION`
2. `plugin_api_version` against `PLUGIN_API_VERSION`
3. `rustc_version` against `RUSTC_VERSION`

```text
./plugins/audit.so: built against rustc rustc 1.99.0 (...), host has rustc 1.100.1 (...)
```

The rustc string is compared whole, so a nightly, a different patch release
and a differently built toolchain are all mismatches. That is deliberate:
a `Box<dyn Plugin>` built over there is called through a vtable laid out
over there, and `dyn` layout is not stable between compiler versions. Build
the host and every plugin with one toolchain, out of one workspace if you
can.

A library with no `toxi_plugin_declaration` symbol is refused the same way,
with a message saying so.

## Writing the declaration by hand

`declare_plugins!` writes the static for you. It is not magic and nothing
stops you writing it yourself, which is what to do if you want to decide
at load time which plugins to hand over:

```rust,ignore
use toxi_plugin::{
    Plugin, PluginDeclaration, PluginRegistrar, PLUGIN_ABI_VERSION, PLUGIN_API_VERSION,
    RUSTC_VERSION,
};

#[allow(improper_ctypes_definitions)]
unsafe extern "C" fn register(registrar: &mut dyn PluginRegistrar) {
    registrar.register(Box::new(Audit));

    if std::env::var("AUDIT_METRICS").is_ok() {
        registrar.register(Box::new(Metrics::new()));
    }
}

#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static toxi_plugin_declaration: PluginDeclaration = PluginDeclaration {
    abi_version: PLUGIN_ABI_VERSION,
    rustc_version: RUSTC_VERSION,
    plugin_api_version: PLUGIN_API_VERSION,
    register,
};
```

Three things matter. The static must be named exactly
`toxi_plugin_declaration` and be `#[unsafe(no_mangle)]`, or the loader will
not find it. The three version fields must be the constants, not literals:
copying `"4.0.0"` in by hand is how a plugin passes a check it should have
failed. And `register` must push at least one plugin, because a library
that declares none is refused.

## Why loading is unsafe

`PluginLoader::load_from_file`, `load_from_directory` and
`PluginManager::load_plugins_from_directory` are all `unsafe`, and the
reason is not a technicality.

Opening a shared library runs its initialisers before any of your code gets
a say, and then the loader calls a function pointer out of it. Whatever is
at that path has the whole process: your memory, your file descriptors, your
credentials. Pointing the loader at a directory anyone else can write to is
the same as letting them run code as you. The version checks happen after
the library is open, so they protect you from the wrong build of a plugin
you trust, not from a plugin you should not have opened.

There is one more condition, and it is the one the declaration does not
check. **The host and every plugin must use the same global allocator.** A
`cdylib` links its own copy of the standard library, so a plugin with its
own `#[global_allocator]`, or a host with one the plugin does not have,
gives you two allocators in one process. A `Box<dyn Plugin>` allocated by
the plugin and then freed by the host goes to the wrong `free`, which is
undefined behaviour. It happens to work when both sides use the default
system allocator, because then both sides are calling the same `malloc`.
`PluginDeclaration` carries no allocator identity, so nothing detects this:
if your host sets a `#[global_allocator]`, dynamic plugins are not safe to
load.

## What this does not do

**No hot reload.** A loaded library stays loaded for the life of the
process. There is no reload call and no watcher. Unloading a library whose
code is still reachable, from a live `Arc<dyn Plugin>`, a spawned task, a
thread local or a destructor that has not run yet, is a much harder problem
than loading one, and nothing here claims to have solved it. Restart the
process.

**Plugins get hooks, not the router.** A plugin cannot add a route, register
middleware or reach the `Router` at all. The `Plugin` trait is the whole
surface: the lifecycle methods and `hook`. If a plugin needs to answer a
request, your application routes to a handler that calls `execute_hook` and
acts on what comes back.

**`HookResult::Response` is a `String`, not a response.** It is a signal
carrying text, not a built `ToxiResponse`, and it is the caller that decides
what status and headers to put around it.

**Nothing calls `execute_hook` for you.** There is no integration that fires
`PreRequest` on every request. Wire it up where you want it.

[`Plugin`]: https://docs.rs/toxi-plugin/latest/toxi_plugin/trait.Plugin.html
[`PluginHook`]: https://docs.rs/toxi-plugin/latest/toxi_plugin/enum.PluginHook.html
[`HookResult`]: https://docs.rs/toxi-plugin/latest/toxi_plugin/enum.HookResult.html
[`LoadedPlugin`]: https://docs.rs/toxi-plugin/latest/toxi_plugin/struct.LoadedPlugin.html

[Docs](https://rust-toxi.dev/docs/toxi-plugin) ·
[Repo](https://github.com/toxi-rs/toxi-plugin) ·
[Changelog](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)
