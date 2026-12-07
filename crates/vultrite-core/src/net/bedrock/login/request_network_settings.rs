#[allow(clippy::wildcard_imports)]
use super::*;
use crate::net::bedrock::BedrockVersions;
use std::sync::atomic::Ordering;

const INCOMPATIBLE_PROTOCOL_FLUSH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);

/// Bedrock 1.20.60 (protocol 649) added a 1-byte compression method prefix after `0xFE`.
const PREFIXED_COMPRESSION_MIN_PROTOCOL: u32 = 649;

fn incompatible_protocol_status(
    client_network_version: i32,
    versions: &BedrockVersions,
    mv_cfg: &vultrite_config::networking::MultiVersionConfig,
) -> Option<CPlayStatus> {
    if let Ok(protocol) = u32::try_from(client_network_version)
        && (protocol == CURRENT_BEDROCK_MC_PROTOCOL
            || crate::net::java::multiversion::admits_bedrock_protocol(mv_cfg, protocol)
            || versions.is_registered(protocol))
    {
        return None;
    }
    Some(
        if client_network_version < CURRENT_BEDROCK_MC_PROTOCOL as i32 {
            CPlayStatus::OutdatedClient
        } else {
            CPlayStatus::OutdatedServer
        },
    )
}

impl BedrockClient {
    async fn reject_incompatible_protocol(&self, status: CPlayStatus) {
        self.send_packet(&status).await;
        if let Err(error) = self
            .session
            .flush_reliable(INCOMPATIBLE_PROTOCOL_FLUSH_TIMEOUT)
            .await
        {
            debug!(
                address = %self.address,
                %error,
                "Failed to flush Bedrock version rejection"
            );
        }
        self.close().await;
    }

    /// Admits a pre-1.19.30 client that sends `SLogin` directly without `SRequestNetworkSettings`.
    pub async fn admit_legacy_login_protocol(
        &self,
        client_network_version: i32,
        server: &Server,
    ) -> bool {
        if let Some(status) = incompatible_protocol_status(
            client_network_version,
            &server.plugin_manager.bedrock_versions,
            &server.advanced_config.networking.multiversion,
        ) {
            self.reject_incompatible_protocol(status).await;
            return false;
        }
        let protocol = client_network_version as u32;
        self.protocol_version.store(protocol, Ordering::Relaxed);
        self.version
            .store(BedrockMinecraftVersion::from_protocol(protocol));
        self.set_prefixed_compression(protocol >= PREFIXED_COMPRESSION_MIN_PROTOCOL)
            .await;
        self.set_compression(
            server
                .advanced_config
                .networking
                .bedrock
                .compression
                .info
                .clone(),
        )
        .await;
        true
    }

    pub async fn handle_request_network_settings(
        &self,
        packet: SRequestNetworkSettings,
        server: &Server,
    ) -> bool {
        if let Some(status) = incompatible_protocol_status(
            packet.client_network_version,
            &server.plugin_manager.bedrock_versions,
            &server.advanced_config.networking.multiversion,
        ) {
            debug!(
                address = %self.address,
                client_protocol = packet.client_network_version,
                server_protocol = CURRENT_BEDROCK_MC_PROTOCOL,
                "Rejected Bedrock network protocol"
            );
            self.reject_incompatible_protocol(status).await;
            return false;
        }

        let protocol = packet.client_network_version as u32;
        debug!(address = %self.address, protocol, "Accepted Bedrock network protocol");
        self.protocol_version.store(protocol, Ordering::Relaxed);
        self.version
            .store(BedrockMinecraftVersion::from_protocol(protocol));
        self.set_prefixed_compression(protocol >= PREFIXED_COMPRESSION_MIN_PROTOCOL)
            .await;

        let compression = server
            .advanced_config
            .networking
            .bedrock
            .compression
            .info
            .clone();

        self.send_packet(&CNetworkSettings {
            compression_threshold: compression.threshold as u16,
            compression_algorithm: 0,
            client_throttle_enabled: false,
            client_throttle_threshold: 0,
            client_throttle_scalar: 0.0,
        })
        .await;
        self.set_compression(compression).await;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_bedrock_26_65_even_outside_the_multiversion_range() {
        let versions = BedrockVersions::new();
        let older_only = vultrite_config::networking::MultiVersionConfig {
            bedrock_min_protocol: 2193,
            bedrock_max_protocol: 2193,
            ..Default::default()
        };

        assert_eq!(CURRENT_BEDROCK_MC_PROTOCOL, 2225);
        assert!(incompatible_protocol_status(2225, &versions, &older_only).is_none());
        assert!(matches!(
            incompatible_protocol_status(2226, &versions, &older_only),
            Some(CPlayStatus::OutdatedServer)
        ));
    }

    #[test]
    fn bedrock_multiversion_honors_the_future_protocol_setting() {
        let versions = BedrockVersions::new();
        let config = vultrite_config::networking::MultiVersionConfig {
            allow_unknown_future_versions: false,
            ..Default::default()
        };

        assert!(incompatible_protocol_status(2193, &versions, &config).is_none());
        assert!(incompatible_protocol_status(2225, &versions, &config).is_none());
        assert!(matches!(
            incompatible_protocol_status(2250, &versions, &config),
            Some(CPlayStatus::OutdatedServer)
        ));

        versions.register("translator", [2250]);
        assert!(incompatible_protocol_status(2250, &versions, &config).is_none());
    }

    #[test]
    fn accepts_current_and_registered_bedrock_protocols() {
        let versions = BedrockVersions::new();
        let disabled_mv = vultrite_config::networking::MultiVersionConfig {
            enabled: false,
            ..Default::default()
        };
        assert!(matches!(
            incompatible_protocol_status(2224, &versions, &disabled_mv),
            Some(CPlayStatus::OutdatedClient)
        ));
        assert!(incompatible_protocol_status(2225, &versions, &disabled_mv).is_none());
        assert!(matches!(
            incompatible_protocol_status(2226, &versions, &disabled_mv),
            Some(CPlayStatus::OutdatedServer)
        ));

        versions.register("multiversion", [671, 2193]);
        assert!(incompatible_protocol_status(671, &versions, &disabled_mv).is_none());
        assert!(incompatible_protocol_status(2193, &versions, &disabled_mv).is_none());
        assert!(matches!(
            incompatible_protocol_status(-1, &versions, &disabled_mv),
            Some(CPlayStatus::OutdatedClient)
        ));

        // Liberal default MultiVersionConfig admits older & future Bedrock protocols
        let liberal_mv = vultrite_config::networking::MultiVersionConfig::default();
        assert!(incompatible_protocol_status(671, &BedrockVersions::new(), &liberal_mv).is_none());
        assert!(incompatible_protocol_status(2250, &BedrockVersions::new(), &liberal_mv).is_none());
    }
}
