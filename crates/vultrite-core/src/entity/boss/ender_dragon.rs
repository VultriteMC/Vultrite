use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use vultrite_data::damage::DamageType;
use vultrite_data::entity::EntityType;
use vultrite_data::tag::{self, Taggable};
use vultrite_data::{Block, BlockStateId};
use vultrite_protocol::codec::var_int::VarInt;
use vultrite_util::math::boundingbox::EntityDimensions;
use vultrite_util::math::position::BlockPos;
use vultrite_util::math::vector3::Vector3;
use vultrite_util::math::wrap_degrees;
use vultrite_world::{chunk::ChunkHeightmapType, world::BlockFlags};

use crate::entity::{
    Entity, EntityBase,
    living::LivingEntity,
    mob::{Mob, MobEntity},
    player::Player,
};

pub mod flight_history;
pub mod phase;

use flight_history::DragonFlightHistory;
use phase::{EnderDragonPhase, PhaseManager};

pub const NODE_COUNT: usize = 24;
pub const NODE_Y: i32 = 105;
pub const NODE_REACH_SQ: f64 = 64.0;
pub const DEATH_TIMER_MAX: i32 = 200;
const GROWL_COOLDOWN_BASE: i32 = 200;
pub const FLY_ACCEL: f64 = 0.1;
pub const FLY_SPEED: f64 = 0.6;
const ARENA_RADIUS: f64 = 192.0;
const PART_SIZES: [(f32, f32); 8] = [
    (1.0, 1.0),
    (3.0, 3.0),
    (5.0, 3.0),
    (2.0, 2.0),
    (2.0, 2.0),
    (2.0, 2.0),
    (4.0, 2.0),
    (4.0, 2.0),
];
pub(crate) const PART_COUNT: usize = PART_SIZES.len();

const NODE_ADJACENCY: [u32; NODE_COUNT] = [
    6146, 8197, 8202, 16404, 32808, 32848, 65696, 131392, 131712, 263424, 526848, 525313, 1581057,
    3166214, 2138120, 6373424, 4358208, 12910976, 9044480, 9706496, 15216640, 13688832, 11763712,
    8257536,
];

#[derive(Clone, Copy, Default, Debug)]
pub struct DragonNode {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl DragonNode {
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    #[must_use]
    pub fn dist_sq(&self, other: &Self) -> f64 {
        let (dx, dy, dz) = (self.x - other.x, self.y - other.y, self.z - other.z);
        dx * dx + dy * dy + dz * dz
    }

    #[inline]
    #[must_use]
    pub fn dist_sq_vec(&self, v: Vector3<f64>) -> f64 {
        let (dx, dy, dz) = (self.x - v.x, self.y - v.y, self.z - v.z);
        dx * dx + dy * dy + dz * dz
    }

    #[inline]
    #[must_use]
    pub const fn as_vec3(&self) -> Vector3<f64> {
        Vector3::new(self.x, self.y, self.z)
    }
}

#[derive(PartialEq, Clone, Copy)]
struct OrderedFloat(f64);

impl Eq for OrderedFloat {}

impl PartialOrd for OrderedFloat {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedFloat {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

#[must_use]
pub fn find_path(
    nodes: &[Option<DragonNode>; NODE_COUNT],
    from: usize,
    to: usize,
    final_node: Option<DragonNode>,
) -> Vec<usize> {
    if from == to && final_node.is_none() {
        return vec![];
    }

    let mut g = [f64::MAX; NODE_COUNT];
    let mut came_from = [NODE_COUNT; NODE_COUNT];
    let mut closed = [false; NODE_COUNT];
    let mut open: std::collections::BinaryHeap<(OrderedFloat, usize)> =
        std::collections::BinaryHeap::new();

    let h = |n: usize| -> f64 {
        if let Some(target) = final_node
            && let Some(node) = nodes[n]
        {
            return node.dist_sq(&target).sqrt();
        }
        match (nodes[n], nodes[to]) {
            (Some(a), Some(b)) => a.dist_sq(&b).sqrt(),
            _ => 0.0,
        }
    };

    g[from] = 0.0;
    open.push((OrderedFloat(-h(from)), from));

    // Vanilla falls back to the reachable node closest to the destination when
    // the full path cannot be completed.
    let mut closest = from;
    let mut reached = false;
    while let Some((_, cur)) = open.pop() {
        if closed[cur] {
            continue;
        }
        if cur == to {
            reached = true;
            break;
        }
        if let (Some(current), Some(target)) = (nodes[cur], nodes[to])
            && let Some(best) = nodes[closest]
            && current.dist_sq(&target) < best.dist_sq(&target)
        {
            closest = cur;
        }
        closed[cur] = true;

        let adj = NODE_ADJACENCY[cur];
        for nbr in 0..NODE_COUNT {
            if (adj >> nbr) & 1 == 0 || closed[nbr] {
                continue;
            }
            let (Some(cn), Some(nn)) = (nodes[cur], nodes[nbr]) else {
                continue;
            };
            let ng = g[cur] + cn.dist_sq(&nn).sqrt();
            if ng < g[nbr] {
                g[nbr] = ng;
                came_from[nbr] = cur;
                open.push((OrderedFloat(-(ng + h(nbr))), nbr));
            }
        }
    }

    let end = if reached { to } else { closest };
    if end == from && final_node.is_none() {
        return Vec::new();
    }

    let mut path = Vec::new();
    let mut cur = end;
    while cur != NODE_COUNT {
        path.push(cur);
        cur = came_from[cur];
    }
    path.reverse();
    if path.first() == Some(&from) {
        path.remove(0);
    }
    path
}

pub struct EnderDragonPart {
    pub entity: Entity,
    pub dragon_uuid: uuid::Uuid,
    full_damage: bool,
}

impl EntityBase for EnderDragonPart {
    fn get_entity(&self) -> &Entity {
        &self.entity
    }

