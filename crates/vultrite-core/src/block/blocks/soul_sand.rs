use vultrite_macros::vultrite_block;

use crate::block::{BlockBehaviour, PathComputationType};

#[vultrite_block("minecraft:soul_sand")]
pub struct SoulSandBlock;

impl BlockBehaviour for SoulSandBlock {
    fn is_pathfindable(
        &self,
        _state: &vultrite_data::BlockState,
        _computation_type: PathComputationType,
    ) -> bool {
        false
    }
}
