use management::ManagementServerConfig;
use proxy::ProxyConfig;
use query::QueryConfig;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::num::NonZero;

use crate::{LANBroadcastConfig, add_table_defaults, canonical_setting_name};
use bedrock::BedrockConfig;
use java::JavaConfig;

/// Authentication configuration.
pub mod auth;
/// Bedrock protocol networking configuration.
pub mod bedrock;
/// Packet compression configuration.
pub mod compression;
/// Java protocol networking configuration.
pub mod java;
/// LAN broadcast discovery configuration.
pub mod lan_broadcast;
/// Management server (MSMP) configuration.
pub mod management;
/// Reverse proxy and BungeeCord/Velocity configuration.
pub mod proxy;
/// GS4 Query protocol configuration.
pub mod query;

/// Multi-version protocol compatibility configuration (ViaVersion/ViaBackwards-style).
pub mod multiversion;
pub use multiversion::MultiVersionConfig;

/// Packet limiter configuration.
pub mod packet_limiter;
pub use packet_limiter::PacketLimiterConfig;

/// Book size limit configuration.
pub mod book_size;
pub use book_size::BookSizeConfig;

/// Unified configuration for server networking (shared by both Java Edition and Bedrock Edition).
///
/// Common settings (`online_mode`, `encryption`, `max_players`, `view_distance`,
/// `simulation_distance`, `keep_alive_time`, `motd`) live once under `[networking]`
/// and are automatically propagated to both Java and Bedrock subsystems on load.
#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct NetworkingConfig {
    /// Whether Java Edition clients are accepted.
    pub java_enabled: bool,
    /// Bind address and port for Java Edition clients.
    pub java_address: SocketAddr,
    /// Whether Bedrock Edition clients are accepted.
    pub bedrock_enabled: bool,
    /// Bind address and port for Bedrock Edition (`NetherNet`) clients.
    pub bedrock_address: SocketAddr,
    /// Prefix prepended to Bedrock usernames to prevent collisions with Java names (empty = none).
    pub bedrock_username_prefix: String,
    /// Java online mode and the default for Bedrock when it has no override.
    pub online_mode: bool,
    /// Overrides Xbox Live authentication independently of Java.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bedrock_online_mode: Option<bool>,
    /// Whether packet encryption is enabled.
    pub encryption: bool,
    /// Maximum number of players allowed on the server (`0` disables the limit).
    pub max_players: u32,
    /// Maximum view distance for players (shared across Java and Bedrock).
    pub view_distance: NonZero<u8>,
    /// Maximum simulation distance for players (shared across Java and Bedrock).
    pub simulation_distance: NonZero<u8>,
    /// Time interval in seconds between keep-alive packets.
    #[serde(
        alias = "keep-alive-time",
        alias = "keep_alive_interval",
        alias = "keep-alive-interval"
    )]
    pub keep_alive_time: u64,
    /// Message of the Day displayed in the server list (shared across Java and Bedrock).
    pub motd: String,
    /// Shared packet compression settings.
    pub compression: compression::CompressionConfig,
    /// Shared packet rate limits.
    pub packet_limiter: PacketLimiterConfig,
    /// Java account authentication settings.
    pub authentication: auth::AuthenticationConfig,
    /// Limits for books edited by clients.
    pub book_size: BookSizeConfig,
    /// Xbox Live authentication settings.
    pub bedrock_authentication: bedrock::BedrockAuthenticationConfig,
    /// Replace spaces in Bedrock player names with underscores.
    pub replace_username_spaces: bool,
    /// Enable Bedrock chunk blob caching.
    pub chunk_caching: bool,
    /// Advanced Bedrock transport options; enablement and address use the fields above.
    pub nethernet: bedrock::NetherNetConfig,
    /// Query protocol settings for server status requests.
    pub query: QueryConfig,
    /// Management server (MSMP) configuration.
    pub management: ManagementServerConfig,
    /// Proxy-related networking settings.
    pub proxy: ProxyConfig,
    /// LAN broadcast settings.
    pub lan_broadcast: LANBroadcastConfig,
    /// Multi-version protocol compatibility settings.
    pub multiversion: MultiVersionConfig,
    /// Internal Java Edition runtime settings (populated from unified `[networking]` fields).
    #[serde(skip)]
    pub java: JavaConfig,
    /// Internal Bedrock Edition runtime settings (populated from unified `[networking]` fields).
    #[serde(skip)]
    pub bedrock: BedrockConfig,
}

