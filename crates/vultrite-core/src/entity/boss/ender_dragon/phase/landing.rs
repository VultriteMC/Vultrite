use super::EnderDragonPhase;
use crate::entity::boss::ender_dragon::EnderDragonEntity;

pub struct LandingPhase;

impl super::Phase for LandingPhase {
    fn get_type(&self) -> EnderDragonPhase {
        EnderDragonPhase::Landing
    }

    fn tick(&self, dragon: &EnderDragonEntity) {
        if !dragon.move_to_perch(dragon.perch_position(), 0.3) {
            return;
        }

        dragon.set_phase(EnderDragonPhase::SitAttacking);
        *dragon
            .ticks_sitting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = 0;
        *dragon
            .sit_attack_timer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = 0;
    }
}
