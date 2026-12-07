//! Built-in ViaVersion / ViaBackwards-style multi-version protocol compatibility
//! layer for Vultrite MC.
//!
//! Responsibilities:
//! - Parse configurable `min_version` / `max_version` bounds (supporting version
//!   strings like `"1.7.2"`, `"1.21.11"`, `"26.3"`, `"26.4"`, `"any"`, or raw
//!   protocol numbers).
//! - Admit or reject client handshakes and echo compatible protocol numbers on
//!   server list status pings.
//! - Provide ViaBackwards-style fallback mappings for entities, items, and blocks
//!   that do not exist on older client versions, attaching visible display names
//!   so players can still identify newer mobs and items cleanly.

use vultrite_config::networking::MultiVersionConfig;
use vultrite_data::packet::CURRENT_MC_VERSION;
use vultrite_util::version::JavaMinecraftVersion;

/// Result of mapping an entity type for a specific client protocol version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityFallback {
    /// The Minecraft entity identifier to send to the client (e.g. `"minecraft:blaze"`).
    pub entity_id: &'static str,
    /// Optional custom display name to attach above the fallback entity
    /// (e.g. `Some("Breeze")`) when the original entity does not exist on that client.
    pub custom_name: Option<String>,
    /// Whether the custom nameplate should always be visible above the entity.
    pub custom_name_visible: bool,
}

/// Result of mapping an item type for a specific client protocol version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemFallback {
    /// The Minecraft item identifier to send to the client (e.g. `"minecraft:iron_axe"`).
    pub item_id: &'static str,
    /// Optional custom display name to apply to the fallback item
    /// (e.g. `Some("Mace")`) when the original item does not exist on that client.
    pub custom_name: Option<String>,
}

/// Parses a human-friendly version string or raw protocol integer into a Java
/// protocol number. Returns `None` for `"any"` / `"*"` / empty string (unbounded).
#[must_use]
pub fn parse_version_bound(spec: &str) -> Option<u32> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("any")
        || trimmed == "*"
        || trimmed.eq_ignore_ascii_case("unlimited")
    {
        return None;
    }

    if let Ok(raw) = trimmed.parse::<u32>() {
        return Some(raw);
    }

    let normalized = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    match normalized {
        "1.7" | "1.7.0" | "1.7.1" | "1.7.2" | "1.7.4" | "1.7.5" => Some(4),
        "1.7.6" | "1.7.7" | "1.7.8" | "1.7.9" | "1.7.10" => Some(5),
        "1.8" | "1.8.0" | "1.8.1" | "1.8.8" | "1.8.9" => Some(47),
        "1.9" | "1.9.0" => Some(107),
        "1.9.1" => Some(108),
        "1.9.2" => Some(109),
        "1.9.3" | "1.9.4" => Some(110),
        "1.10" | "1.10.2" => Some(210),
        "1.11" => Some(315),
        "1.11.1" | "1.11.2" => Some(316),
        "1.12" => Some(335),
        "1.12.1" => Some(338),
        "1.12.2" => Some(340),
        "1.13" => Some(393),
        "1.13.1" => Some(401),
        "1.13.2" => Some(404),
        "1.14" => Some(477),
        "1.14.1" => Some(480),
        "1.14.2" => Some(485),
        "1.14.3" => Some(490),
        "1.14.4" => Some(498),
        "1.15" => Some(573),
        "1.15.1" => Some(575),
        "1.15.2" => Some(578),
        "1.16" => Some(735),
        "1.16.1" => Some(736),
        "1.16.2" => Some(751),
        "1.16.3" => Some(753),
        "1.16.4" | "1.16.5" => Some(754),
        "1.17" => Some(755),
        "1.17.1" => Some(756),
        "1.18" | "1.18.1" => Some(757),
        "1.18.2" => Some(758),
        "1.19" => Some(759),
        "1.19.1" | "1.19.2" => Some(760),
        "1.19.3" => Some(761),
        "1.19.4" => Some(762),
        "1.20" | "1.20.1" => Some(763),
        "1.20.2" => Some(764),
        "1.20.3" | "1.20.4" => Some(765),
        "1.20.5" | "1.20.6" => Some(766),
        "1.21" | "1.21.1" => Some(767),
        "1.21.2" | "1.21.3" => Some(768),
        "1.21.4" => Some(769),
        "1.21.5" => Some(770),
        "1.21.6" => Some(771),
        "1.21.7" | "1.21.8" => Some(772),
        "1.21.9" | "1.21.10" => Some(773),
        "1.21.11" => Some(774),
        "26.1" | "26.01" => Some(775),
        "26.2" | "26.02" => Some(776),
        "26.3" | "26.03" => Some(777),
        "26.4" | "26.04" => Some(778),
        _ => None,
    }
}