    fn damage_with_context(
        &self,
        _caller: &dyn EntityBase,
        amount: f32,
        damage_type: DamageType,
        position: Option<Vector3<f64>>,
        source: Option<&dyn EntityBase>,
        cause: Option<&dyn EntityBase>,
    ) -> bool {
        let Some(owner) = self
            .entity
            .world
            .load()
            .get_entity_by_uuid(self.dragon_uuid)
        else {
            return false;
        };
        let Some(dragon) = owner.cast_any().downcast_ref::<EnderDragonEntity>() else {
            return false;
        };
        let phase = *dragon
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if owner.get_entity().is_removed() || phase == EnderDragonPhase::Dying {
            return false;
        }
        // Vanilla `AbstractDragonSittingPhase.onHurt` ignites and rejects arrows.
        if phase.is_sitting()
            && let Some(direct) = source
            && crate::entity::projectile::abstract_arrow::is_abstract_arrow(
                direct.get_entity().entity_type,
            )
        {
            direct.set_on_fire_for(1.0);
            return false;
        }
        // Vanilla only lets players and damage tagged as always hurting the
        // dragon interact with the hitboxes at all.
        if !cause.or(source).is_some_and(|e| e.get_player().is_some())
            && !damage_type.has_tag(&tag::DamageType::MINECRAFT_ALWAYS_HURTS_ENDER_DRAGONS)
        {
            return false;
        }
        // The head and neck retain full damage.
        let damage = if self.full_damage {
            amount
        } else {
            amount / 4.0 + amount.min(1.0)
        };
        if damage < 0.01 {
            return false;
        }
        owner.damage_with_context(owner.as_ref(), damage, damage_type, position, source, cause)
    }

    fn cast_any(&self) -> &dyn std::any::Any {
        self
    }

    fn get_living_entity(&self) -> Option<&LivingEntity> {
        None
    }
    fn can_hit(&self) -> bool {
        true
    }
}

pub struct EnderDragonEntity {
    pub mob_entity: MobEntity,
    pub parts: Vec<Arc<EnderDragonPart>>,

    pub flight_history: Mutex<DragonFlightHistory>,
    pub flap_time: Mutex<f32>,
    pub o_flap_time: Mutex<f32>,

    pub in_wall: Mutex<bool>,
    pub dragon_death_time: Mutex<i32>,
    pub sitting_damage_received: Mutex<f32>,

    pub nodes_initialized: Mutex<bool>,

    pub fight_origin: Mutex<BlockPos>,

    pub phase_manager: PhaseManager,
    pub phase: Mutex<EnderDragonPhase>,
    pub growl_time: Mutex<i32>,
    pub yaw_rot_accel: Mutex<f32>,
    pub holding_pattern_clockwise: Mutex<bool>,
    pub target_location: Mutex<Option<Vector3<f64>>>,
    pub fireball_charge: Mutex<i32>,
    pub charge_recovery: Mutex<i32>,

    pub nodes: Mutex<[Option<DragonNode>; NODE_COUNT]>,
    pub path: Mutex<Vec<usize>>,
    pub target_node: Mutex<usize>,

