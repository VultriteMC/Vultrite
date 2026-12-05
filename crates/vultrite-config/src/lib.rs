//! Configuration management and serialization for the Vultrite Minecraft server.
#![deny(missing_docs)]
#![deny(clippy::unwrap_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use fun::FunConfig;

use logging::LoggingConfig;
use recipe::RecipeConfig;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use vultrite_util::world_seed::Seed;
use vultrite_util::{Difficulty, GameMode, PermissionLvl, random};

use std::path::PathBuf;
use std::{fs, num::NonZero, path::Path};
use tracing::{debug, error, warn};

/// Fun and experimental configuration options.
pub mod fun;
/// Server logging configuration options.
pub mod logging;
/// Networking and protocol configuration options.
pub mod networking;
/// Plugin management configuration options.
pub mod plugins;
/// Recipe system configuration options.
pub mod recipe;

/// Resource pack configuration options.
pub mod resource_pack;

pub use chat::{AntiSpamConfig, ChatConfig};
pub use commands::{CommandOverride, CommandsConfig, DefaultPermission};
pub use networking::auth::AuthenticationConfig;
pub use networking::bedrock::BedrockConfig;
pub use networking::book_size::BookSizeConfig;
pub use networking::compression::CompressionConfig;
pub use networking::java::JavaConfig;
pub use networking::lan_broadcast::LANBroadcastConfig;
pub use networking::management::ManagementServerConfig;
pub use networking::packet_limiter::PacketLimiterConfig;
pub use plugins::{PluginOverride, PluginsConfig};
pub use pvp::PVPConfig;
pub use server_links::ServerLinksConfig;
pub use telemetry::TelemetryConfig;
pub use update_checker::UpdateCheckerConfig;
pub use world_optimization::{
    AntiXrayConfig, AutoSaveConfig, EntityOptimizationConfig, WorldOptimizationConfig,
};

/// Telemetry configuration options.
pub mod telemetry;
/// Update checker configuration options.
pub mod update_checker;
/// World optimization, anti-xray, entity throttling, and auto-save options.
pub mod world_optimization;

mod commands;

mod chat;
/// Chunk loading and saving configuration options.
pub mod chunk;
/// Lighting engine configuration options.
pub mod lighting;
/// Operator permission level configuration options.
pub mod op;

mod advancement;
mod player_data;
mod pvp;
mod server_links;
/// Whitelist configuration options.
pub mod whitelist;
/// World generation and dimension configuration options.
pub mod world;

use advancement::AdvancementConfig;
use networking::NetworkingConfig;
use player_data::PlayerDataConfig;
use resource_pack::ResourcePackConfig;
use world::LevelConfig;

/// Root configuration container for Vultrite server settings.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct VultriteConfig {
    /// Core basic configuration settings.
    #[serde(flatten)]
    pub basic: BasicConfiguration,
    /// Advanced and feature-specific configuration settings.
    #[serde(flatten)]
    pub advanced: AdvancedConfiguration,
    /// Anonymous telemetry configuration settings.
    #[serde(default)]
    pub telemetry: TelemetryConfig,
}

impl VultriteConfig {
    /// Lists missing registered permission nodes in `vultrite.toml` as `"inherit"`.
    /// Existing values and unrelated configuration keys are preserved.
    pub fn sync_permission_catalog(
        config_dir: &Path,
        registry: &vultrite_util::permission::PermissionRegistry,
    ) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind, Write};

        let path = fs::canonicalize(config_dir.join(Self::get_path()))?;
        let original = fs::read_to_string(&path)?;
        let mut config: toml::Value = toml::from_str(&original).map_err(Error::other)?;
        // The normal loader falls back to defaults for invalid on-disk settings.
        // Do not rewrite a file that the server could not load successfully.
        config.clone().try_into::<Self>().map_err(Error::other)?;

        let invalid_table = || Error::new(ErrorKind::InvalidData, "expected a commands table");
        let permissions = config
            .as_table_mut()
            .ok_or_else(invalid_table)?
            .entry("commands")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()))
            .as_table_mut()
            .ok_or_else(invalid_table)?
            .entry("default_permissions")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()))
            .as_table_mut()
            .ok_or_else(invalid_table)?;

        let previous_count = permissions.len();
        for permission in registry.get_permissions() {
            permissions
                .entry(permission.node)
                .or_insert_with(|| toml::Value::String("inherit".to_owned()));
        }
        if permissions.len() == previous_count {
            return Ok(());
        }

        let updated = toml::to_string_pretty(&config).map_err(Error::other)?;
        let mut temporary = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(config_dir))?;
        temporary.as_file().set_permissions(fs::metadata(&path)?.permissions())?;
        temporary.write_all(updated.as_bytes())?;
        temporary.persist(path)?;
        Ok(())
    }
}

