use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use libloading::{Library, Symbol};
use toxi_core::{Error, Result};

use crate::abi::{
    PluginDeclaration, PluginRegistrar, PLUGIN_ABI_VERSION, PLUGIN_API_VERSION,
    PLUGIN_DECLARATION_SYMBOL, RUSTC_VERSION,
};
use crate::Plugin;

/// A plugin together with the library it came out of.
///
/// Field order is load bearing: the plugin is dropped before the library, so
/// its destructor still has code to run.
pub struct LoadedPlugin {
    plugin: Arc<dyn Plugin>,
    library: Arc<Library>,
    path: PathBuf,
}

impl LoadedPlugin {
    /// The plugin itself.
    pub fn plugin(&self) -> &Arc<dyn Plugin> {
        &self.plugin
    }

    /// The library file it came from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Split into the plugin and the library keeping it alive. Drop the
    /// library while the plugin is still in use and the process will fault.
    pub fn into_parts(self) -> (Arc<dyn Plugin>, Arc<Library>) {
        (self.plugin, self.library)
    }
}

/// A library that did not load, and why.
#[derive(Debug)]
pub struct LoadFailure {
    /// The library file.
    pub path: PathBuf,
    /// What went wrong. The message starts with the path.
    pub error: Error,
}

/// What [`PluginLoader::load_from_directory`] found: the plugins that
/// loaded, and the files that did not.
#[derive(Default)]
pub struct DirectoryLoad {
    /// Every plugin from every library that loaded, in file name order.
    pub plugins: Vec<LoadedPlugin>,
    /// One entry per library that did not load.
    pub failures: Vec<LoadFailure>,
}

#[derive(Default)]
struct Collector {
    plugins: Vec<Box<dyn Plugin>>,
}

impl PluginRegistrar for Collector {
    fn register(&mut self, plugin: Box<dyn Plugin>) {
        self.plugins.push(plugin);
    }
}

/// Loads plugins out of shared libraries on disk.
pub struct PluginLoader;

impl Default for PluginLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginLoader {
    /// Create a new plugin loader.
    pub fn new() -> Self {
        Self
    }

    /// Load every plugin a shared library declares.
    ///
    /// # Safety
    ///
    /// Runs the library's initialisers and then its `register` function. The
    /// caller is trusting whatever is at `path` with the whole process.
    pub unsafe fn load_from_file<P: AsRef<Path>>(&self, path: P) -> Result<Vec<LoadedPlugin>> {
        let path = path.as_ref();
        let library = unsafe { Library::new(path) }
            .map_err(|e| Error::InternalServerError(format!("{}: {e}", path.display())))?;

        let declaration = {
            let symbol: Symbol<*const PluginDeclaration> =
                unsafe { library.get(PLUGIN_DECLARATION_SYMBOL) }.map_err(|e| {
                    Error::InternalServerError(format!(
                        "{}: no toxi_plugin_declaration symbol, is this a toxi plugin? ({e})",
                        path.display()
                    ))
                })?;
            unsafe { **symbol }
        };

        check(path, &declaration)?;

        let mut collector = Collector::default();
        unsafe { (declaration.register)(&mut collector) };

        if collector.plugins.is_empty() {
            return Err(Error::InternalServerError(format!(
                "{}: declared no plugins",
                path.display()
            )));
        }

        let library = Arc::new(library);
        Ok(collector
            .plugins
            .into_iter()
            .map(|plugin| LoadedPlugin {
                plugin: Arc::from(plugin),
                library: library.clone(),
                path: path.to_path_buf(),
            })
            .collect())
    }

    /// Scan a directory for shared libraries.
    pub fn scan_directory<P: AsRef<Path>>(&self, path: P) -> Result<Vec<PathBuf>> {
        let dir = path.as_ref();
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut plugins = Vec::new();
        for entry in
            fs::read_dir(dir).map_err(|e| Error::InternalServerError(e.to_string()))?
        {
            let entry = entry.map_err(|e| Error::InternalServerError(e.to_string()))?;
            let path = entry.path();

            let is_plugin_file = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|ext| matches!(ext, "so" | "dylib" | "dll"))
                .unwrap_or(false);
            if is_plugin_file {
                plugins.push(path);
            }
        }

        plugins.sort();
        Ok(plugins)
    }

    /// Load every plugin in a directory.
    ///
    /// Each library is tried on its own: one that fails goes into
    /// [`DirectoryLoad::failures`] with its path, and the rest still load.
    /// `Err` only when the directory cannot be read.
    ///
    /// # Safety
    ///
    /// Same as [`load_from_file`](Self::load_from_file), for every library in
    /// the directory.
    pub unsafe fn load_from_directory<P: AsRef<Path>>(&self, path: P) -> Result<DirectoryLoad> {
        let mut found = DirectoryLoad::default();
        for plugin_path in self.scan_directory(path)? {
            match unsafe { self.load_from_file(&plugin_path) } {
                Ok(plugins) => found.plugins.extend(plugins),
                Err(error) => found.failures.push(LoadFailure { path: plugin_path, error }),
            }
        }
        Ok(found)
    }
}

fn check(path: &Path, declaration: &PluginDeclaration) -> Result<()> {
    let mismatch = |what: &str, theirs: &str, ours: &str| {
        Err(Error::InternalServerError(format!(
            "{}: built against {what} {theirs}, host has {ours}",
            path.display()
        )))
    };

    if declaration.abi_version != PLUGIN_ABI_VERSION {
        return mismatch(
            "plugin ABI",
            &declaration.abi_version.to_string(),
            &PLUGIN_ABI_VERSION.to_string(),
        );
    }
    if declaration.plugin_api_version != PLUGIN_API_VERSION {
        return mismatch(
            "toxi-plugin",
            declaration.plugin_api_version,
            PLUGIN_API_VERSION,
        );
    }
    if declaration.rustc_version != RUSTC_VERSION {
        return mismatch("rustc", declaration.rustc_version, RUSTC_VERSION);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PluginInfo;

    struct TestPlugin;

    #[async_trait::async_trait]
    impl Plugin for TestPlugin {
        fn info(&self) -> PluginInfo {
            PluginInfo::new(
                "test-plugin",
                "Test Plugin",
                "1.0.0",
                "A test plugin for Toxi",
                "Test Author",
            )
        }
    }

    #[test]
    fn test_plugin_info() {
        let plugin = TestPlugin;
        let info = plugin.info();

        assert_eq!(info.id, "test-plugin");
        assert_eq!(info.name, "Test Plugin");
        assert_eq!(info.version, "1.0.0");
    }

    #[test]
    fn missing_directory_scans_empty() {
        let loader = PluginLoader::new();
        assert!(loader
            .scan_directory("/nonexistent-plugin-dir")
            .unwrap()
            .is_empty());
    }
}
