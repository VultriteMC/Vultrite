use std::{
    any::Any,
    sync::{Arc, LazyLock},
};

use libloading::Library;

use crate::plugin::{
    Context, PLUGIN_API_VERSION, PluginFuture,
    loader::{PluginLoadFuture, PluginUnloadFuture},
};

use super::{LoaderError, Path, Plugin, PluginLoader, PluginMetadata};

/// ABI-safe static metadata exported by universal / C-ABI native `.dll`/`.so`/`.dylib` plugins
/// (`SERVER_METADATA` symbol). Avoids cross-allocator heap corruption with `mimalloc` on Windows.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NativeServerPluginMetadata {
    pub name: &'static str,
    pub version: &'static str,
    pub authors: &'static str,
    pub description: &'static str,
}

impl From<NativeServerPluginMetadata> for PluginMetadata {
    fn from(m: NativeServerPluginMetadata) -> Self {
        Self {
            name: m.name.to_string(),
            version: m.version.to_string(),
            authors: m
                .authors
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            description: m.description.to_string(),
            dependencies: Vec::new(),
            permissions: Vec::new(),
        }
    }
}

type NativeServerOnLoadFn = extern "C" fn(&Context) -> i32;
type NativeServerOnUnloadFn = extern "C" fn();

struct NativeCAbiPlugin {
    on_load_fn: NativeServerOnLoadFn,
    on_unload_fn: Option<NativeServerOnUnloadFn>,
}

// SAFETY: Function pointers exported by a loaded dynamic library are safe to store & invoke across threads.
unsafe impl Send for NativeCAbiPlugin {}
unsafe impl Sync for NativeCAbiPlugin {}

impl Plugin for NativeCAbiPlugin {
    fn on_load(&self, server: Arc<Context>) -> PluginFuture<'_, Result<(), String>> {
        let on_load_fn = self.on_load_fn;
        Box::pin(async move {
            let code = on_load_fn(&server);
            if code == 0 {
                Ok(())
            } else {
                Err(format!("Native plugin server_plugin_on_load returned error code {code}"))
            }
        })
    }

    fn on_unload(&self, _server: Arc<Context>) -> PluginFuture<'_, Result<(), String>> {
        let on_unload_fn = self.on_unload_fn;
        Box::pin(async move {
            if let Some(f) = on_unload_fn {
                f();
            }
            Ok(())
        })
    }
}

pub struct NativePluginLoader;

impl PluginLoader for NativePluginLoader {
    fn load<'a>(&'a self, path: &'a Path) -> PluginLoadFuture<'a> {
        Box::pin(async {
            let path = path.to_owned();

            // SAFETY: Loading dynamic library from path configured by server administrator.
            let library = unsafe { Library::new(&path) }
                .map_err(|e| LoaderError::LibraryLoad(e.to_string()))?;

            // Ensure this plugin was built against a compatible Vultrite plugin API version
            // SAFETY: `VULTRITE_API_VERSION` is an exported `u32` constant symbol.
            let plugin_api_version = unsafe {
                match library.get::<*const u32>(b"VULTRITE_API_VERSION\0") {
                    Ok(symbol) => **symbol,
                    Err(_) => return Err(LoaderError::ApiVersionMissing),
                }
            };

            if plugin_api_version != PLUGIN_API_VERSION {
                return Err(LoaderError::ApiVersionMismatch {
                    plugin_version: plugin_api_version,
                    server_version: PLUGIN_API_VERSION,
                });
            }

            // Preferred C-ABI path (crash-free across Windows DLL + mimalloc boundary):
            // `SERVER_METADATA` (`NativeServerPluginMetadata`) + `server_plugin_on_load(&Context) -> i32`.
            let c_abi_meta = unsafe {
                library
                    .get::<*const NativeServerPluginMetadata>(b"SERVER_METADATA\0")
                    .ok()
                    .map(|s| (**s).into())
            };
            let c_abi_on_load = unsafe {
                library
                    .get::<NativeServerOnLoadFn>(b"server_plugin_on_load\0")
                    .ok()
                    .map(|s| *s)
            };

            if let (Some(metadata), Some(on_load_fn)) = (c_abi_meta, c_abi_on_load) {
                let on_unload_fn = unsafe {
                    library
                        .get::<NativeServerOnUnloadFn>(b"server_plugin_on_unload\0")
                        .ok()
                        .map(|s| *s)
                };
                let plugin: Arc<dyn Plugin> = Arc::new(NativeCAbiPlugin {
                    on_load_fn,
                    on_unload_fn,
                });
                return Ok((
                    plugin,
                    metadata,
                    Box::new(library) as Box<dyn Any + Send + Sync>,
                ));
            }

            // Legacy Rust-ABI fallback (`METADATA: LazyLock<PluginMetadata>` + `plugin() -> Box<dyn Plugin>`)
            let metadata = unsafe {
                let metadata = library
                    .get::<*const LazyLock<PluginMetadata>>(b"METADATA\0")
                    .map_err(|_| LoaderError::MetadataMissing)?;
                (**metadata).clone()
            };

            let plugin_factory = unsafe {
                library
                    .get::<fn() -> Box<dyn Plugin>>(b"plugin\0")
                    .map_err(|_| LoaderError::EntrypointMissing)?
            };

            Ok((
                Arc::from(plugin_factory()),
                metadata,
                Box::new(library) as Box<dyn Any + Send + Sync>,
            ))
        })
    }

    fn can_load(&self, path: &Path) -> bool {
        let ext = path.extension().unwrap_or_default();

        if cfg!(target_os = "windows") {
            ext.eq_ignore_ascii_case("dll")
        } else if cfg!(target_os = "macos") {
            ext.eq_ignore_ascii_case("dylib")
        } else {
            ext.eq_ignore_ascii_case("so")
        }
    }

    fn unload(&self, data: Box<dyn Any + Send + Sync>) -> PluginUnloadFuture<'_> {
        Box::pin(async {
            data.downcast::<Library>()
                .map_or(Err(LoaderError::InvalidLoaderData), |library| {
                    drop(library);
                    Ok(())
                })
        })
    }

    /// Windows specific issue: Windows locks DLLs, so we must indicate they cannot be unloaded.
    fn can_unload(&self) -> bool {
        !cfg!(target_os = "windows")
    }

    fn binding_language(&self, _data: &(dyn Any + Send + Sync)) -> Option<String> {
        Some("native".to_string())
    }
}
