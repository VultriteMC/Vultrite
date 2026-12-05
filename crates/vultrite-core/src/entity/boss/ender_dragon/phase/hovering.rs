use super::EnderDragonPhase;
use crate::entity::boss::ender_dragon::EnderDragonEntity;

pub struct HoveringPhase;

impl super::Phase for HoveringPhase {
    fn get_type(&self) -> EnderDragonPhase {
        EnderDragonPhase::Hovering
    }

    fn begin(&self, dragon: &EnderDragonEntity) {
        *dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn tick(&self, dragon: &EnderDragonEntity) {
        // Vanilla `DragonHoverPhase` simply locks onto wherever the dragon
        // happened to be when the phase began. It is the default pre-fight
        // phase and never leaves on its own.
        let mut target = dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if target.is_none() {
            *target = Some(dragon.mob_entity.living_entity.entity.pos.load());
        }
    }

    fn is_sitting(&self) -> bool {
        true
    }

    fn get_fly_speed(&self) -> f32 {
        1.0
    }
}