impl LoadConfiguration for VultriteConfig {
    fn migrate_toml(value: &mut toml::Value) -> bool {
        NetworkingConfig::migrate_legacy(value)
    }

    fn get_path() -> &'static Path {
        Path::new("vultrite.toml")
    }

    fn post_load(&mut self) {
        self.advanced.networking.sync_unified();
    }

    fn validate(&self) {
        self.basic.validate();
        self.advanced.validate();
        self.telemetry.validate();

        let Some(min_vd) = NonZero::new(2) else {
            return;
        };
        let Some(max_vd) = NonZero::new(64) else {
            return;
        };

        // Validate Java
        assert!(
            self.advanced.networking.java.keep_alive_time > 0,
            "Java Keep alive time must be greater than 0"
        );
        assert!(
            self.advanced.networking.java.view_distance >= min_vd,
            "Java View distance must be at least 2"
        );
        assert!(
            self.advanced.networking.java.view_distance <= max_vd,
            "Java View distance must be less than 64"
        );
        if self.advanced.networking.java.online_mode {
            assert!(
                self.advanced.networking.java.encryption,
                "When online mode is enabled, encryption must be enabled"
            );
        }

        // Validate Bedrock
        assert!(
            self.advanced.networking.bedrock.view_distance >= min_vd,
            "Bedrock View distance must be at least 2"
        );
        assert!(
            self.advanced.networking.bedrock.view_distance <= max_vd,
            "Bedrock View distance must be less than 64"
        );
        if self.basic.allow_chat_reports {
            assert!(
                self.advanced.networking.java.online_mode,
                "When allow_chat_reports is enabled, java.online_mode must be enabled"
            );
        }
    }
}

/// Advanced configuration for optional and feature-specific server settings.
///
/// Allows enabling/disabling features, customizing behaviour, and
/// tweaking performance or experimental options.
///
/// `Important`: The configuration should match vanilla by default.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct AdvancedConfiguration {
    /// Logging-related configuration such as log levels and output behaviour.
    pub logging: LoggingConfig,
    /// Resource pack configuration, including enforcement and pack metadata.
    pub resource_pack: ResourcePackConfig,
    /// World and level-related settings beyond basic configuration.
    pub world: LevelConfig,
    /// Networking-related features such as compression, authentication, and LAN broadcast.
    pub networking: NetworkingConfig,
    /// Command system configuration, including availability and permissions.
    pub commands: CommandsConfig,
    /// Chat-related features such as formatting, filtering, and message behaviour.
    pub chat: ChatConfig,
    /// Player-vs-player rules and mechanics.
    pub pvp: PVPConfig,
    /// Server links configuration exposed to clients.
    pub server_links: ServerLinksConfig,
    /// Persistent player data handling and storage behaviour.
    pub player_data: PlayerDataConfig,
    /// Optional fun and experimental features.
    pub fun: FunConfig,
    /// Recipe-related configuration.
    pub recipe: RecipeConfig,
    /// Plugin-related configuration.
    pub plugins: PluginsConfig,
    /// Advancement configuration
    pub advancement: AdvancementConfig,
    /// Update checker configuration.
    pub update_checker: UpdateCheckerConfig,
    /// Paper-style world optimization, anti-xray, entity throttling, and auto-save settings.
    pub world_optimization: WorldOptimizationConfig,
}

