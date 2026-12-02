use vultrite_macros::vultrite_block;

use crate::block::BlockBehaviour;

#[vultrite_block("minecraft:tinted_glass")]
pub struct TintedGlassBlock;

impl BlockBehaviour for TintedGlassBlock {}
