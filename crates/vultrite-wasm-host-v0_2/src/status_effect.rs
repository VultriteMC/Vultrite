use crate::vultrite::plugin::status_effect;
use vultrite_wasm_host_common::state::PluginHostState;

impl status_effect::Host for PluginHostState {}

#[must_use]
#[allow(clippy::too_many_lines)]
pub const fn from_wasm_status_effect_type(
    t: status_effect::StatusEffectType,
) -> vultrite_data::status_effect::EffectType {
    match t {
        status_effect::StatusEffectType::Speed => vultrite_data::status_effect::EffectType::Speed,
        status_effect::StatusEffectType::Slowness => {
            vultrite_data::status_effect::EffectType::Slowness
        }
        status_effect::StatusEffectType::Haste => vultrite_data::status_effect::EffectType::Haste,
        status_effect::StatusEffectType::MiningFatigue => {
            vultrite_data::status_effect::EffectType::MiningFatigue
        }
        status_effect::StatusEffectType::Strength => {
            vultrite_data::status_effect::EffectType::Strength
        }
        status_effect::StatusEffectType::InstantHealth => {
            vultrite_data::status_effect::EffectType::InstantHealth
        }
        status_effect::StatusEffectType::InstantDamage => {
            vultrite_data::status_effect::EffectType::InstantDamage
        }
        status_effect::StatusEffectType::JumpBoost => {
            vultrite_data::status_effect::EffectType::JumpBoost
        }
        status_effect::StatusEffectType::Nausea => vultrite_data::status_effect::EffectType::Nausea,
        status_effect::StatusEffectType::Regeneration => {
            vultrite_data::status_effect::EffectType::Regeneration
        }
        status_effect::StatusEffectType::Resistance => {
            vultrite_data::status_effect::EffectType::Resistance
        }
        status_effect::StatusEffectType::FireResistance => {
            vultrite_data::status_effect::EffectType::FireResistance
        }
        status_effect::StatusEffectType::WaterBreathing => {
            vultrite_data::status_effect::EffectType::WaterBreathing
        }
        status_effect::StatusEffectType::Invisibility => {
            vultrite_data::status_effect::EffectType::Invisibility
        }
        status_effect::StatusEffectType::Blindness => {
            vultrite_data::status_effect::EffectType::Blindness
        }
        status_effect::StatusEffectType::NightVision => {
            vultrite_data::status_effect::EffectType::NightVision
        }
        status_effect::StatusEffectType::Hunger => vultrite_data::status_effect::EffectType::Hunger,
        status_effect::StatusEffectType::Weakness => {
            vultrite_data::status_effect::EffectType::Weakness
        }
        status_effect::StatusEffectType::Poison => vultrite_data::status_effect::EffectType::Poison,
        status_effect::StatusEffectType::Wither => vultrite_data::status_effect::EffectType::Wither,
        status_effect::StatusEffectType::HealthBoost => {
            vultrite_data::status_effect::EffectType::HealthBoost
        }
        status_effect::StatusEffectType::Absorption => {
            vultrite_data::status_effect::EffectType::Absorption
        }
        status_effect::StatusEffectType::Saturation => {
            vultrite_data::status_effect::EffectType::Saturation
        }
        status_effect::StatusEffectType::Glowing => {
            vultrite_data::status_effect::EffectType::Glowing
        }
        status_effect::StatusEffectType::Levitation => {
            vultrite_data::status_effect::EffectType::Levitation
        }
        status_effect::StatusEffectType::Luck => vultrite_data::status_effect::EffectType::Luck,
        status_effect::StatusEffectType::Unluck => vultrite_data::status_effect::EffectType::Unluck,
        status_effect::StatusEffectType::SlowFalling => {
            vultrite_data::status_effect::EffectType::SlowFalling
        }
        status_effect::StatusEffectType::ConduitPower => {
            vultrite_data::status_effect::EffectType::ConduitPower
        }
        status_effect::StatusEffectType::DolphinsGrace => {
            vultrite_data::status_effect::EffectType::DolphinsGrace
        }
        status_effect::StatusEffectType::BadOmen => {
            vultrite_data::status_effect::EffectType::BadOmen
        }
        status_effect::StatusEffectType::HeroOfTheVillage => {
            vultrite_data::status_effect::EffectType::HeroOfTheVillage
        }
        status_effect::StatusEffectType::Darkness => {
            vultrite_data::status_effect::EffectType::Darkness
        }
        status_effect::StatusEffectType::TrialOmen => {
            vultrite_data::status_effect::EffectType::TrialOmen
        }
        status_effect::StatusEffectType::RaidOmen => {
            vultrite_data::status_effect::EffectType::RaidOmen
        }
        status_effect::StatusEffectType::WindCharged => {
            vultrite_data::status_effect::EffectType::WindCharged
        }
        status_effect::StatusEffectType::Weaving => {
            vultrite_data::status_effect::EffectType::Weaving
        }
        status_effect::StatusEffectType::Oozing => vultrite_data::status_effect::EffectType::Oozing,
        status_effect::StatusEffectType::Infested => {
            vultrite_data::status_effect::EffectType::Infested
        }
    }
}

