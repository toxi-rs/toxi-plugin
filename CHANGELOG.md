# Changelog: `toxi-plugin`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-plugin](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Fixed

- Plugins could not be loaded from disk. `PluginLoader::load_from_file`
  returned an error for every path, so `load_plugins_from_directory`
  scanned the directory, failed each library, swallowed the failures and
  returned `Ok` with nothing registered. It now opens the library, reads
  the plugin declaration and hands back the plugins it holds.
- Hooks never reached a plugin. `execute_hook` filtered on
  `PluginInfo::enabled`, which came fresh off the plugin on every call and
  is `false` out of `PluginInfo::new`, and `enable_plugin` had nowhere to
  write the flag. The manager now owns the enabled state, `enable_plugin`
  and `disable_plugin` set it, and `list_plugins` reports it.

### Added

- `abi`, the host and library contract: `PluginDeclaration`,
  `PluginRegistrar`, `PLUGIN_ABI_VERSION`, `PLUGIN_API_VERSION`,
  `RUSTC_VERSION` and `PLUGIN_DECLARATION_SYMBOL`.
- `declare_plugins!`, which writes the exported declaration for a
  `cdylib` plugin. One library may declare several plugins.
- `LoadedPlugin`, a plugin paired with the library keeping its code
  mapped.
- `PluginManager::get_plugin`, `is_enabled` and `startup`.
- `Default` for `PluginLoader` and `PluginManager`.

### Removed

- **Breaking:** `PluginConfig::auto_reload`. Nothing read it, so a host that
  set it got no reloading and no warning. Unloading a live library safely is
  a larger problem than loading one, and the field promised the answer to it.

### Changed

- `PluginLoader::load_from_file` and `load_from_directory` are `unsafe`,
  return every plugin a library declares, and no longer print. They
  report a library that fails to load instead of skipping it.
  `load_from_directory` is no longer `async`; none of the work was.
- `PluginManager::load_plugins_from_directory` is `unsafe`, synchronous,
  and returns how many plugins it registered. It only loads and
  registers; the lifecycle moved to `initialize`.
- `PluginManager::initialize` runs `on_load` for every registered plugin
  and then enables the ones `PluginConfig::enabled_plugins` names,
  reporting a failure instead of discarding it. `shutdown` takes
  `&mut self` and disables before unloading.
- Load refuses a library built by a different rustc, against a different
  version of this crate, or exporting no declaration. A build script
  bakes the compiler version into both sides.
- Dropped the unused `chrono` dependency.
- Needs toxi-core 4 and toxi-config 4.

## 3.1.1 - 2026-09-28

- **toxi-plugin** (`3.1.1`): hook value moves into the final plugin
  instead of cloning per plugin; registration is a single map lookup.