/// Basic configuration for core server settings.
///
/// Covers edition support, world, networking, gameplay rules, and security options.
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct BasicConfiguration {
    /// The seed for the world generation.
    pub seed: Seed,
    /// The default game difficulty.
    pub default_difficulty: Difficulty,
    /// The op level assigned by the /op command.
    pub op_permission_level: PermissionLvl,
    /// Whether the Nether dimension is enabled.
    pub allow_nether: bool,
    /// Whether the End dimension is enabled.
    pub allow_end: bool,
    /// Whether the server is in hardcore mode.
    pub hardcore: bool,
    /// The server's ticks per second.
    pub tps: f32,
    /// The default gamemode for players.
    pub default_gamemode: GameMode,
    /// If the server forces the gamemode on-join.
    pub force_gamemode: bool,
    /// Whether to remove IPs from logs or not.
    pub scrub_ips: bool,
    /// Whether to use a server favicon.
    pub use_favicon: bool,
    /// Path to optional server favicon.
    pub favicon_path: Option<String>,
    /// The default level name
    pub default_level_name: String,
    /// Whether chat messages should be signed or not.
    pub allow_chat_reports: bool,
    /// Whether to enable the whitelist.
    pub white_list: bool,
    /// Whether to enforce the whitelist.
    pub enforce_whitelist: bool,
    /// Whether this server accepts incoming transfers from other servers.
    #[serde(alias = "accepts-transfers", alias = "accepts_transfers")]
    pub accepts_transfers: bool,
    /// Whether players are allowed to fly in Survival mode or float in non-flying vehicles.
    #[serde(alias = "allow-flight", alias = "allow_flight")]
    pub allow_flight: bool,
    /// The radius of the spawn protection area around the world spawn point.
    /// Players without operator privileges cannot break or place blocks within this radius.
    /// Set to 0 to disable spawn protection.
    pub spawn_protection: u32,
    /// Data packs a new world starts with, like vanilla's `initial-enabled-packs`.
    /// Add `minecart_improvements`, `redstone_experiments` or `trade_rebalance` to create an
    /// experimental world. Existing worlds keep the packs in their `level.dat`.
    pub initial_enabled_packs: Vec<String>,
    /// Data packs a new world starts without, like vanilla's `initial-disabled-packs`.
    pub initial_disabled_packs: Vec<String>,
}

impl Default for BasicConfiguration {
    fn default() -> Self {
        Self {
            seed: Seed(random::get_seed()),
            default_difficulty: Difficulty::Normal,
            op_permission_level: PermissionLvl::Four,
            allow_nether: true,
            allow_end: true,
            hardcore: false,
            tps: 20.0,
            default_gamemode: GameMode::Survival,
            force_gamemode: false,
            scrub_ips: true,
            use_favicon: true,
            favicon_path: None,
            default_level_name: "world".to_string(),
            allow_chat_reports: false,
            white_list: false,
            enforce_whitelist: false,
            accepts_transfers: true,
            allow_flight: false,
            spawn_protection: 16,
            initial_enabled_packs: vec!["vanilla".to_string()],
            initial_disabled_packs: Vec::new(),
        }
    }
}

impl BasicConfiguration {
    /// Returns the path to the server's default world folder.
    #[must_use]
    pub fn get_world_path(&self) -> PathBuf {
        PathBuf::from(&self.default_level_name)
    }

    /// Validates basic configuration options.
    pub const fn validate(&self) {}
}

impl AdvancedConfiguration {
    /// Validates advanced configuration options.
    pub const fn validate(&self) {
        //self.resource_pack.validate();
    }
}