    pub strafe_target: Mutex<Option<Vector3<f64>>>,
    pub target_player: Mutex<Option<uuid::Uuid>>,
    pub ticks_sitting: Mutex<i32>,
    pub sit_attack_timer: Mutex<i32>,
    pub breathing_timer: Mutex<i32>,
}

impl EnderDragonEntity {
    pub fn new(entity: Entity) -> Arc<Self> {
        entity.set_synced_data(
            vultrite_data::tracked_data::ender_dragon::DATA_PHASE,
            VarInt(EnderDragonPhase::Circling.client_id()),
        );
        entity.no_physics.store(true, Ordering::Relaxed);
        let base_id = entity.entity_id;
        let dragon_uuid = entity.entity_uuid;
        let world = entity.world.load();

        let mut parts = Vec::new();
        for (i, (width, height)) in PART_SIZES.into_iter().enumerate() {
            let part_entity = Entity::from_uuid_with_id(
                base_id + i as i32 + 1,
                uuid::Uuid::new_v4(),
                world.clone(),
                entity.pos.load(),
                &EntityType::ENDER_DRAGON,
            );
            let dimensions = EntityDimensions::new(width, height, height / 2.0);
            part_entity.entity_dimension.store(dimensions);
            part_entity.bounding_box.store(Entity::make_bounding_box(
                part_entity.entity_type,
                part_entity.pos.load(),
                &dimensions,
            ));
            parts.push(Arc::new(EnderDragonPart {
                entity: part_entity,
                dragon_uuid,
                full_damage: i == 0,
            }));
        }

        let dragon = Arc::new(Self {
            mob_entity: MobEntity::new(entity),
            parts,
            flight_history: Mutex::new(DragonFlightHistory::default()),
            flap_time: Mutex::new(0.0),
            o_flap_time: Mutex::new(0.0),
            in_wall: Mutex::new(false),
            dragon_death_time: Mutex::new(0),
            sitting_damage_received: Mutex::new(0.0),
            nodes_initialized: Mutex::new(false),
            fight_origin: Mutex::new(BlockPos::new(0, 128, 0)),
            phase_manager: PhaseManager::new(),
            phase: Mutex::new(EnderDragonPhase::Circling),
            growl_time: Mutex::new(GROWL_COOLDOWN_BASE),
            yaw_rot_accel: Mutex::new(0.0),
            holding_pattern_clockwise: Mutex::new(true),
            target_location: Mutex::new(None),
            fireball_charge: Mutex::new(0),
            charge_recovery: Mutex::new(0),
            nodes: Mutex::new([None; NODE_COUNT]),
            path: Mutex::new(Vec::new()),
            target_node: Mutex::new(0),
            strafe_target: Mutex::new(None),
            target_player: Mutex::new(None),
            ticks_sitting: Mutex::new(0),
            sit_attack_timer: Mutex::new(0),
            breathing_timer: Mutex::new(0),
        });
        let pos = dragon.get_entity().pos.load();
        dragon
            .flight_history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record(pos.y, dragon.get_entity().yaw.load());
        dragon.tick_parts();
        dragon
    }

    pub fn set_fight_origin(&self, pos: BlockPos) {
        if let (Ok(mut initialized), Ok(mut origin)) = (
            self.nodes_initialized.try_lock(),
            self.fight_origin.try_lock(),
        ) && *origin != pos
        {
            *origin = pos;
            *initialized = false;
        }
    }

    fn perch_position(&self) -> Vector3<f64> {
        self.fight_origin
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .to_f64()
            .add_raw(
                0.0,
                f64::from(crate::world::end_podium::PODIUM_PILLAR_HEIGHT),
                0.0,
            )
    }

    fn landing_approach_position(&self) -> Vector3<f64> {
        self.perch_position().add_raw(0.0, 6.0, 0.0)
    }

    // Use controlled movement close to the podium, where forward thrust can
    // make the dragon circle the target instead of lining up for descent.
    fn move_to_perch(&self, target: Vector3<f64>, max_speed: f64) -> bool {
        let entity = &self.mob_entity.living_entity.entity;
        let offset = target - entity.pos.load();
        let distance_squared = offset.length_squared();
        if distance_squared <= 0.01 {
            entity.set_pos(target);
            entity.velocity.store(Vector3::new(0.0, 0.0, 0.0));
            return true;
        }
        let speed = (distance_squared.sqrt() * 0.25).min(max_speed);
        entity.velocity.store(offset.normalize() * speed);
        false
    }

    pub fn set_phase(&self, phase_type: EnderDragonPhase) {
        let mut phase_lock = self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *phase_lock == phase_type {
            return;
        }

        let old_phase = self.phase_manager.get_phase(*phase_lock);
        old_phase.end(self);

        *phase_lock = phase_type;

        let new_phase = self.phase_manager.get_phase(phase_type);
        new_phase.begin(self);
        self.mob_entity.living_entity.entity.set_synced_data(
            vultrite_data::tracked_data::ender_dragon::DATA_PHASE,
            VarInt(phase_type.client_id()),
        );
    }

    fn start_charge(&self, target: Vector3<f64>) {
        self.set_phase(EnderDragonPhase::Charging);
        *self
            .target_location
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(target);
    }

