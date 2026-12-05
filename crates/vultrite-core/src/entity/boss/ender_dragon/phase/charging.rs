use super::EnderDragonPhase;
use crate::entity::boss::ender_dragon::{EnderDragonEntity, Vector3Ext};
use std::sync::atomic::Ordering;

pub struct ChargingPhase;

impl super::Phase for ChargingPhase {
    fn get_type(&self) -> EnderDragonPhase {
        EnderDragonPhase::Charging
    }

    fn begin(&self, dragon: &EnderDragonEntity) {
        *dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        *dragon
            .charge_recovery
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = 0;
    }

    fn tick(&self, dragon: &EnderDragonEntity) {
        let pos = dragon.mob_entity.living_entity.entity.pos.load();
        let target = *dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(target) = target else {
            // No target was assigned; vanilla aborts back to the holding pattern.
            dragon.set_phase(EnderDragonPhase::Circling);
            return;
        };

        let mut recovery = dragon
            .charge_recovery
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Vanilla waits ten ticks after the charge ends before resuming.
        if *recovery >= 10 {
            drop(recovery);
            dragon.set_phase(EnderDragonPhase::Circling);
            return;
        }

        let collision = dragon
            .mob_entity
            .living_entity
            .entity
            .horizontal_collision
            .load(Ordering::Relaxed)
            || dragon
                .mob_entity
                .living_entity
                .entity
                .vertical_collision
                .load(Ordering::Relaxed);
        if *recovery > 0 || !(100.0..=22500.0).contains(&pos.distance_squared(target)) || collision
        {
            *recovery += 1;
        }
    }

    fn get_fly_speed(&self) -> f32 {
        3.0
    }
}
