//! Native Paper-style Anti-Xray engine (engine-mode 1 & 2) for Vultrite.
//!
//! Fully configurable via `vultrite.toml` (`[world_optimization.anti_xray]`):
//! - `enabled`: toggle on/off
//! - `engine_mode`: `1` (hide enclosed ores) or `2` (hide + inject fake ores)
//! - `min_y` / `max_y`: vertical bounds
//! - `hidden_blocks`: customizable list of blocks to conceal
//! - `replacement_blocks`: customizable list of fake ores for mode 2

use rustc_hash::FxHashSet;
use vultrite_config::AntiXrayConfig;
use vultrite_data::{Block, BlockId, BlockStateId};

/// Pre-resolved, zero-allocation-per-block Anti-Xray lookup table compiled once
/// from [`AntiXrayConfig`] before encoding a batch of chunks.
#[derive(Clone, Debug)]
pub struct CompiledAntiXray {
    pub enabled: bool,
    pub engine_mode: u8,
    pub min_y: i32,
    pub max_y: i32,
    pub hidden_ids: FxHashSet<BlockId>,
    pub replacement_states: Vec<BlockStateId>,
}

impl CompiledAntiXray {
    /// Compiles string block names from [`AntiXrayConfig`] into fast `BlockId` / `BlockStateId` sets.
    #[must_use]
    pub fn from_config(config: &AntiXrayConfig) -> Self {
        let mut hidden_ids = FxHashSet::default();
        for name in &config.hidden_blocks {
            let bare = name.strip_prefix("minecraft:").unwrap_or(name.as_str());
            if let Some(block) = Block::from_name(bare) {
                hidden_ids.insert(block.id);
            }
        }

        let mut replacement_states = Vec::with_capacity(config.replacement_blocks.len());
        for name in &config.replacement_blocks {
            let bare = name.strip_prefix("minecraft:").unwrap_or(name.as_str());
            if let Some(block) = Block::from_name(bare) {
                replacement_states.push(block.default_state.id);
            }
        }
        if replacement_states.is_empty() {
            replacement_states.push(Block::DIAMOND_ORE.default_state.id);
            replacement_states.push(Block::GOLD_ORE.default_state.id);
            replacement_states.push(Block::IRON_ORE.default_state.id);
        }

        Self {
            enabled: config.enabled,
            engine_mode: config.engine_mode,
            min_y: config.min_y,
            max_y: config.max_y,
            hidden_ids,
            replacement_states,
        }
    }

    /// Returns `true` if `block_id` is configured in `hidden_blocks`.
    #[must_use]
    pub fn is_hidden(&self, block_id: BlockId) -> bool {
        self.hidden_ids.contains(&block_id)
    }

    /// Returns `true` if `block_id` is an opaque solid block suitable for
    /// concealing adjacent hidden blocks (never air, water, glass, leaves, etc.).
    #[must_use]
    pub fn is_concealing_solid(&self, block_id: BlockId) -> bool {
        block_id == Block::STONE.id
            || block_id == Block::DEEPSLATE.id
            || block_id == Block::GRANITE.id
            || block_id == Block::DIORITE.id
            || block_id == Block::ANDESITE.id
            || block_id == Block::TUFF.id
            || block_id == Block::DIRT.id
            || block_id == Block::GRAVEL.id
            || block_id == Block::NETHERRACK.id
            || block_id == Block::BASALT.id
            || block_id == Block::BLACKSTONE.id
            || block_id == Block::BEDROCK.id
            || self.hidden_ids.contains(&block_id)
    }

    /// Computes the obfuscated block state ID for a single block at `(x, y, z)`
    /// given its 6 direct neighbor block IDs `[+x, -x, +y, -y, +z, -z]`.
    #[must_use]
    pub fn obfuscate_block(
        &self,
        block_id: BlockId,
        y: i32,
        x: i32,
        z: i32,
        neighbors: [BlockId; 6],
    ) -> Option<BlockStateId> {
        if !self.enabled || y < self.min_y || y > self.max_y {
            return None;
        }

        // Only obfuscate blocks completely enclosed by 6 solid concealing blocks.
        if !neighbors.into_iter().all(|n| self.is_concealing_solid(n)) {
            return None;
        }

        if self.is_hidden(block_id) {
            let replacement = if block_id == Block::ANCIENT_DEBRIS.id
                || block_id == Block::NETHER_GOLD_ORE.id
                || block_id == Block::NETHER_QUARTZ_ORE.id
            {
                Block::NETHERRACK.default_state.id
            } else if y < 0 {
                Block::DEEPSLATE.default_state.id
            } else {
                Block::STONE.default_state.id
            };
            return Some(replacement);
        }

        // Engine Mode 2: deterministically inject configured fake ores into hidden stone/deepslate.
        if self.engine_mode >= 2
            && (block_id == Block::STONE.id || block_id == Block::DEEPSLATE.id)
        {
            let hash = (x.wrapping_mul(73_856_093)
                ^ y.wrapping_mul(19_349_663)
                ^ z.wrapping_mul(83_492_791)) as u32;
            if hash.is_multiple_of(5) {
                let idx = (hash as usize / 5) % self.replacement_states.len();
                return Some(self.replacement_states[idx]);
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_1_hides_enclosed_diamond_ore_but_keeps_exposed_ore() {
        let cfg = AntiXrayConfig::default();
        let compiled = CompiledAntiXray::from_config(&cfg);
        let solid = [Block::DEEPSLATE.id; 6];
        let hidden = compiled.obfuscate_block(Block::DEEPSLATE_DIAMOND_ORE.id, -32, 10, 20, solid);
        assert_eq!(hidden, Some(Block::DEEPSLATE.default_state.id));

        let exposed = [
            Block::AIR.id,
            Block::DEEPSLATE.id,
            Block::DEEPSLATE.id,
            Block::DEEPSLATE.id,
            Block::DEEPSLATE.id,
            Block::DEEPSLATE.id,
        ];
        assert_eq!(
            compiled.obfuscate_block(Block::DEEPSLATE_DIAMOND_ORE.id, -32, 10, 20, exposed),
            None
        );
    }

    #[test]
    fn custom_hidden_blocks_and_mode_2_are_configurable() {
        let cfg = AntiXrayConfig {
            enabled: true,
            engine_mode: 2,
            min_y: -64,
            max_y: 64,
            hidden_blocks: vec!["minecraft:obsidian".to_string()],
            replacement_blocks: vec!["minecraft:emerald_ore".to_string()],
        };
        let compiled = CompiledAntiXray::from_config(&cfg);
        let solid = [Block::STONE.id; 6];

        // Custom hidden block is concealed
        assert_eq!(
            compiled.obfuscate_block(Block::OBSIDIAN.id, 10, 1, 1, solid),
            Some(Block::STONE.default_state.id)
        );
        // Mode 2 injects configured replacement_blocks
        let mut fake_emeralds = 0;
        for x in 0..25 {
            if compiled.obfuscate_block(Block::STONE.id, 20, x, 5, solid)
                == Some(Block::EMERALD_ORE.default_state.id)
            {
                fake_emeralds += 1;
            }
        }
        assert!(fake_emeralds > 0);
    }
}