    fn ensure_nodes_initialized(&self) {
        let mut initialized = self
            .nodes_initialized
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *initialized {
            return;
        }

        let world = self.mob_entity.living_entity.entity.world.load();
        let fight_origin = self
            .fight_origin
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let mut nodes = self
            .nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for i in 0..NODE_COUNT {
            let mut y_adjustment = 5;
            let node_x;
            let node_z;

            if i < 12 {
                node_x = fight_origin.0.x
                    + (60.0 * ((i as f32) * std::f32::consts::TAU / 12.0).cos()) as i32;
                node_z = fight_origin.0.z
                    + (60.0 * ((i as f32) * std::f32::consts::TAU / 12.0).sin()) as i32;
            } else if i < 20 {
                let multiplier = i - 12;
                node_x = fight_origin.0.x
                    + (40.0 * ((multiplier as f32) * std::f32::consts::TAU / 8.0).cos()) as i32;
                node_z = fight_origin.0.z
                    + (40.0 * ((multiplier as f32) * std::f32::consts::TAU / 8.0).sin()) as i32;
                y_adjustment += 10;
            } else {
                let multiplier = i - 20;
                node_x = fight_origin.0.x
                    + (20.0 * ((multiplier as f32) * std::f32::consts::TAU / 4.0).cos()) as i32;
                node_z = fight_origin.0.z
                    + (20.0 * ((multiplier as f32) * std::f32::consts::TAU / 4.0).sin()) as i32;
            }

            let height =
                world.get_heightmap_height(ChunkHeightmapType::MotionBlocking, node_x, node_z);
            let node_y = 73.max(height + y_adjustment);
            nodes[i] = Some(DragonNode::new(node_x as f64, node_y as f64, node_z as f64));
        }

        let pos = self.mob_entity.living_entity.entity.pos.load();
        let nearest = Self::nearest_node_in(&nodes, pos);
        let dest = Self::random_node_idx();
        let new_path = find_path(&nodes, nearest, dest, None);
        drop(nodes);

        *self
            .target_node
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = dest;
        *self
            .path
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = new_path;
        *initialized = true;
    }

    pub fn find_closest_node(&self) -> usize {
        let pos = self.mob_entity.living_entity.entity.pos.load();
        self.find_closest_node_to(pos)
    }

    pub fn find_closest_node_to(&self, pos: Vector3<f64>) -> usize {
        self.ensure_nodes_initialized();
        let nodes = self
            .nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::nearest_node_in(&nodes, pos)
    }

    fn nearest_node_in(nodes: &[Option<DragonNode>; NODE_COUNT], pos: Vector3<f64>) -> usize {
        nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| n.map(|n| (i, n.dist_sq_vec(pos))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(i, _)| i)
    }

    fn random_node_idx() -> usize {
        rand::random_range(0..NODE_COUNT)
    }

    #[inline]
    #[must_use]
    pub fn yaw_toward(from: Vector3<f64>, to: Vector3<f64>) -> f32 {
        (-(to.z - from.z)).atan2(to.x - from.x).to_degrees() as f32 - 90.0
    }

    pub fn move_relative(&self, speed: f32, relative_movement: Vector3<f64>) {
        let yaw = self.mob_entity.living_entity.entity.yaw.load();
        let movement = Self::get_relative_movement(relative_movement, speed, yaw);
        let entity = &self.mob_entity.living_entity.entity;
        let vel = entity.velocity.load();
        entity.velocity.store(vel + movement);
    }

    fn get_relative_movement(
        relative_movement: Vector3<f64>,
        speed: f32,
        yaw: f32,
    ) -> Vector3<f64> {
        let dist = relative_movement.length_squared();
        if dist < 1.0E-7 {
            return Vector3::new(0.0, 0.0, 0.0);
        }
        let vec = if dist > 1.0 {
            relative_movement.normalize()
        } else {
            relative_movement
        } * (speed as f64);
        let sin = (yaw * (std::f32::consts::PI / 180.0)).sin() as f64;
        let cos = (yaw * (std::f32::consts::PI / 180.0)).cos() as f64;
        Vector3::new(vec.x * cos - vec.z * sin, vec.y, vec.z * cos + vec.x * sin)
    }