/// Trait for loading and validating configuration from a TOML file.
///
/// Provides default implementations for loading, merging with defaults,
/// and writing missing values back to disk. Also requires validation logic.
pub trait LoadConfiguration {
    /// Load configuration from the given directory.
    ///
    /// Creates the directory if it doesn't exist, reads the TOML file,
    /// merges it with defaults, writes missing fields, and validates the result.
    #[must_use]
    // NOTE: Logger may not be ready.
    #[expect(clippy::print_stdout)]
    fn load(config_dir: &Path) -> Self
    where
        Self: Sized + Default + Serialize + DeserializeOwned,
    {
        if !config_dir.exists() {
            debug!("creating new config root folder");
            let _ = fs::create_dir(config_dir);
        }

        let path = config_dir.join(Self::get_path());

        let mut config = if path.exists() {
            let file_content = match fs::read_to_string(&path) {
                Ok(content) => content,
                Err(err) => {
                    error!(
                        "Couldn't read configuration file at {}: {err}",
                        path.display()
                    );
                    return Self::default();
                }
            };

            let parsed_toml_value: toml::Value = match toml::from_str(&file_content) {
                Ok(val) => val,
                Err(err) => {
                    error!(
                        "Couldn't parse TOML at {}. Reason: {err}. Using default config.",
                        path.display()
                    );
                    return Self::default();
                }
            };

            let (merged_config, changed) = Self::merge_with_default_toml(parsed_toml_value);

            if changed {
                let file_name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |f| f.to_string_lossy().into_owned(),
                );
                println!("{file_name} updated automatically with new configuration options.");
                match toml::to_string_pretty(&merged_config) {
                    Ok(toml_str) => {
                        if let Err(err) = fs::write(&path, toml_str) {
                            warn!(
                                "Couldn't write merged config to {}. Reason: {}",
                                path.display(),
                                err
                            );
                        }
                    }
                    Err(err) => {
                        warn!(
                            "Couldn't serialize merged config for {}. Reason: {}",
                            path.display(),
                            err
                        );
                    }
                }
            }

            merged_config
        } else {
            let content = Self::default();
            match toml::to_string(&content) {
                Ok(toml_str) => {
                    if let Err(err) = fs::write(&path, toml_str) {
                        warn!(
                            "Couldn't write default config to {:?}. Reason: {}",
                            path.display(),
                            err
                        );
                    }
                }
                Err(err) => {
                    warn!(
                        "Couldn't serialize default config for {:?}. Reason: {}",
                        path.display(),
                        err
                    );
                }
            }

            content
        };

        config.post_load();
        config.validate();
        config
    }

    /// Merge a parsed TOML value with the default configuration.
    ///
    /// Returns the merged configuration and a flag indicating if any values were filled.
    #[must_use]
    fn merge_with_default_toml(mut parsed_toml: toml::Value) -> (Self, bool)
    where
        Self: Sized + Default + Serialize + DeserializeOwned,
    {
        let migrated = Self::migrate_toml(&mut parsed_toml);
        let default_config = Self::default();

        let Ok(default_toml_value) = toml::Value::try_from(&default_config) else {
            return (default_config, false);
        };

        let (merged_value, changed) = Self::merge_toml_values(default_toml_value, parsed_toml);

        let mut config: Self = match merged_value.try_into() {
            Ok(config) => config,
            Err(err) => {
                error!(
                    "Couldn't apply the values in {}. Reason: {err}. Using default config.",
                    Self::get_path().display()
                );
                // Report nothing as changed. `load` writes the merged config
                // back when something did, which here would replace the file
                // we just failed to make sense of with plain defaults.
                return (Self::default(), false);
            }
        };

        config.post_load();
        (config, changed || migrated)
    }

    /// Merge two TOML values recursively.
    ///
    /// Base is treated as default; overlay overwrites values.
    #[must_use]
    fn merge_toml_values(base: toml::Value, overlay: toml::Value) -> (toml::Value, bool) {
        match (base, overlay) {
            (toml::Value::Table(mut base_table), toml::Value::Table(overlay_table)) => {
                let mut changed = false;

                for key in base_table.keys() {
                    if !overlay_table.contains_key(key) {
                        changed = true;
                        break;
                    }
                }

                for (key, overlay_value) in overlay_table {
                    if let Some(base_value) = base_table.get(&key).cloned() {
                        let (merged_value, value_changed) =
                            Self::merge_toml_values(base_value, overlay_value);
                        base_table.insert(key, merged_value);
                        if value_changed {
                            changed = true;
                        }
                    } else {
                        base_table.insert(key, overlay_value);
                    }
                }
                (toml::Value::Table(base_table), changed)
            }
            (_, overlay) => (overlay, false),
        }
    }

    /// Returns the path to the configuration file relative to the config directory.
    fn get_path() -> &'static Path;

    /// Normalize legacy configuration values before merging defaults.
    fn migrate_toml(_value: &mut toml::Value) -> bool {
        false
    }

    /// Optional hook called immediately after loading/merging, before [`Self::validate`].
    fn post_load(&mut self) {}

    /// Validates the configuration after loading or merging.
    fn validate(&self);
}

