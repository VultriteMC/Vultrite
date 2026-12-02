use serde::{Deserialize, Serialize};

/// Paper-style world optimization, anti-xray, entity throttling, and auto-save settings.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct WorldOptimizationConfig {
    /// Native Anti-Xray obfuscation settings (Paper engine-mode 1 & 2).
    pub anti_xray: AntiXrayConfig,
    /// Entity activation range, dynamic AI throttling, and per-chunk entity caps.
    pub entities: EntityOptimizationConfig,
    /// Periodic asynchronous world and player auto-save settings for 24/7 operation.
    pub autosave: AutoSaveConfig,
}

/// Native Anti-Xray configuration (inspired by Paper's Anti-Xray engine).
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct AntiXrayConfig {
    /// Whether Anti-Xray obfuscation is enabled.
    pub enabled: bool,
    /// Engine mode:
    /// - `1`: Replace hidden blocks completely surrounded by opaque solid blocks
    ///   with stone, deepslate, or netherrack.
    /// - `2`: Also obfuscate hidden solid underground blocks with deterministic
    ///   fake ores from `replacement_blocks` to defeat X-Ray mods and resource packs.
    pub engine_mode: u8,
    /// Minimum Y coordinate (inclusive) where Anti-Xray obfuscation applies.
    pub min_y: i32,
    /// Maximum Y coordinate (inclusive) where Anti-Xray obfuscation applies.
    pub max_y: i32,
    /// List of block IDs (e.g. `"minecraft:diamond_ore"`, `"minecraft:chest"`)
    /// to conceal when completely surrounded by solid opaque blocks.
    pub hidden_blocks: Vec<String>,
    /// List of fake ore block IDs injected into hidden stone/deepslate when
    /// `engine_mode = 2`.
    pub replacement_blocks: Vec<String>,
}

impl Default for AntiXrayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            engine_mode: 1,
            min_y: -64,
            max_y: 64,
            hidden_blocks: vec![
                "minecraft:diamond_ore".to_string(),
                "minecraft:deepslate_diamond_ore".to_string(),
                "minecraft:ancient_debris".to_string(),
                "minecraft:emerald_ore".to_string(),
                "minecraft:deepslate_emerald_ore".to_string(),
                "minecraft:gold_ore".to_string(),
                "minecraft:deepslate_gold_ore".to_string(),
                "minecraft:nether_gold_ore".to_string(),
                "minecraft:iron_ore".to_string(),
                "minecraft:deepslate_iron_ore".to_string(),
                "minecraft:lapis_ore".to_string(),
                "minecraft:deepslate_lapis_ore".to_string(),
                "minecraft:redstone_ore".to_string(),
                "minecraft:deepslate_redstone_ore".to_string(),
                "minecraft:coal_ore".to_string(),
                "minecraft:deepslate_coal_ore".to_string(),
                "minecraft:copper_ore".to_string(),
                "minecraft:deepslate_copper_ore".to_string(),
                "minecraft:nether_quartz_ore".to_string(),
                "minecraft:chest".to_string(),
                "minecraft:spawner".to_string(),
            ],
            replacement_blocks: vec![
                "minecraft:diamond_ore".to_string(),
                "minecraft:gold_ore".to_string(),
                "minecraft:iron_ore".to_string(),
                "minecraft:redstone_ore".to_string(),
                "minecraft:lapis_ore".to_string(),
                "minecraft:coal_ore".to_string(),
                "minecraft:copper_ore".to_string(),
            ],
        }
    }
}

/// Entity activation range (EAR), dynamic AI tick throttling (DAB), and anti-lag limits.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct EntityOptimizationConfig {
    /// Whether entity activation range and per-chunk entity caps are enabled.
    pub enabled: bool,
    /// Activation radius (blocks) for passive mobs/animals.
    pub activation_range_animals: f64,
    /// Activation radius (blocks) for hostile monsters.
    pub activation_range_monsters: f64,
    /// Activation radius (blocks) for miscellaneous entities (items, projectiles, etc.).
    pub activation_range_misc: f64,
    /// Tick interval for entities outside their activation range (e.g. `4` = tick once every 4 ticks).
    pub inactive_tick_interval: u64,
    /// Maximum entities allowed inside a single chunk before non-player spawns are throttled
    /// (prevents mob crammers and entity lag machines). Set to `0` to disable.
    pub max_entities_per_chunk: usize,
}

impl Default for EntityOptimizationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            activation_range_animals: 32.0,
            activation_range_monsters: 32.0,
            activation_range_misc: 16.0,
            inactive_tick_interval: 4,
            max_entities_per_chunk: 64,
        }
    }
}

/// Periodic asynchronous auto-save settings for crash-safe 24/7 operation.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct AutoSaveConfig {
    /// Whether periodic background auto-saving is enabled.
    pub enabled: bool,
    /// Interval in seconds between automatic world and player saves (default: 300s = 5 min).
    pub interval_secs: u64,
    /// Whether to log auto-save completion messages to the server console.
    pub log_saves: bool,
}

impl Default for AutoSaveConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_secs: 300,
            log_saves: true,
        }
    }
}