    pub fn steer_toward(
        &self,
        pos: Vector3<f64>,
        target: Vector3<f64>,
        fly_speed: f32,
        turn_speed: f32,
    ) {
        let xdd = target.x - pos.x;
        let mut ydd = target.y - pos.y;
        let zdd = target.z - pos.z;
        let dist_sq = xdd * xdd + ydd * ydd + zdd * zdd;

        let horizontal_dist = xdd.hypot(zdd);
        if horizontal_dist > 0.0 {
            ydd = (ydd / horizontal_dist).clamp(-(fly_speed as f64), fly_speed as f64);
        }

        let entity = &self.mob_entity.living_entity.entity;
        let mut vel = entity.velocity.load();
        vel.y += ydd * 0.01;
        entity.velocity.store(vel);

        let yaw = entity.yaw.load();
        let aim_diff = target - pos;
        let aim = if aim_diff.length_squared() > 1e-6 {
            aim_diff.normalize()
        } else {
            Vector3::new(0.0, 0.0, 0.0)
        };

        let dir_vec = Vector3::new(
            (yaw * (std::f32::consts::PI / 180.0)).sin() as f64,
            vel.y,
            -(yaw * (std::f32::consts::PI / 180.0)).cos() as f64,
        );
        let dir = if dir_vec.length_squared() > 1e-6 {
            dir_vec.normalize()
        } else {
            Vector3::new(0.0, 0.0, 0.0)
        };

        let dot = (dir.dot(&aim) as f32 + 0.5).max(0.0) / 1.5;
        if xdd.abs() > 1.0E-5 || zdd.abs() > 1.0E-5 {
            let mut y_rot_d =
                (180.0 - (xdd.atan2(zdd).to_degrees() as f32) - yaw).rem_euclid(360.0);
            if y_rot_d > 180.0 {
                y_rot_d -= 360.0;
            }
            y_rot_d = y_rot_d.clamp(-50.0, 50.0);

            let mut y_rot_a = self
                .yaw_rot_accel
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *y_rot_a *= 0.8;
            *y_rot_a += y_rot_d * turn_speed;
            entity.yaw.store(yaw + *y_rot_a * 0.1);
        }

        let span = (2.0 / (dist_sq + 1.0)) as f32;
        self.move_relative(
            0.06 * (dot * span + (1.0 - span)),
            Vector3::new(0.0, 0.0, -1.0),
        );

        let actual_vel = entity.velocity.load();
        let in_wall = *self
            .in_wall
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        entity.move_entity(self, actual_vel * if in_wall { 0.8 } else { 1.0 });
        let actual_dir = if actual_vel.length_squared() > 1e-6 {
            actual_vel.normalize()
        } else {
            Vector3::new(0.0, 0.0, 0.0)
        };
        let slide = 0.8 + 0.15 * (actual_dir.dot(&dir) + 1.0) / 2.0;
        entity.velocity.store(Vector3::new(
            actual_vel.x * slide,
            actual_vel.y * 0.91,
            actual_vel.z * slide,
        ));
    }

    fn update_flap_time(&self) {
        let sitting = self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_sitting();
        let in_wall = *self
            .in_wall
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut flap = self
            .flap_time
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut o_flap = self
            .o_flap_time
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        *o_flap = *flap;
        // Vanilla `EnderDragon.aiStep`: faster flapping at low horizontal speed,
        // scaled by the vertical velocity.
        let velocity = self.mob_entity.living_entity.entity.velocity.load();
        let horizontal = velocity.x.hypot(velocity.z) as f32;
        let mut flap_speed = 0.2 / (horizontal * 10.0 + 1.0);
        flap_speed *= 2.0f32.powf(velocity.y as f32);

        *flap += if sitting {
            0.1
        } else if in_wall {
            flap_speed * 0.5
        } else {
            flap_speed
        };
        if *flap > std::f32::consts::TAU {
            *flap -= std::f32::consts::TAU;
        }
    }

    fn tick_growl(&self) {
        if self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_sitting()
        {
            return;
        }
        let mut t = self
            .growl_time
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *t > 0 {
            *t -= 1;
        } else {
            *t = GROWL_COOLDOWN_BASE + rand::random_range(0..100);
        }
    }

    fn find_nearest_player(&self) -> Option<Arc<Player>> {
        let world = self.mob_entity.living_entity.entity.world.load();
        let pos = self.mob_entity.living_entity.entity.pos.load();
        world
            .players
            .load()
            .iter()
            .filter(|p| {
                let p_pos = p.living_entity.entity.pos.load();
                !p.is_creative()
                    && !p.is_spectator()
                    && !p.living_entity.is_dead_or_dying()
                    && p_pos.distance_squared(pos) < ARENA_RADIUS * ARENA_RADIUS
            })
            .min_by(|a, b| {
                let a_pos = a.living_entity.entity.pos.load();
                let b_pos = b.living_entity.entity.pos.load();
                a_pos
                    .distance_squared(pos)
                    .total_cmp(&b_pos.distance_squared(pos))
            })
            .cloned()
    }

    fn handle_player_collisions(&self) {
        let world = self.mob_entity.living_entity.entity.world.load();

        if self.mob_entity.living_entity.was_hurt_recently() {
            return;
        }
        let dragon_bbox = self.parts[2].entity.bounding_box.load();
        let xm = f64::midpoint(dragon_bbox.min.x, dragon_bbox.max.x);
        let zm = f64::midpoint(dragon_bbox.min.z, dragon_bbox.max.z);

        for player in world.players.load().iter() {
            if player.is_creative() || player.is_spectator() {
                continue;
            }
            let bounds = player.get_entity().bounding_box.load();
            if self.parts[6..].iter().any(|wing| {
                wing.entity
                    .bounding_box
                    .load()
                    .expand(4.0, 2.0, 4.0)
                    .shift(Vector3::new(0.0, -2.0, 0.0))
                    .intersects(&bounds)
            }) {
                let player_pos = player.get_entity().pos.load();
                let xd = player_pos.x - xm;
                let zd = player_pos.z - zm;
                let dd = (xd * xd + zd * zd).max(0.1);

                let impulse = Vector3::new(4.0 * xd / dd, 0.2, 4.0 * zd / dd);
                let player_entity = player.get_entity();
                if let Some(impulse) = player_entity.fire_knockback_events(
                    impulse.horizontal_length(),
                    impulse,
                    Some(self.get_entity()),
                ) {
                    player_entity.add_velocity(impulse);
                    player_entity.send_velocity();
                }

                player.damage_with_context(
                    player.as_ref(),
                    5.0,
                    DamageType::MOB_ATTACK,
                    None,
                    Some(self),
                    Some(self),
                );
            }
            if self.parts[..2].iter().any(|part| {
                part.entity
                    .bounding_box
                    .load()
                    .expand_all(1.0)
                    .intersects(&bounds)
            }) {
                player.damage_with_context(
                    player.as_ref(),
                    10.0,
                    DamageType::MOB_ATTACK,
                    None,
                    Some(self),
                    Some(self),
                );
            }
        }
    }