#[cfg(test)]
mod tests {
    use toml::from_str;
    use vultrite_util::permission::{Permission, PermissionDefault, PermissionRegistry};

    use super::{BasicConfiguration, LoadConfiguration, VultriteConfig, fs};

    /// Parses as TOML, but `tps` is an `f32` and this gives it a string.
    const BAD_FIELD_TYPE: &str = r#"
default_level_name = "my-precious-world"
hardcore = true
allow_nether = false
tps = "sixty"
"#;

    /// Valid, but leaves nearly every key for the defaults to fill in.
    const MISSING_VALUES: &str = r#"
default_level_name = "my-precious-world"
"#;

    #[test]
    fn permission_catalog_adds_missing_nodes_and_keeps_explicit_rules() {
        let registry = PermissionRegistry::new();
        for node in ["minecraft:command.teleport", "vultrite:command.tps", "example:use"] {
            registry.register_permission_or_panic(Permission::new(node, "", PermissionDefault::Deny));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VultriteConfig::get_path());
        fs::write(&path, r#"
unknown_setting = "preserve me"

[commands.default_permissions]
"minecraft:command.teleport" = true
"vultrite:command.tps" = false
"another-plugin:use" = "inherit"
"#).unwrap();

        VultriteConfig::sync_permission_catalog(dir.path(), &registry).unwrap();
        let updated = fs::read_to_string(&path).unwrap();
        let config: VultriteConfig = from_str(&updated).unwrap();
        let commands = &config.advanced.commands;
        assert_eq!(commands.default_permission("minecraft:command.teleport"), Some(true));
        assert_eq!(commands.default_permission("vultrite:command.tps"), Some(false));
        assert_eq!(commands.default_permission("example:use"), None);
        assert!(updated.contains("\"example:use\" = \"inherit\""));
        assert!(updated.contains("\"another-plugin:use\" = \"inherit\""));
        assert!(updated.contains("unknown_setting = \"preserve me\""));

        VultriteConfig::sync_permission_catalog(dir.path(), &registry).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), updated);
    }

    #[test]
    fn permission_catalog_preserves_invalid_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VultriteConfig::get_path());
        fs::write(&path, BAD_FIELD_TYPE).unwrap();
        assert!(VultriteConfig::sync_permission_catalog(dir.path(), &PermissionRegistry::new()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), BAD_FIELD_TYPE);
    }

    #[test]
    fn accepts_transfers_defaults_to_true() {
        let config: BasicConfiguration = BasicConfiguration::default();
        assert!(config.accepts_transfers);
    }

    #[test]
    fn accepts_transfers_reads_vanilla_aliases() {
        let config: BasicConfiguration = from_str("accepts-transfers = false").unwrap();
        assert!(!config.accepts_transfers);

        let config: BasicConfiguration = from_str("accepts_transfers = false").unwrap();
        assert!(!config.accepts_transfers);
    }

    #[test]
    fn a_field_of_the_wrong_type_does_not_overwrite_the_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(VultriteConfig::get_path());
        fs::write(&path, BAD_FIELD_TYPE).expect("write config");

        let config = VultriteConfig::load(dir.path());

        // Nothing in the file can be trusted, so the server runs on defaults,
        assert_eq!(config.basic.default_level_name, "world");
        // but the file itself is still the one the user wrote.
        assert_eq!(
            fs::read_to_string(&path).expect("read config back"),
            BAD_FIELD_TYPE
        );
    }

    #[test]
    fn missing_values_are_still_filled_in() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(VultriteConfig::get_path());
        fs::write(&path, MISSING_VALUES).expect("write config");

        let config = VultriteConfig::load(dir.path());

        assert_eq!(config.basic.default_level_name, "my-precious-world");

        let on_disk = fs::read_to_string(&path).expect("read config back");
        assert!(on_disk.contains("my-precious-world"), "{on_disk}");
        assert!(on_disk.contains("allow_nether"), "{on_disk}");
        assert!(on_disk.contains("vultrite_proxy"), "{on_disk}");
        assert!(!on_disk.contains("[networking.java]"), "{on_disk}");
        assert!(!on_disk.contains("[networking.bedrock]"), "{on_disk}");
    }

    #[test]
    fn legacy_networking_migrates_without_losing_settings() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(VultriteConfig::get_path());
        fs::write(
            &path,
            r#"
[networking.java]
address = "0.0.0.0:25566"
online_mode = false
max_players = 500
motd = "Legacy server"
[networking.java.compression]
threshold = 1024
[networking.bedrock]
enabled = false
username_prefix = "."
chunk_caching = false
[networking.bedrock.authentication]
connect_timeout = 9000
[networking.bedrock.nethernet]
address = "0.0.0.0:19133"
external_ip = "203.0.113.7"
identity_key = "custom-key.der"
"#,
        )
        .expect("write config");

        for _ in 0..2 {
            let config = VultriteConfig::load(dir.path());
            let network = &config.advanced.networking;
            assert_eq!(network.java.address.port(), 25566);
            assert_eq!(network.bedrock.nethernet.address.port(), 19133);
            assert!(!network.java.online_mode);
            assert!(!network.bedrock.online_mode);
            assert_eq!(network.bedrock.max_players, 500);
            assert_eq!(network.bedrock.motd, "Legacy server");
            assert_eq!(network.java.compression.info.threshold, 1024);
            assert_eq!(network.bedrock.compression.info.threshold, 1024);
            assert!(!network.bedrock.enabled);
            assert!(!network.bedrock.nethernet.enabled);
            assert!(!network.bedrock.chunk_caching);
            assert_eq!(network.bedrock.username_prefix, ".");
            assert_eq!(network.bedrock.authentication.connect_timeout, 9000);
            assert_eq!(
                network.bedrock.nethernet.external_ip.unwrap().to_string(),
                "203.0.113.7"
            );
            assert_eq!(
                network.bedrock.nethernet.identity_key,
                std::path::PathBuf::from("custom-key.der")
            );
            let on_disk = fs::read_to_string(&path).unwrap();
            assert!(!on_disk.contains("[networking.java"), "{on_disk}");
            assert!(!on_disk.contains("[networking.bedrock]"), "{on_disk}");
        }
    }

    #[test]
    fn unified_networking_takes_precedence_over_legacy_settings() {
        let parsed = toml::from_str(
            r#"
[networking]
max_players = 100
[networking.java]
max_players = 200
motd = "Java"
[networking.bedrock]
max_players = 300
motd = "Bedrock"
"#,
        )
        .unwrap();
        let (config, changed) = VultriteConfig::merge_with_default_toml(parsed);
        assert!(changed);
        assert_eq!(config.advanced.networking.java.max_players, 100);
        assert_eq!(config.advanced.networking.bedrock.max_players, 100);
        assert_eq!(config.advanced.networking.bedrock.motd, "Java");
    }

    #[test]
    fn unified_networking_syncs_to_both_java_and_bedrock() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(VultriteConfig::get_path());
        fs::write(
            &path,
            r#"
[networking]
java_address = "0.0.0.0:25566"
bedrock_address = "0.0.0.0:19133"
online_mode = false
max_players = 500
view_distance = 12
simulation_distance = 6
motd = "Unified Vultrite"
"#,
        )
        .expect("write config");

        let config = VultriteConfig::load(dir.path());
        assert!(!config.advanced.networking.java.online_mode);
        assert!(!config.advanced.networking.bedrock.online_mode);
        assert_eq!(config.advanced.networking.java.max_players, 500);
        assert_eq!(config.advanced.networking.bedrock.max_players, 500);
        assert_eq!(config.advanced.networking.java.motd, "Unified Vultrite");
        assert_eq!(config.advanced.networking.bedrock.motd, "Unified Vultrite");
        assert_eq!(
            config.advanced.networking.java.address.to_string(),
            "0.0.0.0:25566"
        );
        assert_eq!(
            config
                .advanced
                .networking
                .bedrock
                .nethernet
                .address
                .to_string(),
            "0.0.0.0:19133"
        );
    }
}
