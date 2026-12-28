# Changelog: `toxi-plugin`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-plugin](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Added

- Load plugins at runtime from shared libraries with
  `PluginManager::load_plugins_from_directory` or `PluginLoader`.
- `declare_plugins!` exports one or more plugins from a `cdylib`.
- The `abi` module: `PluginDeclaration`, `PluginRegistrar`,
  `PLUGIN_ABI_VERSION`, `PLUGIN_API_VERSION`, `RUSTC_VERSION` and
  `PLUGIN_DECLARATION_SYMBOL`.
- `LoadedPlugin`, a plugin together with the library it came from.
- `PluginManager::get_plugin`, `is_enabled` and `startup`.
- `Default` for `PluginLoader` and `PluginManager`.

### Changed

- The manager tracks which plugins are enabled. `enable_plugin` and
  `disable_plugin` switch them, `list_plugins` reports it, and hooks go to
  enabled plugins.
- **Breaking:** `PluginLoader::load_from_file`, `load_from_directory` and
  `PluginManager::load_plugins_from_directory` are `unsafe` and not
  `async`, because they run native code from a shared library. Wrap the
  call in `unsafe { }` and drop the `.await`. They report libraries that
  fail to load, and `load_plugins_from_directory` returns how many plugins
  it registered.
- Loading refuses a library built with a different rustc or a different
  version of this crate.
- `initialize` runs `on_load` for every plugin, then enables the ids in
  `PluginConfig::enabled_plugins`, and returns any error. `shutdown` takes
  `&mut self`.
- Requires toxi-core 4 and toxi-config 4.
- The minimum supported Rust version is now 1.89.

### Fixed

- Plugins load. In 3.x `load_from_file` always returned an error and there
  was no symbol a plugin could export.
- Hooks reach enabled plugins. In 3.x every plugin counted as disabled, so
  no hook ever fired.
- A directory scan reports failures instead of returning `Ok`.

### Removed

- **Breaking:** `PluginConfig::auto_reload`. Plugins are not reloaded;
  restart the process to update one.

## 3.1.1 - 2026-09-28

- **toxi-plugin** (`3.1.1`): hook value moves into the final plugin
  instead of cloning per plugin; registration is a single map lookup.
