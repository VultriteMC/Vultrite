use vultrite_data::{
    packet::{CURRENT_MC_VERSION, LOWEST_SUPPORTED_MC_VERSION},
    translation,
};
use vultrite_protocol::{ConnectionState, java::server::handshake::SHandShake};
use vultrite_util::text::TextComponent;
use tracing::debug;

use crate::{
    net::java::{multiversion, pending::PendingConnection},
    server::Server,
};
use std::sync::{Arc, atomic::Ordering};

impl PendingConnection {
    pub async fn handle_handshake(&mut self, server: &Arc<Server>, handshake: SHandShake) {
        let version = handshake.protocol_version.0 as u32;
        self.server_address = handshake.server_address.to_string();
        self.raw_protocol.store(version, Ordering::Relaxed);
        self.version
            .store(multiversion::effective_wire_version(version));

        debug!("Handshake: next state is {:?}", &handshake.next_state);
        self.connection_state.store(handshake.next_state);
        if handshake.next_state == ConnectionState::Transfer
            && !server.basic_config.accepts_transfers
        {
            self.kick(TextComponent::translate_cross(
                translation::java::MULTIPLAYER_DISCONNECT_TRANSFERS_DISABLED,
                translation::java::MULTIPLAYER_DISCONNECT_TRANSFERS_DISABLED,
                [],
            ))
            .await;
            return;
        }
        if self.connection_state.load() != ConnectionState::Status {
            let protocol = version;
            // Built-in Vultrite multi-version layer (ViaVersion/ViaBackwards-style)
            let mv_cfg = &server.advanced_config.networking.multiversion;
            if multiversion::admits_protocol(mv_cfg, protocol) {
                return;
            }
            // A plugin translating this version (see `register_java_versions`) admits it.
            if server
                .plugin_manager
                .java_versions
                .admits_protocol(protocol)
            {
                return;
            }
            if protocol < LOWEST_SUPPORTED_MC_VERSION.protocol_version() as u32 {
                self.kick(TextComponent::translate_cross(
                    translation::java::MULTIPLAYER_DISCONNECT_OUTDATED_CLIENT,
                    translation::bedrock::DISCONNECTIONSCREEN_OUTDATEDCLIENT,
                    [TextComponent::text(CURRENT_MC_VERSION.to_string())],
                ))
                .await;
            } else if protocol > CURRENT_MC_VERSION.protocol_version() as u32 {
                self.kick(TextComponent::translate_cross(
                    translation::java::MULTIPLAYER_DISCONNECT_OUTDATED_SERVER,
                    translation::bedrock::DISCONNECTIONSCREEN_OUTDATEDSERVER,
                    [TextComponent::text(CURRENT_MC_VERSION.to_string())],
                ))
                .await;
            }
        }
    }
}