    fn tick_crystal_healing(&self) {
        let world = self.mob_entity.living_entity.entity.world.load();
        let pos = self.mob_entity.living_entity.entity.pos.load();

        let mut nearest_crystal = None;
        let mut min_dist_sq = 1024.0; // 32 blocks

        for entity in world.entities.load().iter() {
            if entity.get_entity().entity_type == &EntityType::END_CRYSTAL {
                let crystal_pos = entity.get_entity().pos.load();
                let dist_sq = pos.distance_squared(crystal_pos);
                if dist_sq < min_dist_sq {
                    min_dist_sq = dist_sq;
                    nearest_crystal = Some(entity.clone());
                }
            }
        }

        if let Some(_crystal) = nearest_crystal {
            let living = &self.mob_entity.living_entity;
            if living.entity.tick_count.load(Ordering::Relaxed) % 10 == 0
                && living.health.load() > 0.0
                && living.health.load() < living.get_max_health()
            {
                living.heal(1.0);
            }
        }
    }

    fn tick_block_breaking(&self) {
        let phase_type = *self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if phase_type.is_sitting() || phase_type == EnderDragonPhase::Dying {
            return;
        }

        let world = self.mob_entity.living_entity.entity.world.load();
        let mob_griefing = world.level_info.load().game_rules.mob_griefing;
        let mut in_wall = false;
        for part in &self.parts[..3] {
            let bbox = part.entity.bounding_box.load();
            for pos in BlockPos::iterate(bbox.min_block_pos(), bbox.max_block_pos()) {
                let state = world.get_block_state(&pos);
                let block = Block::from_state_id(state.id);
                if state.is_air() || block.has_tag(&tag::Block::MINECRAFT_DRAGON_TRANSPARENT) {
                    continue;
                }
                if mob_griefing && !block.has_tag(&tag::Block::MINECRAFT_DRAGON_IMMUNE) {
                    world.set_block_state(&pos, BlockStateId::AIR, BlockFlags::NOTIFY_ALL);
                } else {
                    in_wall = true;
                }
            }
        }
        *self
            .in_wall
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = in_wall;
    }

    fn tick_parts(&self) {
        let history = self
            .flight_history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let p5 = history.get(5);
        let p10 = history.get(10);
        let p0 = history.get(0);

        let tilt = (p5.y - p10.y) as f32 * 10.0 * (std::f32::consts::PI / 180.0);
        let cc_tilt = tilt.cos() as f64;
        let ss_tilt = tilt.sin() as f64;

        let yaw = self.mob_entity.living_entity.entity.yaw.load();
        let rot1 = yaw * (std::f32::consts::PI / 180.0);
        let ss1 = rot1.sin() as f64;
        let cc1 = rot1.cos() as f64;

        let pos = self.mob_entity.living_entity.entity.pos.load();

        // Body
        self.parts[2]
            .entity
            .set_pos(Vector3::new(pos.x + ss1 * 0.5, pos.y, pos.z - cc1 * 0.5));

        // Wings
        self.parts[6].entity.set_pos(Vector3::new(
            pos.x + cc1 * 4.5,
            pos.y + 2.0,
            pos.z + ss1 * 4.5,
        ));
        self.parts[7].entity.set_pos(Vector3::new(
            pos.x - cc1 * 4.5,
            pos.y + 2.0,
            pos.z - ss1 * 4.5,
        ));

        let head_y_offset = if self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_sitting()
        {
            -1.0
        } else {
            p5.y - p0.y
        };

        let yaw_accel = *self
            .yaw_rot_accel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rot2 = yaw * (std::f32::consts::PI / 180.0) - yaw_accel * 0.01;
        let ss2 = rot2.sin() as f64;
        let cc2 = rot2.cos() as f64;

        // Head & Neck
        self.parts[0].entity.set_pos(Vector3::new(
            pos.x + ss2 * 6.5 * cc_tilt,
            pos.y + head_y_offset + ss_tilt * 6.5,
            pos.z - cc2 * 6.5 * cc_tilt,
        ));
        self.parts[1].entity.set_pos(Vector3::new(
            pos.x + ss2 * 5.5 * cc_tilt,
            pos.y + head_y_offset + ss_tilt * 5.5,
            pos.z - cc2 * 5.5 * cc_tilt,
        ));

        // Tails
        for i in 0..3 {
            let pi = history.get(12 + i * 2);
            let rot = yaw * (std::f32::consts::PI / 180.0)
                + wrap_degrees(pi.y_rot - p5.y_rot).to_radians();
            let ss = rot.sin() as f64;
            let cc = rot.cos() as f64;
            let dd = (i + 1) as f64 * 2.0;

            self.parts[3 + i as usize].entity.set_pos(Vector3::new(
                pos.x - (ss1 * 1.5 + ss * dd) * cc_tilt,
                pos.y + (pi.y - p5.y) - (dd + 1.5) * ss_tilt + 1.5,
                pos.z + (cc1 * 1.5 + cc * dd) * cc_tilt,
            ));
        }
    }

