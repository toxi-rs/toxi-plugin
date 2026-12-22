//! The contract between a plugin library and the host that loads it.
//!
//! A plugin crate is a `cdylib` that exports one symbol,
//! [`PLUGIN_DECLARATION_SYMBOL`], holding a [`PluginDeclaration`]. The
//! [`declare_plugins!`](crate::declare_plugins) macro writes it, but nothing
//! stops a plugin from writing the static itself.
//!
//! Both sides must be built by the same rustc and against the same version of
//! this crate. The loader checks and refuses otherwise: a `Box<dyn Plugin>`
//! built over there is called through a vtable that lives over there, and the
//! two sides have to agree on its shape.

use crate::Plugin;

/// Symbol the loader looks up in a plugin library.
pub const PLUGIN_DECLARATION_SYMBOL: &[u8] = b"toxi_plugin_declaration\0";

/// Bumped whenever the shape of [`PluginDeclaration`] changes.
pub const PLUGIN_ABI_VERSION: u32 = 1;

/// Version of this crate, as seen by whichever side is asking.
pub const PLUGIN_API_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Compiler that built this crate, filled in by the build script.
pub const RUSTC_VERSION: &str = env!("TOXI_PLUGIN_RUSTC_VERSION");

/// Collects the plugins a library hands over.
///
/// The host passes one of these into the library's `register` function. A
/// library may register as many plugins as it likes.
pub trait PluginRegistrar {
    /// Hand one plugin to the host.
    fn register(&mut self, plugin: Box<dyn Plugin>);
}

/// What a plugin library exports so the host can find its way in.
///
/// `repr(C)` pins the field order. The pointers inside are Rust fat pointers
/// with no C equivalent, which is why both sides are pinned to one rustc.
#[repr(C)]
#[derive(Copy, Clone)]
#[allow(improper_ctypes_definitions)]
pub struct PluginDeclaration {
    /// Must equal [`PLUGIN_ABI_VERSION`].
    pub abi_version: u32,
    /// Must equal the host's [`RUSTC_VERSION`].
    pub rustc_version: &'static str,
    /// Must equal the host's [`PLUGIN_API_VERSION`].
    pub plugin_api_version: &'static str,
    /// Called once per load, with a registrar to push plugins into.
    pub register: unsafe extern "C" fn(&mut dyn PluginRegistrar),
}

/// Export plugins from a `cdylib` so [`PluginLoader`](crate::PluginLoader) can
/// find them.
///
/// Takes one expression per plugin, each evaluating to a value implementing
/// [`Plugin`].
///
/// ```ignore
/// toxi_plugin::declare_plugins!(Hello, Metrics::new());
/// ```
#[macro_export]
macro_rules! declare_plugins {
    ($($plugin:expr),+ $(,)?) => {
        #[allow(non_upper_case_globals)]
        #[unsafe(no_mangle)]
        pub static toxi_plugin_declaration: $crate::PluginDeclaration =
            $crate::PluginDeclaration {
                abi_version: $crate::PLUGIN_ABI_VERSION,
                rustc_version: $crate::RUSTC_VERSION,
                plugin_api_version: $crate::PLUGIN_API_VERSION,
                register: {
                    #[allow(improper_ctypes_definitions)]
                    unsafe extern "C" fn register(
                        registrar: &mut dyn $crate::PluginRegistrar,
                    ) {
                        $( registrar.register(::std::boxed::Box::new($plugin)); )+
                    }
                    register
                },
            };
    };
}