impl Default for NetworkingConfig {
    fn default() -> Self {
        let java = JavaConfig::default();
        let bedrock = BedrockConfig::default();
        let mut cfg = Self {
            java_enabled: java.enabled,
            java_address: java.address,
            bedrock_enabled: bedrock.enabled,
            bedrock_address: bedrock.nethernet.address,
            bedrock_username_prefix: bedrock.username_prefix.clone(),
            online_mode: java.online_mode,
            bedrock_online_mode: None,
            encryption: java.encryption,
            max_players: java.max_players,
            view_distance: java.view_distance,
            simulation_distance: java.simulation_distance,
            keep_alive_time: java.keep_alive_time,
            motd: java.motd.clone(),
            compression: java.compression.clone(),
            packet_limiter: java.packet_limiter.clone(),
            authentication: java.authentication.clone(),
            book_size: java.book_size.clone(),
            bedrock_authentication: bedrock.authentication.clone(),
            replace_username_spaces: bedrock.replace_username_spaces,
            chunk_caching: bedrock.chunk_caching,
            nethernet: bedrock.nethernet.clone(),
            query: QueryConfig::default(),
            management: ManagementServerConfig::default(),
            proxy: ProxyConfig::default(),
            lan_broadcast: LANBroadcastConfig::default(),
            multiversion: MultiVersionConfig::default(),
            java,
            bedrock,
        };
        cfg.sync_unified();
        cfg
    }
}

impl NetworkingConfig {
    /// Propagates the unified `[networking]` fields into both `self.java` and `self.bedrock`
    /// so every subsystem sees the exact same configuration without duplicated TOML sections.
    pub fn sync_unified(&mut self) {
        self.java.enabled = self.java_enabled;
        self.java.address = self.java_address;
        self.java.online_mode = self.online_mode;
        self.java.encryption = self.encryption;
        self.java.max_players = self.max_players;
        self.java.view_distance = self.view_distance;
        self.java.simulation_distance = self.simulation_distance;
        self.java.keep_alive_time = self.keep_alive_time;
        self.java.motd.clone_from(&self.motd);
        self.java.compression.clone_from(&self.compression);
        self.java.packet_limiter.clone_from(&self.packet_limiter);
        self.java.authentication.clone_from(&self.authentication);
        self.java.book_size.clone_from(&self.book_size);

        self.bedrock.enabled = self.bedrock_enabled;
        self.bedrock.nethernet.clone_from(&self.nethernet);
        self.bedrock.nethernet.enabled = self.bedrock_enabled;
        self.bedrock.nethernet.address = self.bedrock_address;
        self.bedrock
            .username_prefix
            .clone_from(&self.bedrock_username_prefix);
        self.bedrock.online_mode = self.bedrock_online_mode.unwrap_or(self.online_mode);
        self.bedrock.max_players = self.max_players;
        self.bedrock.view_distance = self.view_distance;
        self.bedrock.simulation_distance = self.simulation_distance;
        self.bedrock.motd.clone_from(&self.motd);
        self.bedrock.compression.clone_from(&self.compression);
        self.bedrock.packet_limiter.clone_from(&self.packet_limiter);
        self.bedrock
            .authentication
            .clone_from(&self.bedrock_authentication);
        self.bedrock.replace_username_spaces = self.replace_username_spaces;
        self.bedrock.chunk_caching = self.chunk_caching;
        self.nethernet.enabled = self.bedrock_enabled;
        self.nethernet.address = self.bedrock_address;
    }

    /// Migrate legacy edition tables. Explicit unified values take precedence;
    /// otherwise Java values win for shared settings, followed by Bedrock values.
    pub fn migrate_legacy(value: &mut toml::Value) -> bool {
        let Some(networking) = value
            .get_mut("networking")
            .and_then(toml::Value::as_table_mut)
        else {
            return false;
        };
        let mut changed = false;
        for edition in ["java", "bedrock"] {
            let Some(legacy) = networking.remove(edition) else {
                continue;
            };
            changed = true;
            let toml::Value::Table(legacy) = legacy else {
                continue;
            };
            let mut legacy_settings = toml::Table::new();
            for (key, value) in legacy {
                let target = match (edition, key.as_str()) {
                    ("java", "enabled") => "java_enabled",
                    ("java", "address") => "java_address",
                    ("bedrock", "enabled") => "bedrock_enabled",
                    ("bedrock", "username_prefix") => "bedrock_username_prefix",
                    ("bedrock", "authentication") => "bedrock_authentication",
                    ("bedrock", "nethernet") => {
                        if let Some(address) = value.get("address") {
                            networking
                                .entry("bedrock_address")
                                .or_insert_with(|| address.clone());
                        }
                        "nethernet"
                    }
                    _ => canonical_setting_name(&key),
                };
                legacy_settings.entry(target).or_insert(value);
            }
            add_table_defaults(legacy_settings, networking);
        }
        // Keep transport address/enablement in one place in the generated TOML.
        if let Some(toml::Value::Table(transport)) = networking.get_mut("nethernet") {
            let legacy_transport = [
                ("bedrock_enabled", transport.remove("enabled")),
                ("bedrock_address", transport.remove("address")),
            ];
            for (target, value) in legacy_transport {
                if let Some(value) = value {
                    networking.entry(target).or_insert(value);
                    changed = true;
                }
            }
        }
        changed
    }
}
