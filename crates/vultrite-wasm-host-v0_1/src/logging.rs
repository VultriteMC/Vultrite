use crate::vultrite;
use vultrite_wasm_host_common::{logging::log_tracing, state::PluginHostState};

impl vultrite::plugin::logging::Host for PluginHostState {
    fn log(
        &mut self,
        level: vultrite::plugin::logging::Level,
        message: String,
    ) -> wasmtime::Result<()> {
        match level {
            vultrite::plugin::logging::Level::Trace => tracing::trace!("[plugin] {message}"),
            vultrite::plugin::logging::Level::Debug => tracing::debug!("[plugin] {message}"),
            vultrite::plugin::logging::Level::Info => tracing::info!("[plugin] {message}"),
            vultrite::plugin::logging::Level::Warn => tracing::warn!("[plugin] {message}"),
            vultrite::plugin::logging::Level::Error => tracing::error!("[plugin] {message}"),
        }
        Ok(())
    }

    fn log_tracing(&mut self, event: Vec<u8>) -> wasmtime::Result<()> {
        log_tracing(&event);
        Ok(())
    }
}
