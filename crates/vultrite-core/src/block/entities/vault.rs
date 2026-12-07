use super::BlockEntity;
use crate::{entity::EntityBase, world::World};
use rustc_hash::FxHashSet;
use std::sync::{Arc, Mutex};
use uuid::Uuid;
use vultrite_data::{
    Block,
    block_properties::{VaultLikeProperties, VaultState},
    sound::{Sound, SoundCategory},
};
use vultrite_nbt::compound::NbtCompound;
use vultrite_util::math::boundingbox::BoundingBox;
use vultrite_util::math::position::BlockPos;
use vultrite_world::world::BlockFlags;

pub struct VaultBlockEntity {
    pub position: BlockPos,
    pub config: Mutex<Option<NbtCompound>>,
    pub server_data: Mutex<Option<NbtCompound>>,
    pub shared_data: Mutex<Option<NbtCompound>>,
    pub rewarded_players: Mutex<FxHashSet<Uuid>>,
}

impl BlockEntity for VaultBlockEntity {
    fn resource_location(&self) -> &'static str {
        Self::ID
    }

    fn get_position(&self) -> BlockPos {
        self.position
    }

    fn tick(&self, world: &Arc<World>) {
        let state_id = world.get_block_state_id(&self.position);
        if Block::from_state_id(state_id).id != Block::VAULT.id {
            return;
        }
        let mut properties = VaultLikeProperties::from_state_id(state_id);
        let (range_key, default_range) = match properties.vault_state {
            VaultState::Inactive => ("activation_range", 4.0),
            VaultState::Active => ("deactivation_range", 4.5),
            VaultState::Unlocking | VaultState::Ejecting => return,
        };
        let range = self
            .config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(|config| config.get_numeric_double(range_key))
            .filter(|range| range.is_finite() && *range >= 0.0)
            .unwrap_or(default_range);
        let center = self.position.to_centered_f64();
        let bounds = BoundingBox::new(center, center).expand_all(range);
        let has_eligible_player = {
            let rewarded = self
                .rewarded_players
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            world.get_players_at_box(&bounds).into_iter().any(|player| {
                let entity = player.get_entity();
                !player.is_spectator()
                    && entity.is_alive()
                    && entity.pos.load().squared_distance_to_vec(&center) <= range * range
                    && !rewarded.contains(&player.gameprofile.id)
            })
        };
        let (next_state, sound) = if has_eligible_player {
            (VaultState::Active, Sound::BlockVaultActivate)
        } else {
            (VaultState::Inactive, Sound::BlockVaultDeactivate)
        };
        if properties.vault_state == next_state {
            return;
        }
        properties.vault_state = next_state;
        if world
            .set_block_state_if(
                &self.position,
                properties.to_state_id(&Block::VAULT),
                BlockFlags::NOTIFY_ALL,
                |current| current == state_id,
            )
            .is_some()
        {
            world.play_sound(sound, SoundCategory::Blocks, &center);
        }
    }

    fn from_nbt(nbt: &vultrite_nbt::compound::NbtCompound, position: BlockPos) -> Self
    where
        Self: Sized,
    {
        Self {
            position,
            config: Mutex::new(nbt.get_compound("config").cloned()),
            server_data: Mutex::new(nbt.get_compound("server_data").cloned()),
            shared_data: Mutex::new(nbt.get_compound("shared_data").cloned()),
            rewarded_players: Mutex::new(FxHashSet::default()),
        }
    }

    fn write_nbt(&self, nbt: &mut NbtCompound) {
        if let Ok(cfg) = self.config.lock()
            && let Some(cfg) = cfg.as_ref()
        {
            nbt.put_compound("config", cfg.clone());
        }
        if let Ok(data) = self.server_data.lock()
            && let Some(data) = data.as_ref()
        {
            nbt.put_compound("server_data", data.clone());
        }
        if let Ok(shared) = self.shared_data.lock()
            && let Some(shared) = shared.as_ref()
        {
            nbt.put_compound("shared_data", shared.clone());
        }
    }

    fn chunk_data_nbt(&self) -> Option<NbtCompound> {
        let mut nbt = NbtCompound::new();
        if let Ok(shared) = self.shared_data.try_lock()
            && let Some(ref shared) = *shared
        {
            nbt.put_compound("shared_data", shared.clone());
        }
        Some(nbt)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl VaultBlockEntity {
    pub const ID: &'static str = "minecraft:vault";

    #[must_use]
    pub fn new(position: BlockPos) -> Self {
        Self {
            position,
            config: Mutex::new(None),
            server_data: Mutex::new(None),
            shared_data: Mutex::new(None),
            rewarded_players: Mutex::new(FxHashSet::default()),
        }
    }

    pub fn has_rewarded(&self, player_id: &Uuid) -> bool {
        self.rewarded_players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(player_id)
    }

    pub fn mark_rewarded(&self, player_id: Uuid) {
        self.rewarded_players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(player_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn vault_activates_and_accepts_the_matching_key() -> Result<(), Box<dyn std::error::Error>>
    {
        use crate::entity::ai::test_support;
        use vultrite_data::{dimension::Dimension, item::Item, item_stack::ItemStack};
        use vultrite_util::{GameMode, Hand};
        use vultrite_world::chunk::ChunkData;

        let folder = tempfile::tempdir()?;
        let server = test_support::server(&folder).await?;
        let world = server.get_world_from_dimension(&Dimension::OVERWORLD);
        let pos = BlockPos::new(8, 64, 8);
        let center = pos.to_centered_f64();
        world
            .level
            .loaded_chunks
            .insert(pos.chunk_position(), ChunkData::empty_sync(0, 0));
        let player = server
            .spawn_simulated_player(
                &world,
                "VaultTester",
                center.add_raw(6.0, 0.0, 0.0),
                GameMode::Survival,
            )
            .await?;

        for (ominous, wrong_key, matching_key) in [
            (false, &Item::OMINOUS_TRIAL_KEY, &Item::TRIAL_KEY),
            (true, &Item::TRIAL_KEY, &Item::OMINOUS_TRIAL_KEY),
        ] {
            let mut properties = VaultLikeProperties::default(&Block::VAULT);
            properties.ominous = ominous;
            properties.vault_state = VaultState::Inactive;
            world.set_block_state(
                &pos,
                properties.to_state_id(&Block::VAULT),
                BlockFlags::NOTIFY_ALL,
            );
            let vault = Arc::new(VaultBlockEntity::new(pos));
            world.add_block_entity(vault.clone());
            let current_state =
                || VaultLikeProperties::from_state_id(world.get_block_state_id(&pos)).vault_state;

            player.teleport_to(center.add_raw(4.25, 0.0, 0.0))?;
            vault.tick(&world);
            assert_eq!(current_state(), VaultState::Inactive);
            player.teleport_to(center.add_raw(2.0, 0.0, 0.0))?;
            vault.tick(&world);
            assert_eq!(current_state(), VaultState::Active);
            player.teleport_to(center.add_raw(4.25, 0.0, 0.0))?;
            vault.tick(&world);
            assert_eq!(current_state(), VaultState::Active);
            player.teleport_to(center.add_raw(2.0, 0.0, 0.0))?;

            player.set_held_item(Hand::Right, ItemStack::new(1, wrong_key))?;
            player.use_block(&pos, Hand::Right)?;
            assert_eq!(player.held_item(Hand::Right).item_count, 1);
            player.set_held_item(Hand::Right, ItemStack::new(1, matching_key))?;
            player.use_block(&pos, Hand::Right)?;
            assert!(player.held_item(Hand::Right).is_empty());

            vault.tick(&world);
            assert_eq!(current_state(), VaultState::Inactive);
        }

        player.disconnect().await?;
        server.shutdown().await;
        Ok(())
    }
}