/// Checks whether a client's raw protocol number is admitted by the configured
/// multi-version policy.
#[must_use]
pub fn admits_protocol(config: &MultiVersionConfig, protocol: u32) -> bool {
    if !config.enabled {
        return false;
    }

    let native_protocol = CURRENT_MC_VERSION.protocol_version() as u32;

    if protocol > native_protocol && !config.allow_unknown_future_versions {
        return false;
    }

    if let Some(min_proto) = parse_version_bound(&config.min_version)
        && protocol < min_proto
    {
        return false;
    }

    if let Some(max_proto) = parse_version_bound(&config.max_version)
        && protocol > max_proto
    {
        return false;
    }

    true
}

/// Checks whether a Bedrock Edition client's protocol number is admitted by
/// the configured multi-version policy.
#[must_use]
pub const fn admits_bedrock_protocol(config: &MultiVersionConfig, protocol: u32) -> bool {
    if !config.enabled || !config.bedrock_enabled {
        return false;
    }
    if protocol > vultrite_world::CURRENT_BEDROCK_MC_PROTOCOL
        && !config.allow_unknown_future_versions
    {
        return false;
    }
    if config.bedrock_min_protocol > 0 && protocol < config.bedrock_min_protocol {
        return false;
    }
    if config.bedrock_max_protocol > 0 && protocol > config.bedrock_max_protocol {
        return false;
    }
    true
}

/// Resolves the effective `JavaMinecraftVersion` to use for wire encoding.
/// Unknown future versions (e.g. 26.4+) fall back to `CURRENT_MC_VERSION`
/// so the server can still communicate with them seamlessly.
#[must_use]
pub const fn effective_wire_version(protocol: u32) -> JavaMinecraftVersion {
    let parsed = JavaMinecraftVersion::from_protocol(protocol);
    match parsed {
        JavaMinecraftVersion::Unknown => CURRENT_MC_VERSION,
        known => known,
    }
}

/// Returns `true` if a client on `client_protocol` needs ViaBackwards-style
/// entity/item/block fallback translation relative to the server's native protocol.
#[must_use]
pub const fn needs_backwards_translation(client_protocol: u32) -> bool {
    client_protocol < CURRENT_MC_VERSION.protocol_version() as u32
}

/// Returns `true` if a client on `client_protocol` is running a newer/future
/// protocol than the server's native protocol (e.g. 26.4+ on a 26.3 server).
#[must_use]
pub const fn is_future_client(client_protocol: u32) -> bool {
    client_protocol > CURRENT_MC_VERSION.protocol_version() as u32
}

