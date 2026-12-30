# Changelog: `toxi-plugin`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-plugin](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

Plugins load at runtime from shared libraries.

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
  call in `unsafe { }` and drop the `.await`.
- **Breaking:** `load_plugins_from_directory` returns a `LoadReport` with
  the ids it registered and a `LoadFailure` (path and error) for each
  library that did not load or declared an id already taken.
  `PluginLoader::load_from_directory` returns a `DirectoryLoad` with the
  loaded plugins and the failures. One bad library no longer stops the
  rest of the directory. `LoadedPlugin::path` gives the file a plugin came
  from.
- Loading refuses a library built with a different rustc or a different
  version of this crate.
- `initialize` runs `on_load` for every plugin, then enables the ids in
  `PluginConfig::enabled_plugins`, and returns any error. `shutdown` takes
  `&mut self`.
- `on_load` runs once per plugin, before anything else: in `initialize`,
  or in `enable_plugin` for a plugin registered after it. Calling
  `initialize` again loads only new plugins. `shutdown` runs `on_unload`
  only for plugins that were loaded.
- `enable_plugin` on a plugin that is already on, and `disable_plugin` on
  one that is already off, do nothing, so `on_enable` and `on_disable` run
  once per change.
- Hooks reach plugins in registration order, and `list_plugins` uses the
  same order.
- `HookResult::Transform` chains: on a `Custom` hook the next plugin
  receives the transformed value as `data`, a later `Continue` keeps it,
  and the last `Transform` is returned.
- Requires toxi-core 4 and toxi-config 4.
- The minimum supported Rust version is now 1.89.

### Fixed

- Plugins load. In 3.x `load_from_file` always returned an error and there
  was no symbol a plugin could export.
- Hooks reach enabled plugins. In 3.x every plugin counted as disabled, so
  no hook ever fired.
- A directory scan reports failures, per file, instead of returning `Ok`.

### Removed

- **Breaking:** `PluginConfig::auto_reload`. Plugins are not reloaded;
  restart the process to update one.

## 3.1.1 - 2026-09-28

- **toxi-plugin** (`3.1.1`): hook value moves into the final plugin
  instead of cloning per plugin; registration is a single map lookup.
