use super::EnderDragonPhase;
use crate::entity::{
    EntityBase,
    boss::ender_dragon::{EnderDragonEntity, Vector3Ext},
};

pub struct SitAttackingPhase;

impl super::Phase for SitAttackingPhase {
    fn get_type(&self) -> EnderDragonPhase {
        EnderDragonPhase::SitAttacking
    }

    fn begin(&self, dragon: &EnderDragonEntity) {
        *dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn tick(&self, dragon: &EnderDragonEntity) {
        let mut timer = dragon
            .sit_attack_timer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *timer += 1;

        if *timer > 40 {
            *timer = 0;
            let should_breathe = rand::random_bool(0.5);
            let should_take_off = *dragon
                .ticks_sitting
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                > 200;
            drop(timer);

            if should_take_off {
                let pos = dragon.get_entity().pos.load();
                if let Some(target) = dragon.find_nearest_player().map(|player| player.position())
                    && (400.0..=22500.0).contains(&pos.distance_squared(target))
                {
                    dragon.start_charge(target);
                } else {
                    dragon.set_phase(EnderDragonPhase::TakingOff);
                }
            } else if should_breathe {
                dragon.set_phase(EnderDragonPhase::SitBreathing);
                *dragon
                    .breathing_timer
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = 0;
            }
        }
    }
}
