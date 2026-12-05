use super::EnderDragonPhase;
use crate::entity::{EntityBase, boss::ender_dragon::EnderDragonEntity};
use vultrite_util::math::vector3::Vector3;

pub struct TakingOffPhase;

impl super::Phase for TakingOffPhase {
    fn get_type(&self) -> EnderDragonPhase {
        EnderDragonPhase::TakingOff
    }

    fn begin(&self, dragon: &EnderDragonEntity) {
        *dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn tick(&self, dragon: &EnderDragonEntity) {
        let entity = dragon.get_entity();
        let pos = entity.pos.load();
        let offset = pos - dragon.perch_position();
        if offset.x.hypot(offset.z) > 10.0 {
            dragon.set_phase(EnderDragonPhase::Circling);
            return;
        }

        let mut target = dragon
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if target.is_none() {
            let yaw = f64::from(entity.yaw.load()).to_radians();
            let ahead = Vector3::new(yaw.sin(), 0.0, -yaw.cos()) * 40.0;
            let next = dragon.find_closest_node_to(pos + ahead);
            let nodes = dragon
                .nodes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *target = nodes[next].map(|node| node.as_vec3().add_raw(0.0, 10.0, 0.0));
        }
    }
}
