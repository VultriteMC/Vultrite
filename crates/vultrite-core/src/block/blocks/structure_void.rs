use vultrite_macros::vultrite_block;

use crate::block::BlockBehaviour;

#[vultrite_block("minecraft:structure_void")]
pub struct StructureVoidBlock;

impl BlockBehaviour for StructureVoidBlock {}
