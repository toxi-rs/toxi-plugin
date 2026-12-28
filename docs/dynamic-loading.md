# Loading plugins from shared libraries

A plugin can live in its own crate and be loaded at runtime from a `.so`,
`.dylib` or `.dll`.

## The plugin crate

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
toxi-plugin = "4"
async-trait = "0.1"
```

```rust,ignore
// ignored here because it builds as a cdylib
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

One library can declare several plugins. Each entry is an expression:

```rust,ignore
// `Audit` and `Metrics` are plugin types defined in the same crate
toxi_plugin::declare_plugins!(Audit, Metrics::new());
```

## The loader

`PluginManager::load_plugins_from_directory` opens every library in a
directory and registers what it declares. It returns a `LoadReport`:
`registered` holds the ids it registered (one library can declare several),
and `failures` holds a `LoadFailure { path, error }` for each library that
did not load or declared an id already taken. One bad file does not stop
the others. It is an `Err` only when the directory cannot be read.

To load plugins without a manager, use `PluginLoader`:

```rust
use toxi_plugin::PluginLoader;

let loader = PluginLoader::new();

// Finds .so, .dylib and .dll files, sorted by path.
// A missing directory gives an empty list.
let found = loader.scan_directory("/nonexistent-plugin-dir").unwrap();
assert!(found.is_empty());
```

`load_from_file` returns `Vec<LoadedPlugin>`. A library that cannot be
opened, has no declaration, fails a version check or declares no plugins is
an error. `load_from_directory` tries each library on its own and returns a
`DirectoryLoad`: `plugins` from every library that loaded, and `failures`
for the rest, each with its path.

A `LoadedPlugin` holds the plugin and the library it came from:

| Method | Returns |
|---|---|
| `plugin()` | `&Arc<dyn Plugin>` |
| `path()` | the library file it came from |
| `into_parts()` | `(Arc<dyn Plugin>, Arc<Library>)` |

If you call `into_parts`, keep the library alive for as long as the plugin
is in use. The plugin's code lives inside it.

## Version checks

Each library exports one symbol, `toxi_plugin_declaration`, holding a
`PluginDeclaration`. The loader compares three values with the app's own
and refuses a library if any differ:

1. `abi_version` with `PLUGIN_ABI_VERSION`
2. `plugin_api_version` with `PLUGIN_API_VERSION` (the `toxi-plugin` version)
3. `rustc_version` with `RUSTC_VERSION` (the exact `rustc --version` string)

```rust
use toxi_plugin::{PLUGIN_ABI_VERSION, PLUGIN_API_VERSION, PLUGIN_DECLARATION_SYMBOL, RUSTC_VERSION};

assert_eq!(PLUGIN_DECLARATION_SYMBOL, b"toxi_plugin_declaration\0");
assert_eq!(PLUGIN_ABI_VERSION, 1);
assert_eq!(PLUGIN_API_VERSION, env!("CARGO_PKG_VERSION"));
assert!(RUSTC_VERSION.starts_with("rustc "));
```

The error names the file and both values:

```text
./plugins/audit.so: built against rustc rustc 1.99.0 (...), host has rustc 1.100.1 (...)
```

Build the app and every plugin with one toolchain, ideally in one
workspace.

## Writing the declaration by hand

`declare_plugins!` writes the declaration for you. Write it yourself if you
want to choose at load time which plugins to register:

```rust,ignore
// in a cdylib crate that defines `Audit` and `Metrics`
use toxi_plugin::{
    PluginDeclaration, PluginRegistrar, PLUGIN_ABI_VERSION, PLUGIN_API_VERSION, RUSTC_VERSION,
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

- Name the static exactly `toxi_plugin_declaration` and mark it
  `#[unsafe(no_mangle)]`.
- Use the constants for the three version fields, not literals.
- Register at least one plugin.

## Safety

Loading a library runs its code with full access to your process. The
version checks catch the wrong build of a plugin you trust; they do not
make an untrusted library safe.

The app and every plugin must use the same global allocator. With the
default system allocator on both sides this holds. If the app sets a
custom `#[global_allocator]`, do not load dynamic plugins.

A loaded library stays loaded until the process exits.
