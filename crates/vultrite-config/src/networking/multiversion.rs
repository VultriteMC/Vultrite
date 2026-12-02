use serde::{Deserialize, Serialize};

/// Configuration for Vultrite MC's built-in ViaVersion / ViaBackwards-style
/// multi-version protocol compatibility layer.
///
/// Defaults are permissive ("liberal"): clients from 1.7.2 up to current and
/// future protocol versions (e.g. 1.21.11, 26.3, 26.4+) are admitted.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct MultiVersionConfig {
    /// Enable or disable built-in multi-version compatibility.
    /// When disabled, only the server's native protocol version is accepted
    /// (unless a translation plugin explicitly registers additional versions).
    pub enabled: bool,

    /// Minimum accepted Minecraft version (e.g. `"1.7.2"`, `"1.8"`, `"1.20.4"`,
    /// `"1.21.11"`, `"26.3"`, a raw protocol number like `"47"`, or `"any"`).
    /// Default: `"1.7.2"` (liberal).
    pub min_version: String,

    /// Maximum accepted Minecraft version (e.g. `"1.21.11"`, `"26.3"`, `"26.4"`,
    /// a raw protocol number, or `"any"` to allow future versions).
    /// Default: `"any"` (liberal).
    pub max_version: String,

    /// Whether to admit unknown future protocol versions higher than the
    /// server's native protocol (e.g. 26.4+ or snapshots) when `max_version`
    /// allows them.
    pub allow_unknown_future_versions: bool,

    /// ViaBackwards-style item fallback: when an item does not exist on an
    /// older client version, map it to a compatible fallback item and display
    /// its real name as the item's custom display name.
    pub fallback_item_names: bool,

    /// ViaBackwards-style entity fallback: when a mob/entity does not exist on
    /// an older client version, map it to a visually similar fallback entity
    /// with a visible custom nameplate showing its real name above its head.
    pub fallback_entity_names: bool,

    /// ViaBackwards-style block fallback: when a block does not exist on an
    /// older client version, map it to a visually similar classic block.
    pub fallback_blocks: bool,

    /// Enable or disable built-in Bedrock Edition multi-version compatibility.
    /// When enabled, Bedrock clients across older and future protocols are admitted.
    pub bedrock_enabled: bool,

    /// Minimum accepted Bedrock protocol number (`0` = any / liberal).
    pub bedrock_min_protocol: u32,

    /// Maximum accepted Bedrock protocol number (`0` = any / liberal, including future versions).
    pub bedrock_max_protocol: u32,
}

impl Default for MultiVersionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            min_version: "1.7.2".to_string(),
            max_version: "any".to_string(),
            allow_unknown_future_versions: true,
            fallback_item_names: true,
            fallback_entity_names: true,
            fallback_blocks: true,
            bedrock_enabled: true,
            bedrock_min_protocol: 0,
            bedrock_max_protocol: 0,
        }
    }
}