    pub fn ai_step(&self) {
        if self.mob_entity.living_entity.entity.is_removed() {
            return;
        }
        self.mob_entity.living_entity.entity.update_last_pos();
        self.ensure_nodes_initialized();
        self.update_flap_time();

        {
            let y = self.mob_entity.living_entity.entity.pos.load().y;
            let yaw = self.mob_entity.living_entity.entity.yaw.load();
            self.flight_history
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .record(y, yaw);
        };

        // Vanilla keeps the body yaw in the signed -180..180 range each tick.
        let wrapped_yaw = wrap_degrees(self.mob_entity.living_entity.entity.yaw.load());
        self.mob_entity.living_entity.entity.yaw.store(wrapped_yaw);

        self.tick_growl();
        if *self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            != EnderDragonPhase::Dying
        {
            self.tick_crystal_healing();
        }

        {
            let world = self.mob_entity.living_entity.entity.world.load();
            if let Some(ref fight_mutex) = world.dragon_fight {
                let living = &self.mob_entity.living_entity;
                if let Ok(mut fight) = fight_mutex.lock() {
                    let custom_name = living.entity.custom_name.load();
                    fight.update_dragon(
                        &world,
                        living.entity.entity_uuid,
                        living.health.load(),
                        living.get_max_health(),
                        custom_name.as_ref().as_ref(),
                    );
                }
            }
        }

        let phase_type: EnderDragonPhase = *self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if phase_type.is_sitting() {
            *self
                .ticks_sitting
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        }

        self.phase_manager.get_phase(phase_type).tick(self);

        if self.mob_entity.living_entity.entity.is_removed() {
            return;
        }

        let entity = self.get_entity();
        let current_phase = *self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(
            phase_type,
            EnderDragonPhase::LandingApproach | EnderDragonPhase::Landing
        ) {
            entity.move_entity(self, entity.velocity.load());
        } else if !current_phase.is_sitting()
            && !matches!(
                current_phase,
                EnderDragonPhase::LandingApproach
                    | EnderDragonPhase::Landing
                    | EnderDragonPhase::Dying
            )
        {
            let target_location = *self
                .target_location
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(target) = target_location {
                let phase = self.phase_manager.get_phase(current_phase);
                let pos = entity.pos.load();
                self.steer_toward(
                    pos,
                    target,
                    phase.get_fly_speed(),
                    phase.get_turn_speed(self),
                );
            }
        }

        entity.body_yaw.store(entity.yaw.load());
        self.tick_parts();
        if !current_phase.is_sitting() && current_phase != EnderDragonPhase::Dying {
            self.handle_player_collisions();
            self.tick_block_breaking();
        }
    }

    fn record_perched_damage(&self, damage: f32) {
        let phase_type: EnderDragonPhase = *self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if phase_type.is_sitting() {
            let mut total = self
                .sitting_damage_received
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *total += damage;
            if *total > self.mob_entity.living_entity.get_max_health() * 0.25 {
                *total = 0.0;
                drop(total);
                self.set_phase(EnderDragonPhase::TakingOff);
            }
        }
    }
}

impl Mob for EnderDragonEntity {
    fn get_mob_entity(&self) -> &MobEntity {
        &self.mob_entity
    }

    fn mob_tick(&self, _caller: &dyn EntityBase) {
        self.ai_step();
    }

    fn actually_hurt(
        &self,
        caller: &dyn EntityBase,
        damage_type: DamageType,
        source: Option<&dyn EntityBase>,
        cause: Option<&dyn EntityBase>,
        damage: f32,
    ) {
        let living = &self.mob_entity.living_entity;
        let before = living.health.load();
        living.actually_hurt(caller, damage_type, source, cause, damage);
        let remaining = living.health.load();
        let sitting = self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_sitting();
        if remaining <= 0.0 && !sitting {
            // Keep the dragon flying while it returns to the podium. This has
            // to happen before LivingEntity dispatches its normal death.
            living.set_health(1.0);
            self.set_phase(EnderDragonPhase::Dying);
        } else if remaining > 0.0 && sitting {
            self.record_perched_damage((before - remaining).max(0.0));
        }
    }

