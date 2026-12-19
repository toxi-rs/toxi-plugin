# Changelog: `toxi-plugin`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-plugin](https://github.com/toxi-rs/toxi-plugin/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Added

- `Default` for `PluginLoader`.

### Changed

- Needs toxi-core 4 and toxi-config 4.

## 3.1.1 - 2026-09-28

- **toxi-plugin** (`3.1.1`): hook value moves into the final plugin
  instead of cloning per plugin; registration is a single map lookup.