#[must_use]
#[allow(clippy::too_many_lines)]
pub const fn to_wasm_status_effect_type(
    t: vultrite_data::status_effect::EffectType,
) -> status_effect::StatusEffectType {
    match t {
        vultrite_data::status_effect::EffectType::Speed => status_effect::StatusEffectType::Speed,
        vultrite_data::status_effect::EffectType::Slowness => {
            status_effect::StatusEffectType::Slowness
        }
        vultrite_data::status_effect::EffectType::Haste => status_effect::StatusEffectType::Haste,
        vultrite_data::status_effect::EffectType::MiningFatigue => {
            status_effect::StatusEffectType::MiningFatigue
        }
        vultrite_data::status_effect::EffectType::Strength => {
            status_effect::StatusEffectType::Strength
        }
        vultrite_data::status_effect::EffectType::InstantHealth => {
            status_effect::StatusEffectType::InstantHealth
        }
        vultrite_data::status_effect::EffectType::InstantDamage => {
            status_effect::StatusEffectType::InstantDamage
        }
        vultrite_data::status_effect::EffectType::JumpBoost => {
            status_effect::StatusEffectType::JumpBoost
        }
        vultrite_data::status_effect::EffectType::Nausea => status_effect::StatusEffectType::Nausea,
        vultrite_data::status_effect::EffectType::Regeneration => {
            status_effect::StatusEffectType::Regeneration
        }
        vultrite_data::status_effect::EffectType::Resistance => {
            status_effect::StatusEffectType::Resistance
        }
        vultrite_data::status_effect::EffectType::FireResistance => {
            status_effect::StatusEffectType::FireResistance
        }
        vultrite_data::status_effect::EffectType::WaterBreathing => {
            status_effect::StatusEffectType::WaterBreathing
        }
        vultrite_data::status_effect::EffectType::Invisibility => {
            status_effect::StatusEffectType::Invisibility
        }
        vultrite_data::status_effect::EffectType::Blindness => {
            status_effect::StatusEffectType::Blindness
        }
        vultrite_data::status_effect::EffectType::NightVision => {
            status_effect::StatusEffectType::NightVision
        }
        vultrite_data::status_effect::EffectType::Hunger => status_effect::StatusEffectType::Hunger,
        vultrite_data::status_effect::EffectType::Weakness => {
            status_effect::StatusEffectType::Weakness
        }
        vultrite_data::status_effect::EffectType::Poison => status_effect::StatusEffectType::Poison,
        vultrite_data::status_effect::EffectType::Wither => status_effect::StatusEffectType::Wither,
        vultrite_data::status_effect::EffectType::HealthBoost => {
            status_effect::StatusEffectType::HealthBoost
        }
        vultrite_data::status_effect::EffectType::Absorption => {
            status_effect::StatusEffectType::Absorption
        }
        vultrite_data::status_effect::EffectType::Saturation => {
            status_effect::StatusEffectType::Saturation
        }
        vultrite_data::status_effect::EffectType::Glowing => {
            status_effect::StatusEffectType::Glowing
        }
        vultrite_data::status_effect::EffectType::Levitation => {
            status_effect::StatusEffectType::Levitation
        }
        vultrite_data::status_effect::EffectType::Luck => status_effect::StatusEffectType::Luck,
        vultrite_data::status_effect::EffectType::Unluck => status_effect::StatusEffectType::Unluck,
        vultrite_data::status_effect::EffectType::SlowFalling => {
            status_effect::StatusEffectType::SlowFalling
        }
        vultrite_data::status_effect::EffectType::ConduitPower => {
            status_effect::StatusEffectType::ConduitPower
        }
        vultrite_data::status_effect::EffectType::DolphinsGrace => {
            status_effect::StatusEffectType::DolphinsGrace
        }
        vultrite_data::status_effect::EffectType::BadOmen => {
            status_effect::StatusEffectType::BadOmen
        }
        vultrite_data::status_effect::EffectType::HeroOfTheVillage => {
            status_effect::StatusEffectType::HeroOfTheVillage
        }
        vultrite_data::status_effect::EffectType::Darkness => {
            status_effect::StatusEffectType::Darkness
        }
        vultrite_data::status_effect::EffectType::TrialOmen => {
            status_effect::StatusEffectType::TrialOmen
        }
        vultrite_data::status_effect::EffectType::RaidOmen => {
            status_effect::StatusEffectType::RaidOmen
        }
        vultrite_data::status_effect::EffectType::WindCharged => {
            status_effect::StatusEffectType::WindCharged
        }
        vultrite_data::status_effect::EffectType::Weaving => {
            status_effect::StatusEffectType::Weaving
        }
        vultrite_data::status_effect::EffectType::Oozing => status_effect::StatusEffectType::Oozing,
        vultrite_data::status_effect::EffectType::Infested => {
            status_effect::StatusEffectType::Infested
        }
    }
}

#[must_use]
pub fn to_wasm_status_effect_instance(
    effect: &vultrite_data::potion::Effect,
) -> Option<status_effect::StatusEffectInstance> {
    let name = effect
        .effect_type
        .minecraft_name
        .strip_prefix("minecraft:")
        .unwrap_or(effect.effect_type.minecraft_name);
    let effect_type_enum = vultrite_data::status_effect::EffectType::from_name(name)?;
    let wasm_type = to_wasm_status_effect_type(effect_type_enum);
    Some(status_effect::StatusEffectInstance {
        effect_type: wasm_type,
        duration: u32::try_from(effect.duration).unwrap_or(0),
        amplifier: effect.amplifier,
        ambient: effect.ambient,
        show_particles: effect.show_particles,
        show_icon: effect.show_icon,
    })
}
