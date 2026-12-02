use vultrite_macros::vultrite_block;

use crate::block::{BlockBehaviour, PathComputationType};

#[vultrite_block("minecraft:mud")]
pub struct MudBlock;

impl BlockBehaviour for MudBlock {
    fn is_pathfindable(
        &self,
        _state: &vultrite_data::BlockState,
        _computation_type: PathComputationType,
    ) -> bool {
        false
    }
}