    fn on_damage(&self, _damage_type: DamageType, _source: Option<&dyn EntityBase>) {
        if self.mob_entity.living_entity.health.load() <= 0.0 {
            self.set_phase(EnderDragonPhase::Dying);
        }
    }

    fn mob_hurt_server(
        &self,
        _amount: f32,
        _damage_type: DamageType,
        _position: Option<Vector3<f64>>,
        _source: Option<&dyn EntityBase>,
        _cause: Option<&dyn EntityBase>,
    ) -> Option<bool> {
        (*self
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            == EnderDragonPhase::Dying)
            .then_some(false)
    }

    fn get_mob_gravity(&self) -> f64 {
        0.0
    }

    fn travel(&self, _caller: &dyn EntityBase) -> bool {
        // The flight controller already applies movement before updating the parts.
        true
    }

    fn mob_knockback(
        &self,
        _power: f64,
        _x: f64,
        _z: f64,
        _source: Option<&Entity>,
        _damage: f32,
        _comes_from_effect: bool,
    ) -> bool {
        self.phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_sitting()
    }
}

pub trait Vector3Ext {
    fn distance_squared(self, other: Self) -> f64;
}

impl Vector3Ext for Vector3<f64> {
    fn distance_squared(self, other: Self) -> f64 {
        let (dx, dy, dz) = (self.x - other.x, self.y - other.y, self.z - other.z);
        dx * dx + dy * dy + dz * dz
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::ai::test_support;
    use vultrite_data::dimension::Dimension;
    use vultrite_protocol::java::server::play::SAttack;

    #[tokio::test]
    async fn java_attack_resolves_the_dragon_head() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let server = test_support::server(&directory).await?;
        let world = server.get_world_from_dimension(&Dimension::OVERWORLD);
        let pos = Vector3::new(0.5, 100.0, 0.5);
        let dragon =
            EnderDragonEntity::new(Entity::new(world.clone(), pos, &EntityType::ENDER_DRAGON));
        world.spawn_entity_non_save(dragon.clone());
        let head = &dragon.parts[0];
        let id = dragon.get_entity().entity_id + 1;
        assert_eq!(
            world.get_entity_by_id(id).unwrap().get_entity().entity_uuid,
            head.entity.entity_uuid
        );
        assert_eq!(head.entity.width(), 1.0);

        let (player, _peer) = test_support::java_sound_recipient(&server, &world, "DragonTest")?;
        player.set_client_loaded(true);
        player
            .get_entity()
            .set_pos(head.entity.pos.load().add_raw(0.0, 0.0, -1.0));
        let health = dragon.mob_entity.living_entity.health.load();
        player.client.java().unwrap().handle_attack(
            &player,
            &SAttack {
                entity_id: VarInt(id),
            },
            &server,
        );
        assert!(dragon.mob_entity.living_entity.health.load() < health);

        let living = &dragon.mob_entity.living_entity;
        living.set_health(1.0);
        living.hurt_cooldown.store(0, Ordering::Relaxed);
        assert!(head.damage_with_context(
            head.as_ref(),
            10.0,
            DamageType::PLAYER_ATTACK,
            None,
            Some(player.as_ref()),
            Some(player.as_ref()),
        ));
        assert_eq!(living.health.load(), 1.0);
        assert!(!living.is_dead_or_dying());
        assert_eq!(*dragon.phase.lock().unwrap(), EnderDragonPhase::Dying);

        dragon.get_entity().remove();
        assert!(world.get_entity_by_id(id).is_none());
        Ok(())
    }

    #[tokio::test]
    async fn flight_updates_the_head_after_the_dragon_moves()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let world = test_support::world_in_dimension(&directory, Dimension::THE_END);
        let pos = Vector3::new(32.0, 110.0, 0.0);
        let dragon = EnderDragonEntity::new(Entity::new(world, pos, &EntityType::ENDER_DRAGON));
        dragon.set_fight_origin(BlockPos::new(0, 65, 0));
        dragon.get_entity().set_rotation(-90.0, 0.0);
        dragon.set_phase(EnderDragonPhase::FlyToPortal);
        dragon.ai_step();

        let moved = dragon.get_entity().pos.load();
        let head = dragon.parts[0].entity.pos.load();
        assert!(moved.x < pos.x);
        assert!((head.x - (moved.x - 6.5)).abs() < 0.01);
        assert!((head.y - moved.y).abs() < 0.1);
        assert!(Mob::travel(dragon.as_ref(), dragon.as_ref()));
        assert_eq!(dragon.get_entity().pos.load(), moved);
        Ok(())
    }
}