/// Formats a namespaced Minecraft ID (e.g. `"minecraft:happy_ghast"`) into a
/// clean human-readable display name (e.g. `"Happy Ghast"`).
#[must_use]
pub fn format_display_name(namespaced_id: &str) -> String {
    let bare = namespaced_id
        .rsplit_once(':')
        .map_or(namespaced_id, |(_, name)| name);
    bare.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                let mut s = first.to_uppercase().to_string();
                s.push_str(chars.as_str());
                s
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Maps a Minecraft entity ID to a ViaBackwards-compatible fallback entity and
/// optional visible nameplate when the client's protocol version predates that mob.
#[must_use]
pub fn map_entity_for_version(
    entity_id: &str,
    client_protocol: u32,
    config: &MultiVersionConfig,
) -> EntityFallback {
    let bare = entity_id
        .strip_prefix("minecraft:")
        .unwrap_or(entity_id);

    // Table of (entity_name, introduced_protocol, fallback_entity_id)
    const ENTITY_FALLBACKS: &[(&str, u32, &str)] = &[
        // 1.21.6+
        ("happy_ghast", 771, "minecraft:ghast"),
        // 1.21.2+
        ("creaking", 768, "minecraft:enderman"),
        // 1.21+
        ("breeze", 767, "minecraft:blaze"),
        ("breeze_wind_charge", 767, "minecraft:snowball"),
        ("bogged", 767, "minecraft:skeleton"),
        ("ominous_item_spawner", 767, "minecraft:armor_stand"),
        // 1.20.5+
        ("armadillo", 766, "minecraft:pig"),
        // 1.20+
        ("sniffer", 763, "minecraft:cow"),
        ("camel", 763, "minecraft:horse"),
        // 1.19+
        ("warden", 759, "minecraft:iron_golem"),
        ("allay", 759, "minecraft:vex"),
        ("frog", 759, "minecraft:rabbit"),
        ("tadpole", 759, "minecraft:silverfish"),
        // 1.17+
        ("axolotl", 755, "minecraft:cod"),
        ("goat", 755, "minecraft:sheep"),
        ("glow_squid", 755, "minecraft:squid"),
        // 1.16+
        ("piglin", 735, "minecraft:zombie_pigman"),
        ("piglin_brute", 751, "minecraft:zombie_pigman"),
        ("hoglin", 735, "minecraft:pig"),
        ("zoglin", 735, "minecraft:pig"),
        ("strider", 735, "minecraft:pig"),
        // 1.15+
        ("bee", 573, "minecraft:bat"),
        // 1.14+
        ("pillager", 477, "minecraft:skeleton"),
        ("ravager", 477, "minecraft:iron_golem"),
        ("fox", 477, "minecraft:wolf"),
        ("panda", 477, "minecraft:polar_bear"),
        ("wandering_trader", 477, "minecraft:villager"),
        ("trader_llama", 477, "minecraft:horse"),
        ("cat", 477, "minecraft:ocelot"),
        // 1.13+
        ("phantom", 393, "minecraft:bat"),
        ("drowned", 393, "minecraft:zombie"),
        ("dolphin", 393, "minecraft:squid"),
        ("turtle", 393, "minecraft:pig"),
        ("cod", 393, "minecraft:silverfish"),
        ("salmon", 393, "minecraft:silverfish"),
        ("pufferfish", 393, "minecraft:slime"),
        ("tropical_fish", 393, "minecraft:silverfish"),
    ];

    for &(name, intro_proto, fallback_id) in ENTITY_FALLBACKS {
        if bare == name && client_protocol < intro_proto {
            let custom_name = if config.fallback_entity_names {
                Some(format_display_name(name))
            } else {
                None
            };
            return EntityFallback {
                entity_id: fallback_id,
                custom_name_visible: custom_name.is_some(),
                custom_name,
            };
        }
    }

    EntityFallback {
        entity_id: "minecraft:same",
        custom_name: None,
        custom_name_visible: false,
    }
}

/// Maps a Minecraft item ID to a ViaBackwards-compatible fallback item and
/// custom display name when the client's protocol version predates that item.
#[must_use]
pub fn map_item_for_version(
    item_id: &str,
    client_protocol: u32,
    config: &MultiVersionConfig,
) -> ItemFallback {
    let bare = item_id.strip_prefix("minecraft:").unwrap_or(item_id);

    // Table of (item_name, introduced_protocol, fallback_item_id)
    const ITEM_FALLBACKS: &[(&str, u32, &str)] = &[
        // 1.21+
        ("mace", 767, "minecraft:iron_axe"),
        ("wind_charge", 767, "minecraft:snowball"),
        ("breeze_rod", 767, "minecraft:blaze_rod"),
        ("heavy_core", 767, "minecraft:iron_block"),
        ("trial_key", 767, "minecraft:tripwire_hook"),
        ("ominous_trial_key", 767, "minecraft:tripwire_hook"),
        ("ominous_bottle", 767, "minecraft:glass_bottle"),
        // 1.21.2+
        ("bundle", 768, "minecraft:leather"),
        ("resin_brick", 769, "minecraft:brick"),
        ("resin_clump", 769, "minecraft:orange_dye"),
        // 1.20.5+
        ("wolf_armor", 766, "minecraft:leather_horse_armor"),
        ("armadillo_scute", 766, "minecraft:flint"),
        // 1.20+
        ("brush", 763, "minecraft:stick"),
        ("torchflower_seeds", 763, "minecraft:wheat_seeds"),
        // 1.19+
        ("echo_shard", 759, "minecraft:prismarine_shard"),
        ("recovery_compass", 759, "minecraft:compass"),
        // 1.17+
        ("spyglass", 755, "minecraft:stick"),
        ("amethyst_shard", 755, "minecraft:quartz"),
        ("copper_ingot", 755, "minecraft:brick"),
        ("raw_iron", 755, "minecraft:iron_ingot"),
        ("raw_gold", 755, "minecraft:gold_ingot"),
        ("raw_copper", 755, "minecraft:brick"),
        // 1.16+
        ("netherite_sword", 735, "minecraft:diamond_sword"),
        ("netherite_pickaxe", 735, "minecraft:diamond_pickaxe"),
        ("netherite_axe", 735, "minecraft:diamond_axe"),
        ("netherite_shovel", 735, "minecraft:diamond_shovel"),
        ("netherite_hoe", 735, "minecraft:diamond_hoe"),
        ("netherite_helmet", 735, "minecraft:diamond_helmet"),
        ("netherite_chestplate", 735, "minecraft:diamond_chestplate"),
        ("netherite_leggings", 735, "minecraft:diamond_leggings"),
        ("netherite_boots", 735, "minecraft:diamond_boots"),
        ("netherite_ingot", 735, "minecraft:iron_ingot"),
        ("netherite_scrap", 735, "minecraft:flint"),
        // 1.14+
        ("crossbow", 477, "minecraft:bow"),
        ("sweet_berries", 477, "minecraft:apple"),
        // 1.13+
        ("trident", 393, "minecraft:diamond_sword"),
        ("kelp", 393, "minecraft:paper"),
        // 1.9+
        ("elytra", 107, "minecraft:leather_chestplate"),
        ("shield", 107, "minecraft:iron_ingot"),
        ("chorus_fruit", 107, "minecraft:apple"),
    ];

    for &(name, intro_proto, fallback_id) in ITEM_FALLBACKS {
        if bare == name && client_protocol < intro_proto {
            let custom_name = if config.fallback_item_names {
                Some(format_display_name(name))
            } else {
                None
            };
            return ItemFallback {
                item_id: fallback_id,
                custom_name,
            };
        }
    }

    ItemFallback {
        item_id: "minecraft:same",
        custom_name: None,
    }
}

/// Maps a newer Minecraft block ID to a visually similar classic block when the
/// client's protocol version predates that block.
#[must_use]
pub fn map_block_for_version(
    block_id: &str,
    client_protocol: u32,
    config: &MultiVersionConfig,
) -> Option<&'static str> {
    if !config.fallback_blocks {
        return None;
    }

    let bare = block_id.strip_prefix("minecraft:").unwrap_or(block_id);

    const BLOCK_FALLBACKS: &[(&str, u32, &str)] = &[
        ("pale_oak_planks", 768, "minecraft:birch_planks"),
        ("pale_oak_log", 768, "minecraft:birch_log"),
        ("creaking_heart", 768, "minecraft:obsidian"),
        ("crafter", 767, "minecraft:dropper"),
        ("trial_spawner", 767, "minecraft:spawner"),
        ("vault", 767, "minecraft:spawner"),
        ("cherry_planks", 763, "minecraft:oak_planks"),
        ("cherry_log", 763, "minecraft:oak_log"),
        ("bamboo_planks", 763, "minecraft:oak_planks"),
        ("sculk", 759, "minecraft:obsidian"),
        ("sculk_sensor", 759, "minecraft:daylight_detector"),
        ("deepslate", 755, "minecraft:stone"),
        ("cobbled_deepslate", 755, "minecraft:cobblestone"),
        ("tuff", 755, "minecraft:andesite"),
        ("copper_block", 755, "minecraft:orange_terracotta"),
        ("amethyst_block", 755, "minecraft:purple_wool"),
        ("calcite", 755, "minecraft:diorite"),
        ("ancient_debris", 735, "minecraft:netherrack"),
        ("blackstone", 735, "minecraft:cobblestone"),
        ("basalt", 735, "minecraft:stone"),
        ("crying_obsidian", 735, "minecraft:obsidian"),
    ];

    for &(name, intro_proto, fallback_id) in BLOCK_FALLBACKS {
        if bare == name && client_protocol < intro_proto {
            return Some(fallback_id);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liberal_default_admits_1_7_through_future_26_4() {
        let cfg = MultiVersionConfig::default();
        assert!(admits_protocol(&cfg, 4)); // 1.7.2
        assert!(admits_protocol(&cfg, 47)); // 1.8.9
        assert!(admits_protocol(&cfg, 340)); // 1.12.2
        assert!(admits_protocol(&cfg, 774)); // 1.21.11
        assert!(admits_protocol(&cfg, 777)); // 26.3
        assert!(admits_protocol(&cfg, 778)); // 26.4 (future)
        assert!(admits_protocol(&cfg, 900)); // future
    }

    #[test]
    fn configurable_min_and_max_bounds_are_enforced() {
        let cfg = MultiVersionConfig {
            enabled: true,
            min_version: "1.20.4".to_string(),
            max_version: "26.4".to_string(),
            allow_unknown_future_versions: true,
            ..Default::default()
        };
        assert!(!admits_protocol(&cfg, 47)); // 1.8 rejected
        assert!(admits_protocol(&cfg, 765)); // 1.20.4 allowed
        assert!(admits_protocol(&cfg, 774)); // 1.21.11 allowed
        assert!(admits_protocol(&cfg, 778)); // 26.4 allowed
        assert!(!admits_protocol(&cfg, 779)); // above max rejected
    }

    #[test]
    fn disabled_multiversion_rejects_all() {
        let cfg = MultiVersionConfig {
            enabled: false,
            ..Default::default()
        };
        assert!(!admits_protocol(&cfg, 774));
    }

    #[test]
    fn viabackwards_entity_fallback_attaches_visible_name() {
        let cfg = MultiVersionConfig::default();
        let mapped = map_entity_for_version("minecraft:breeze", 754, &cfg); // 1.16.5 client
        assert_eq!(mapped.entity_id, "minecraft:blaze");
        assert_eq!(mapped.custom_name.as_deref(), Some("Breeze"));
        assert!(mapped.custom_name_visible);

        // Native/newer client keeps original entity untouched
        let native = map_entity_for_version("minecraft:breeze", 777, &cfg);
        assert_eq!(native.entity_id, "minecraft:same");
        assert_eq!(native.custom_name, None);
    }

    #[test]
    fn viabackwards_item_fallback_attaches_display_name() {
        let cfg = MultiVersionConfig::default();
        let mapped = map_item_for_version("minecraft:mace", 47, &cfg); // 1.8.9 client
        assert_eq!(mapped.item_id, "minecraft:iron_axe");
        assert_eq!(mapped.custom_name.as_deref(), Some("Mace"));
    }

    #[test]
    fn viabackwards_block_fallback_maps_newer_blocks() {
        let cfg = MultiVersionConfig::default();
        assert_eq!(
            map_block_for_version("minecraft:deepslate", 340, &cfg),
            Some("minecraft:stone")
        );
        assert_eq!(map_block_for_version("minecraft:deepslate", 777, &cfg), None);
    }
}
