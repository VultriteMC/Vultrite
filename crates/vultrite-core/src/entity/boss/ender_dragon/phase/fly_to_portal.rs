use super::EnderDragonPhase;
use crate::entity::boss::ender_dragon::EnderDragonEntity;

pub struct FlyToPortalPhase;

impl super::Phase for FlyToPortalPhase {
    fn get_type(&self) -> EnderDragonPhase {
        EnderDragonPhase::FlyToPortal
    }

    fn begin(&self, dragon: &EnderDragonEntity) {
        *dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(dragon.landing_approach_position());
    }

    fn tick(&self, dragon: &EnderDragonEntity) {
        let target = dragon.landing_approach_position();
        let offset = target - dragon.mob_entity.living_entity.entity.pos.load();

        if offset.x.hypot(offset.z) <= 16.0 {
            dragon.set_phase(EnderDragonPhase::LandingApproach);
        }
    }
}
