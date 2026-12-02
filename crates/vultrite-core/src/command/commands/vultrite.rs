use std::collections::{HashMap, HashSet};

use sysinfo::{Pid, ProcessesToUpdate, System};
use vultrite_data::packet::CURRENT_MC_VERSION;
use vultrite_util::PermissionLvl;
use vultrite_util::permission::{Permission, PermissionDefault, PermissionRegistry};
use vultrite_util::text::{TextComponent, color::NamedColor};

use crate::command::argument_builder::{ArgumentBuilder, command, literal};
use crate::command::context::command_context::CommandContext;
use crate::command::node::dispatcher::CommandDispatcher;
use crate::command::node::{CommandExecutor, CommandExecutorResult};

const DESCRIPTION: &str = "Display information and live performance profiler for Vultrite.";
const PERMISSION: &str = "vultrite:command.vultrite";
const PROFILER_PERMISSION: &str = "vultrite:command.vultrite.profiler";

const CARGO_PKG_VERSION: &str = env!("CARGO_PKG_VERSION");

struct Executor;
struct ProfilerExecutor;

impl CommandExecutor for Executor {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        let sender = context.source.output.clone();

        let build_mode = if cfg!(debug_assertions) {
            "Debug"
        } else {
            "Release"
        };

        let msg = TextComponent::text("Vultrite ")
            .color_named(NamedColor::LightPurple)
            .bold()
            .add_child(
                TextComponent::text(format!("v{CARGO_PKG_VERSION} ({build_mode})\n"))
                    .color_named(NamedColor::Green),
            )
            .add_child(
                TextComponent::text(format!(
                    "Minecraft: {} (Protocol {})\n",
                    CURRENT_MC_VERSION,
                    CURRENT_MC_VERSION.protocol_version()
                ))
                .color_named(NamedColor::Gold),
            )
            .add_child(
                TextComponent::text("High-performance Minecraft server written in Rust. Run '/vultrite profiler' for live stats.")
                    .color_named(NamedColor::Gray),
            );

        sender.send_message(msg);
        Ok(1)
    }
}

impl CommandExecutor for ProfilerExecutor {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        let server = context.source.server();
        let tps = server.get_tps().min(server.basic_config.tps as f64);
        let mspt = server.get_mspt();
        let max_tps = server.basic_config.tps as f64;
        let tps_color = if tps >= max_tps * 0.9 {
            NamedColor::Green
        } else if tps >= max_tps * 0.75 {
            NamedColor::Yellow
        } else {
            NamedColor::Red
        };

        // Measure current process RSS in MB
        let pid = Pid::from_u32(std::process::id());
        let rss_mb = System::new().ok().map_or(0.0, |mut sys| {
            sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            sys.process(pid)
                .map_or(0.0, |p| p.memory() as f64 / (1024.0 * 1024.0))
        });

        let mv = &server.advanced_config.networking.multiversion;
        let wo = &server.advanced_config.world_optimization;

        let mut msg = TextComponent::text("=== Vultrite Live Profiler ===\n")
            .color_named(NamedColor::LightPurple)
            .bold()
            .add_child(TextComponent::text("TPS: ").color_named(NamedColor::Gray))
            .add_child(TextComponent::text(format!("{tps:.1}")).color_named(tps_color))
            .add_child(TextComponent::text(" | MSPT: ").color_named(NamedColor::Gray))
            .add_child(TextComponent::text(format!("{mspt:.2}ms")).color_named(tps_color))
            .add_child(TextComponent::text(" | RAM: ").color_named(NamedColor::Gray))
            .add_child(
                TextComponent::text(format!("{rss_mb:.1} MB\n")).color_named(NamedColor::Aqua),
            )
            .add_child(
                TextComponent::text(format!(
                    "Systems: MultiVer(Java={}, Bedrock={}) | AntiXray(on={}, mode={}) | EAR(on={}, cap={}/chunk) | AutoSave({}s)\n",
                    mv.enabled,
                    mv.enabled && mv.bedrock_enabled,
                    wo.anti_xray.enabled,
                    wo.anti_xray.engine_mode,
                    wo.entities.enabled,
                    wo.entities.max_entities_per_chunk,
                    if wo.autosave.enabled { wo.autosave.interval_secs } else { 0 },
                ))
                .color_named(NamedColor::Gray),
            );

        for world in server.worlds.load().iter() {
            let players = world.players.load().len();
            let entities = world.entities.load();
            let entity_count = entities.len();
            let active_chunks = world
                .active_chunks
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len();

            // Count distinct 8x8 chunk spatial regions & find busiest chunk by entity count
            let mut regions: HashSet<(i32, i32)> = HashSet::new();
            let mut per_chunk: HashMap<(i32, i32), usize> = HashMap::new();
            for e in entities.iter() {
                let c = e.get_entity().chunk_pos.load();
                regions.insert((c.x >> 3, c.y >> 3));
                *per_chunk.entry((c.x, c.y)).or_insert(0) += 1;
            }
            let hotspot = per_chunk
                .into_iter()
                .max_by_key(|&(_, cnt)| cnt)
                .map_or_else(
                    || "none".to_string(),
                    |((cx, cz), cnt)| format!("({cx},{cz}): {cnt} ents"),
                );

            msg = msg.add_child(
                TextComponent::text(format!(
                    " - {}: {} players | {} active chunks | {} entities | {} regions | hotspot: {}\n",
                    world.dimension.minecraft_name,
                    players,
                    active_chunks,
                    entity_count,
                    regions.len(),
                    hotspot,
                ))
                .color_named(NamedColor::White),
            );
        }

        context.source.send_message(msg);
        Ok(1)
    }
}

pub fn register(dispatcher: &mut CommandDispatcher, registry: &PermissionRegistry) {
    registry.register_permission_or_panic(Permission::new(
        PERMISSION,
        DESCRIPTION,
        PermissionDefault::Op(PermissionLvl::Zero),
    ));
    registry.register_permission_or_panic(Permission::new(
        PROFILER_PERMISSION,
        "Run the built-in Vultrite live performance profiler.",
        PermissionDefault::Op(PermissionLvl::Two),
    ));

    dispatcher.register_with_aliases(
        command("vultrite", DESCRIPTION)
            .requires(PERMISSION)
            .then(
                literal("profiler")
                    .requires(PROFILER_PERMISSION)
                    .executes(ProfilerExecutor),
            )
            .then(
                literal("perf")
                    .requires(PROFILER_PERMISSION)
                    .executes(ProfilerExecutor),
            )
            .executes(Executor),
        &["version"],
    );
}
