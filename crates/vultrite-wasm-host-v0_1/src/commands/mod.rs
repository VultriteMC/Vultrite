use wasmtime::component::{Access, HasSelf, Resource};

use crate::{
    commands::executor::{WasmCommandExecutor, WasmCommandSuggestionProvider},
    vultrite::{
        self,
        plugin::{
            command::{
                Arg, ArgumentType, Command, CommandNode, CommandSender, CommandSenderType,
                ConsumedArgs, PermissionLevel, StringType,
            },
            common::{BlockPos as WitBlockPos, Locale, Position},
            player::Player,
            server::Server,
            text::TextComponent,
            world::World,
        },
    },
};
use vultrite_core::command::{
    argument_builder::{argument, literal},
    argument_types::{
        block::BlockArgumentType,
        block_predicate::BlockPredicateArgumentType,
        component::ComponentArgumentType,
        coordinates::{
            block_pos::BlockPosArgumentType, rotation::RotationArgumentType,
            vec2::Vec2ArgumentType, vec3::Vec3ArgumentType,
        },
        core::{
            bool::BoolArgumentType, double::DoubleArgumentType, float::FloatArgumentType,
            integer::IntegerArgumentType, long::LongArgumentType, string::StringArgumentType,
        },
        entity::EntityArgumentType,
        entity_anchor::EntityAnchorArgumentType,
        game_profile::GameProfileArgumentType,
        gamemode::GameModeArgumentType,
        identifier::IdentifierArgumentType,
        item::ItemStackArgumentType,
        item_predicate::ItemPredicateArgumentType,
        time::TimeArgumentType,
    },
};
use vultrite_wasm_host_common::state::{PluginHostState, WasmCommand, WasmCommandNode};

pub mod executor;

impl vultrite::plugin::command::Host for PluginHostState {}

impl vultrite::plugin::command::HostConsumedArgs for PluginHostState {
    #[expect(clippy::too_many_lines)]
    fn get_value(
        &mut self,
        consumed_args: Resource<ConsumedArgs>,
        key: String,
    ) -> wasmtime::Result<Arg> {
        use vultrite_wasm_host_common::args::OwnedArg;

        let resource = self.get(&consumed_args)?;

        let Some(owned_arg) = resource.get(&key).cloned() else {
            return Ok(Arg::Simple(String::new()));
        };

        Ok(match owned_arg {
            OwnedArg::Simple(s) => Arg::Simple(s),
            OwnedArg::Msg(s) => Arg::Msg(s),
            OwnedArg::Bool(b) => Arg::Bool(b),
            OwnedArg::Item(s) => Arg::Item(s),
            OwnedArg::ItemPredicate(s) => Arg::ItemPredicate(s),
            OwnedArg::ResourceLocation(s) => Arg::ResourceLocation(s),
            OwnedArg::Block(s) => Arg::Block(s),
            OwnedArg::BlockPredicate(s) => Arg::BlockPredicate(s),
            OwnedArg::Time(t) => Arg::Time(t),
            OwnedArg::Num(n) => {
                use vultrite_wasm_host_common::args::{NotInBounds, Number};
                let convert_num = |n: Number| match n {
                    Number::F64(v) => vultrite::plugin::command::Number::Float64(v),
                    Number::F32(v) => vultrite::plugin::command::Number::Float32(v),
                    Number::I32(v) => vultrite::plugin::command::Number::Int32(v),
                    Number::I64(v) => vultrite::plugin::command::Number::Int64(v),
                };
                Arg::Num(n.map(convert_num).map_err(|e| match e {
                    NotInBounds::LowerBound(a, b) => {
                        vultrite::plugin::command::NotInBounds::LowerBound((
                            convert_num(a),
                            convert_num(b),
                        ))
                    }
                    NotInBounds::UpperBound(a, b) => {
                        vultrite::plugin::command::NotInBounds::UpperBound((
                            convert_num(a),
                            convert_num(b),
                        ))
                    }
                }))
            }
            OwnedArg::BlockPos(p) => Arg::BlockPos(WitBlockPos {
                x: p.0.x,
                y: p.0.y,
                z: p.0.z,
            }),
            OwnedArg::Pos3D(v) => Arg::Pos3d((v.x, v.y, v.z)),
            OwnedArg::Pos2D(v) => Arg::Pos2d((v.x, v.y)),
            OwnedArg::Rotation(a, b, c, d) => Arg::Rotation((a, b, c, d)),
            OwnedArg::GameMode(g) => Arg::Gamemode(match g {
                vultrite_util::GameMode::Survival => vultrite::plugin::common::GameMode::Survival,
                vultrite_util::GameMode::Creative => vultrite::plugin::common::GameMode::Creative,
                vultrite_util::GameMode::Adventure => vultrite::plugin::common::GameMode::Adventure,
                vultrite_util::GameMode::Spectator => vultrite::plugin::common::GameMode::Spectator,
            }),
            OwnedArg::Difficulty(d) => Arg::Difficulty(match d {
                vultrite_util::Difficulty::Peaceful => vultrite::plugin::server::Difficulty::Peaceful,
                vultrite_util::Difficulty::Easy => vultrite::plugin::server::Difficulty::Easy,
                vultrite_util::Difficulty::Normal => vultrite::plugin::server::Difficulty::Normal,
                vultrite_util::Difficulty::Hard => vultrite::plugin::server::Difficulty::Hard,
            }),
            OwnedArg::Players(players) => {
                let mut resources = Vec::new();
                for p in players {
                    if let Ok(r) = self.add(p) {
                        resources.push(r);
                    }
                }
                Arg::Players(resources)
            }
            OwnedArg::Particle(p) => Arg::Particle(format!("{p:?}")),
            OwnedArg::TextComponent(t) => Arg::TextComponent(self.add(t)?),
            OwnedArg::BossbarColor(c) => Arg::BossbarColor(match c {
                vultrite_core::world::bossbar::BossbarColor::Pink => {
                    vultrite::plugin::command::BossbarColor::Pink
                }
                vultrite_core::world::bossbar::BossbarColor::Blue => {
                    vultrite::plugin::command::BossbarColor::Blue
                }
                vultrite_core::world::bossbar::BossbarColor::Red => {
                    vultrite::plugin::command::BossbarColor::Red
                }
                vultrite_core::world::bossbar::BossbarColor::Green => {
                    vultrite::plugin::command::BossbarColor::Green
                }
                vultrite_core::world::bossbar::BossbarColor::Yellow => {
                    vultrite::plugin::command::BossbarColor::Yellow
                }
                vultrite_core::world::bossbar::BossbarColor::Purple => {
                    vultrite::plugin::command::BossbarColor::Purple
                }
                vultrite_core::world::bossbar::BossbarColor::White => {
                    vultrite::plugin::command::BossbarColor::White
                }
            }),
            OwnedArg::BossbarStyle(s) => Arg::BossbarStyle(match s {
                vultrite_core::world::bossbar::BossbarDivisions::NoDivision => {
                    vultrite::plugin::command::BossbarStyle::NoDivision
                }
                vultrite_core::world::bossbar::BossbarDivisions::Notches6 => {
                    vultrite::plugin::command::BossbarStyle::Notches6
                }
                vultrite_core::world::bossbar::BossbarDivisions::Notches10 => {
                    vultrite::plugin::command::BossbarStyle::Notches10
                }
                vultrite_core::world::bossbar::BossbarDivisions::Notches12 => {
                    vultrite::plugin::command::BossbarStyle::Notches12
                }
                vultrite_core::world::bossbar::BossbarDivisions::Notches20 => {
                    vultrite::plugin::command::BossbarStyle::Notches20
                }
            }),
            OwnedArg::SoundCategory(s) => Arg::SoundCategory(match s {
                vultrite_data::sound::SoundCategory::Master
                | vultrite_data::sound::SoundCategory::Ui => {
                    vultrite::plugin::command::SoundCategory::Master
                }
                vultrite_data::sound::SoundCategory::Music => {
                    vultrite::plugin::command::SoundCategory::Music
                }
                vultrite_data::sound::SoundCategory::Records => {
                    vultrite::plugin::command::SoundCategory::Records
                }
                vultrite_data::sound::SoundCategory::Weather => {
                    vultrite::plugin::command::SoundCategory::Weather
                }
                vultrite_data::sound::SoundCategory::Blocks => {
                    vultrite::plugin::command::SoundCategory::Blocks
                }
                vultrite_data::sound::SoundCategory::Hostile => {
                    vultrite::plugin::command::SoundCategory::Hostile
                }
                vultrite_data::sound::SoundCategory::Neutral => {
                    vultrite::plugin::command::SoundCategory::Neutral
                }
                vultrite_data::sound::SoundCategory::Players => {
                    vultrite::plugin::command::SoundCategory::Players
                }
                vultrite_data::sound::SoundCategory::Ambient => {
                    vultrite::plugin::command::SoundCategory::Ambient
                }
                vultrite_data::sound::SoundCategory::Voice => {
                    vultrite::plugin::command::SoundCategory::Voice
                }
            }),
            OwnedArg::DamageType(d) => Arg::DamageType(d.message_id.to_string()),
            OwnedArg::Effect(e) => Arg::Effect(e.minecraft_name.to_string()),
            OwnedArg::Enchantment(e) => Arg::Enchantment(e.name.to_string()),
            OwnedArg::Advancement(a) => Arg::Advancement(a.to_string()),
            OwnedArg::EntityAnchor(a) => Arg::EntityAnchor(match a {
                vultrite_core::command::argument_types::entity_anchor::EntityAnchor::Eyes => {
                    vultrite::plugin::command::EntityAnchor::Eyes
                }
                vultrite_core::command::argument_types::entity_anchor::EntityAnchor::Feet => {
                    vultrite::plugin::command::EntityAnchor::Feet
                }
            }),
            // These types don't have direct WIT resource mappings yet
            OwnedArg::Entities(_) | OwnedArg::Entity(_) | OwnedArg::GameProfiles(_) => {
                Arg::Simple(String::new())
            }
        })
    }

    fn drop(&mut self, rep: Resource<ConsumedArgs>) -> wasmtime::Result<()> {
        self.drop(rep)
    }
}

impl vultrite::plugin::command::HostCommand for PluginHostState {
    fn new(
        &mut self,
        names: Vec<String>,
        description: String,
    ) -> wasmtime::Result<Resource<Command>> {
        self.add(WasmCommand::new(names, description))
            .map_err(|_| wasmtime::Error::msg("Failed to add command resource"))
    }

    fn then(
        &mut self,
        command: Resource<Command>,
        node: Resource<CommandNode>,
    ) -> wasmtime::Result<()> {
        let node_data = self.take(node)?;
        let command_res = self.get_mut(&command)?;
        let cmd = std::mem::replace(command_res, WasmCommand::new(Vec::new(), String::new()));
        *command_res = cmd.then(node_data);
        Ok(())
    }

    fn execute_with_handler_id(
        &mut self,
        command: Resource<Command>,
        handler_id: u32,
    ) -> wasmtime::Result<()> {
        let plugin = self
            .plugin
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| wasmtime::Error::msg("Plugin dropped"))?;
        let server = self
            .server
            .clone()
            .ok_or_else(|| wasmtime::Error::msg("Server not initialized"))?;

        let executor = WasmCommandExecutor {
            handler_id,
            plugin,
            server,
        };
        let command_res = self.get_mut(&command)?;
        let cmd = std::mem::replace(command_res, WasmCommand::new(Vec::new(), String::new()));
        *command_res = cmd.executes(executor);
        Ok(())
    }

    fn drop(&mut self, rep: Resource<Command>) -> wasmtime::Result<()> {
        self.drop(rep)
    }
}

impl vultrite::plugin::command::HostCommandSender for PluginHostState {
    fn get_command_sender_type(
        &mut self,
        res: Resource<CommandSender>,
    ) -> wasmtime::Result<CommandSenderType> {
        let sender = self.get(&res)?.clone();
        match sender {
            vultrite_core::command::CommandSender::Console => Ok(CommandSenderType::Console),
            vultrite_core::command::CommandSender::Player(player) => {
                Ok(CommandSenderType::Player(self.add(player)?))
            }
            vultrite_core::command::CommandSender::CommandBlock(block_entity, world) => Ok(
                CommandSenderType::CommandBlock((self.add(block_entity)?, self.add(world)?)),
            ),
            vultrite_core::command::CommandSender::Dummy => Ok(CommandSenderType::Dummy),
        }
    }

    fn get_name(&mut self, sender: Resource<CommandSender>) -> wasmtime::Result<String> {
        Ok(self.get(&sender)?.to_string())
    }

    fn send_message(
        &mut self,
        sender: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let component = self.take(text)?;
        self.get(&sender)?.send_message(component);
        Ok(())
    }

    fn send_system_message(
        &mut self,
        sender: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let component = self.take(text)?;
        self.get(&sender)?.send_message(component);
        Ok(())
    }

    fn send_error(
        &mut self,
        sender: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let component = self.take(text)?;
        self.get(&sender)?
            .send_message(component.color(vultrite_util::text::color::Color::Named(
                vultrite_util::text::color::NamedColor::Red,
            )));
        Ok(())
    }

    fn set_success_count(
        &mut self,
        sender: Resource<CommandSender>,
        count: i32,
    ) -> wasmtime::Result<()> {
        self.get_mut(&sender)?.set_success_count(count as u32);
        Ok(())
    }

    fn is_player(&mut self, sender: Resource<CommandSender>) -> wasmtime::Result<bool> {
        Ok(matches!(
            self.get(&sender)?,
            vultrite_core::command::CommandSender::Player(_)
        ))
    }

    fn is_console(&mut self, sender: Resource<CommandSender>) -> wasmtime::Result<bool> {
        Ok(matches!(
            self.get(&sender)?,
            vultrite_core::command::CommandSender::Console
        ))
    }

    fn as_player(
        &mut self,
        sender: Resource<CommandSender>,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        if let vultrite_core::command::CommandSender::Player(player) = &self.get(&sender)? {
            Ok(Some(self.add(player.clone()).map_err(|_| {
                wasmtime::Error::msg("Failed to add player resource")
            })?))
        } else {
            Ok(None)
        }
    }

    fn permission_level(
        &mut self,
        sender: Resource<CommandSender>,
    ) -> wasmtime::Result<PermissionLevel> {
        Ok(match self.get(&sender)?.permission_lvl() {
            vultrite_util::PermissionLvl::Zero => PermissionLevel::Zero,
            vultrite_util::PermissionLvl::One => PermissionLevel::One,
            vultrite_util::PermissionLvl::Two => PermissionLevel::Two,
            vultrite_util::PermissionLvl::Three => PermissionLevel::Three,
            vultrite_util::PermissionLvl::Four => PermissionLevel::Four,
        })
    }

    fn has_permission_level(
        &mut self,
        sender: Resource<CommandSender>,
        level: PermissionLevel,
    ) -> wasmtime::Result<bool> {
        let required = match level {
            PermissionLevel::Zero => vultrite_util::PermissionLvl::Zero,
            PermissionLevel::One => vultrite_util::PermissionLvl::One,
            PermissionLevel::Two => vultrite_util::PermissionLvl::Two,
            PermissionLevel::Three => vultrite_util::PermissionLvl::Three,
            PermissionLevel::Four => vultrite_util::PermissionLvl::Four,
        };
        Ok(self.get(&sender)?.permission_lvl() >= required)
    }

    fn position(&mut self, sender: Resource<CommandSender>) -> wasmtime::Result<Option<Position>> {
        Ok(self.get(&sender)?.position().map(|p| (p.x, p.y, p.z)))
    }

    fn world(
        &mut self,
        sender: Resource<CommandSender>,
    ) -> wasmtime::Result<Option<Resource<World>>> {
        if let Some(world) = self.get(&sender)?.world() {
            Ok(Some(self.add(world).map_err(|_| {
                wasmtime::Error::msg("Failed to add world resource")
            })?))
        } else {
            Ok(None)
        }
    }

    fn get_locale(&mut self, sender: Resource<CommandSender>) -> wasmtime::Result<Locale> {
        Ok(map_util_locale_to_wit(self.get(&sender)?.get_locale()))
    }

    fn should_receive_feedback(
        &mut self,
        sender: Resource<CommandSender>,
    ) -> wasmtime::Result<bool> {
        Ok(self.get(&sender)?.should_receive_feedback())
    }

    fn should_broadcast_console_to_ops(
        &mut self,
        sender: Resource<CommandSender>,
    ) -> wasmtime::Result<bool> {
        Ok(self.get(&sender)?.should_broadcast_console_to_ops())
    }

    fn should_track_output(&mut self, sender: Resource<CommandSender>) -> wasmtime::Result<bool> {
        Ok(self.get(&sender)?.should_track_output())
    }

    fn drop(&mut self, rep: Resource<CommandSender>) -> wasmtime::Result<()> {
        self.drop(rep)
    }
}

impl vultrite::plugin::command::HostCommandSenderWithStore<PluginHostState>
    for HasSelf<PluginHostState>
{
    async fn has_permission(
        mut host: Access<'_, PluginHostState, Self>,
        sender: Resource<CommandSender>,
        server: /* borrow */ Resource<Server>,
        node: String,
    ) -> wasmtime::Result<bool> {
        let (sender, server, plugin) = {
            let state = host.get();
            let sender = state.get(&sender)?.clone();
            let server = state.get(&server)?.clone();
            let plugin = state
                .plugin
                .as_ref()
                .and_then(std::sync::Weak::upgrade)
                .ok_or_else(|| wasmtime::Error::msg("Plugin instance not available"))?;
            (sender, server, plugin)
        };

        plugin
            .store
            .pump_blocking(&mut host, move || sender.has_permission(&server, &node))
            .await
    }
}

impl vultrite::plugin::command::HostCommandNode for PluginHostState {
    fn literal(&mut self, name: String) -> wasmtime::Result<Resource<CommandNode>> {
        self.add(WasmCommandNode::Literal(literal(name)))
            .map_err(|_| wasmtime::Error::msg("Failed to add literal node"))
    }

    fn argument(
        &mut self,
        name: String,
        arg_type: ArgumentType,
    ) -> wasmtime::Result<Resource<CommandNode>> {
        let node = match arg_type {
            ArgumentType::Bool => WasmCommandNode::Argument(argument(name, BoolArgumentType)),
            ArgumentType::Float((min, max)) => WasmCommandNode::Argument(argument(
                name,
                FloatArgumentType::new(min.unwrap_or(f32::MIN), max.unwrap_or(f32::MAX)),
            )),
            ArgumentType::Double((min, max)) => WasmCommandNode::Argument(argument(
                name,
                DoubleArgumentType::new(min.unwrap_or(f64::MIN), max.unwrap_or(f64::MAX)),
            )),
            ArgumentType::Integer((min, max)) => WasmCommandNode::Argument(argument(
                name,
                IntegerArgumentType::new(min.unwrap_or(i32::MIN), max.unwrap_or(i32::MAX)),
            )),
            ArgumentType::Long((min, max)) => WasmCommandNode::Argument(argument(
                name,
                LongArgumentType::new(min.unwrap_or(i64::MIN), max.unwrap_or(i64::MAX)),
            )),
            ArgumentType::String(st) => match st {
                StringType::SingleWord => {
                    WasmCommandNode::Argument(argument(name, StringArgumentType::SingleWord))
                }
                StringType::Quotable => {
                    WasmCommandNode::Argument(argument(name, StringArgumentType::QuotablePhrase))
                }
                StringType::Greedy => {
                    WasmCommandNode::Argument(argument(name, StringArgumentType::GreedyPhrase))
                }
            },
            ArgumentType::Entities => {
                WasmCommandNode::Argument(argument(name, EntityArgumentType::Entities))
            }
            ArgumentType::Entity => {
                WasmCommandNode::Argument(argument(name, EntityArgumentType::Entity))
            }
            ArgumentType::Players => {
                WasmCommandNode::Argument(argument(name, EntityArgumentType::Players))
            }
            ArgumentType::GameProfile => {
                WasmCommandNode::Argument(argument(name, GameProfileArgumentType))
            }
            ArgumentType::BlockPos => {
                WasmCommandNode::Argument(argument(name, BlockPosArgumentType))
            }
            ArgumentType::Position3d => {
                WasmCommandNode::Argument(argument(name, Vec3ArgumentType::Default))
            }
            ArgumentType::Position2d => {
                WasmCommandNode::Argument(argument(name, Vec2ArgumentType::Default))
            }
            ArgumentType::BlockState => {
                WasmCommandNode::Argument(argument(name, BlockArgumentType))
            }
            ArgumentType::BlockPredicate => {
                WasmCommandNode::Argument(argument(name, BlockPredicateArgumentType))
            }
            ArgumentType::Item => WasmCommandNode::Argument(argument(name, ItemStackArgumentType)),
            ArgumentType::ItemPredicate => {
                WasmCommandNode::Argument(argument(name, ItemPredicateArgumentType))
            }
            ArgumentType::Component => {
                WasmCommandNode::Argument(argument(name, ComponentArgumentType))
            }
            ArgumentType::Rotation => {
                WasmCommandNode::Argument(argument(name, RotationArgumentType))
            }
            ArgumentType::ResourceLocation | ArgumentType::Resource(_) => {
                WasmCommandNode::Argument(argument(name, IdentifierArgumentType))
            }
            ArgumentType::EntityAnchor => {
                WasmCommandNode::Argument(argument(name, EntityAnchorArgumentType))
            }
            ArgumentType::Gamemode => {
                WasmCommandNode::Argument(argument(name, GameModeArgumentType))
            }
            ArgumentType::Difficulty => {
                WasmCommandNode::Argument(argument(name, StringArgumentType::SingleWord))
            }
            ArgumentType::Time(min) => {
                WasmCommandNode::Argument(argument(name, TimeArgumentType::new(min.unwrap_or(0))))
            }
            _ => {
                return Err(wasmtime::Error::msg(format!(
                    "Unimplemented argument type: {arg_type:?}"
                )));
            }
        };
        self.add(node)
            .map_err(|_| wasmtime::Error::msg("Failed to add argument node"))
    }

    fn then(
        &mut self,
        self_node: Resource<CommandNode>,
        node: Resource<CommandNode>,
    ) -> wasmtime::Result<()> {
        let child = self.take(node)?;
        let parent = self.get_mut(&self_node)?;
        let builder = std::mem::replace(parent, WasmCommandNode::Literal(literal("")));
        *parent = builder.then(child);
        Ok(())
    }

    fn execute_with_handler_id(
        &mut self,
        node: Resource<CommandNode>,
        handler_id: u32,
    ) -> wasmtime::Result<()> {
        let plugin = self
            .plugin
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| wasmtime::Error::msg("Plugin dropped"))?;
        let server = self
            .server
            .clone()
            .ok_or_else(|| wasmtime::Error::msg("Server not initialized"))?;

        let executor = WasmCommandExecutor {
            handler_id,
            plugin,
            server,
        };
        let resource = self.get_mut(&node)?;
        let builder = std::mem::replace(resource, WasmCommandNode::Literal(literal("")));
        *resource = builder.executes(executor);
        Ok(())
    }

    fn suggest_with_handler_id(
        &mut self,
        node: Resource<CommandNode>,
        handler_id: u32,
    ) -> wasmtime::Result<()> {
        let plugin = self
            .plugin
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| wasmtime::Error::msg("Plugin dropped"))?;
        let server = self
            .server
            .clone()
            .ok_or_else(|| wasmtime::Error::msg("Server not initialized"))?;

        let provider = WasmCommandSuggestionProvider {
            handler_id,
            plugin,
            server,
        };
        let resource = self.get_mut(&node)?;
        let builder = std::mem::replace(resource, WasmCommandNode::Literal(literal("")));
        *resource = builder.suggests(provider);
        Ok(())
    }

    fn require_with_handler_id(
        &mut self,
        _node: Resource<CommandNode>,
        _handler_id: u32,
    ) -> wasmtime::Result<()> {
        Err(wasmtime::Error::msg(
            "require_with_handler_id not implemented",
        ))
    }

    fn drop(&mut self, rep: Resource<CommandNode>) -> wasmtime::Result<()> {
        self.drop(rep)
    }
}

#[expect(clippy::too_many_lines)]
const fn map_util_locale_to_wit(locale: vultrite_util::translation::Locale) -> Locale {
    match locale {
        vultrite_util::translation::Locale::AfZa => Locale::AfZa,
        vultrite_util::translation::Locale::ArSa => Locale::ArSa,
        vultrite_util::translation::Locale::AstEs => Locale::AstEs,
        vultrite_util::translation::Locale::AzAz => Locale::AzAz,
        vultrite_util::translation::Locale::BaRu => Locale::BaRu,
        vultrite_util::translation::Locale::Bar => Locale::Bar,
        vultrite_util::translation::Locale::BeBy => Locale::BeBy,
        vultrite_util::translation::Locale::BgBg => Locale::BgBg,
        vultrite_util::translation::Locale::BrFr => Locale::BrFr,
        vultrite_util::translation::Locale::Brb => Locale::Brb,
        vultrite_util::translation::Locale::BsBa => Locale::BsBa,
        vultrite_util::translation::Locale::CaEs => Locale::CaEs,
        vultrite_util::translation::Locale::CsCz => Locale::CsCz,
        vultrite_util::translation::Locale::CyGb => Locale::CyGb,
        vultrite_util::translation::Locale::DaDk => Locale::DaDk,
        vultrite_util::translation::Locale::DeAt => Locale::DeAt,
        vultrite_util::translation::Locale::DeCh => Locale::DeCh,
        vultrite_util::translation::Locale::DeDe => Locale::DeDe,
        vultrite_util::translation::Locale::ElGr => Locale::ElGr,
        vultrite_util::translation::Locale::EnAu => Locale::EnAu,
        vultrite_util::translation::Locale::EnCa => Locale::EnCa,
        vultrite_util::translation::Locale::EnGb => Locale::EnGb,
        vultrite_util::translation::Locale::EnNz => Locale::EnNz,
        vultrite_util::translation::Locale::EnPt => Locale::EnPt,
        vultrite_util::translation::Locale::EnUd => Locale::EnUd,
        vultrite_util::translation::Locale::EnUs => Locale::EnUs,
        vultrite_util::translation::Locale::Enp => Locale::Enp,
        vultrite_util::translation::Locale::Enws => Locale::Enws,
        vultrite_util::translation::Locale::EoUy => Locale::EoUy,
        vultrite_util::translation::Locale::EsAr => Locale::EsAr,
        vultrite_util::translation::Locale::EsCl => Locale::EsCl,
        vultrite_util::translation::Locale::EsEc => Locale::EsEc,
        vultrite_util::translation::Locale::EsEs => Locale::EsEs,
        vultrite_util::translation::Locale::EsMx => Locale::EsMx,
        vultrite_util::translation::Locale::EsUy => Locale::EsUy,
        vultrite_util::translation::Locale::EsVe => Locale::EsVe,
        vultrite_util::translation::Locale::Esan => Locale::Esan,
        vultrite_util::translation::Locale::EtEe => Locale::EtEe,
        vultrite_util::translation::Locale::EuEs => Locale::EuEs,
        vultrite_util::translation::Locale::FaIr => Locale::FaIr,
        vultrite_util::translation::Locale::FiFi => Locale::FiFi,
        vultrite_util::translation::Locale::FilPh => Locale::FilPh,
        vultrite_util::translation::Locale::FoFo => Locale::FoFo,
        vultrite_util::translation::Locale::FrCa => Locale::FrCa,
        vultrite_util::translation::Locale::FrFr => Locale::FrFr,
        vultrite_util::translation::Locale::FraDe => Locale::FraDe,
        vultrite_util::translation::Locale::FurIt => Locale::FurIt,
        vultrite_util::translation::Locale::FyNl => Locale::FyNl,
        vultrite_util::translation::Locale::GaIe => Locale::GaIe,
        vultrite_util::translation::Locale::GdGb => Locale::GdGb,
        vultrite_util::translation::Locale::GlEs => Locale::GlEs,
        vultrite_util::translation::Locale::HawUs => Locale::HawUs,
        vultrite_util::translation::Locale::HeIl => Locale::HeIl,
        vultrite_util::translation::Locale::HiIn => Locale::HiIn,
        vultrite_util::translation::Locale::HrHr => Locale::HrHr,
        vultrite_util::translation::Locale::HuHu => Locale::HuHu,
        vultrite_util::translation::Locale::HyAm => Locale::HyAm,
        vultrite_util::translation::Locale::IdId => Locale::IdId,
        vultrite_util::translation::Locale::IgNg => Locale::IgNg,
        vultrite_util::translation::Locale::IoEn => Locale::IoEn,
        vultrite_util::translation::Locale::IsIs => Locale::IsIs,
        vultrite_util::translation::Locale::Isv => Locale::Isv,
        vultrite_util::translation::Locale::ItIt => Locale::ItIt,
        vultrite_util::translation::Locale::JaJp => Locale::JaJp,
        vultrite_util::translation::Locale::JboEn => Locale::JboEn,
        vultrite_util::translation::Locale::KaGe => Locale::KaGe,
        vultrite_util::translation::Locale::KkKz => Locale::KkKz,
        vultrite_util::translation::Locale::KnIn => Locale::KnIn,
        vultrite_util::translation::Locale::KoKr => Locale::KoKr,
        vultrite_util::translation::Locale::Ksh => Locale::Ksh,
        vultrite_util::translation::Locale::KwGb => Locale::KwGb,
        vultrite_util::translation::Locale::LaLa => Locale::LaLa,
        vultrite_util::translation::Locale::LbLu => Locale::LbLu,
        vultrite_util::translation::Locale::LiLi => Locale::LiLi,
        vultrite_util::translation::Locale::Lmo => Locale::Lmo,
        vultrite_util::translation::Locale::LoLa => Locale::LoLa,
        vultrite_util::translation::Locale::LolUs => Locale::LolUs,
        vultrite_util::translation::Locale::LtLt => Locale::LtLt,
        vultrite_util::translation::Locale::LvLv => Locale::LvLv,
        vultrite_util::translation::Locale::Lzh => Locale::Lzh,
        vultrite_util::translation::Locale::MkMk => Locale::MkMk,
        vultrite_util::translation::Locale::MnMn => Locale::MnMn,
        vultrite_util::translation::Locale::MsMy => Locale::MsMy,
        vultrite_util::translation::Locale::MtMt => Locale::MtMt,
        vultrite_util::translation::Locale::Nah => Locale::Nah,
        vultrite_util::translation::Locale::NdsDe => Locale::NdsDe,
        vultrite_util::translation::Locale::NlBe => Locale::NlBe,
        vultrite_util::translation::Locale::NlNl => Locale::NlNl,
        vultrite_util::translation::Locale::NnNo => Locale::NnNo,
        vultrite_util::translation::Locale::NoNo => Locale::NoNo,
        vultrite_util::translation::Locale::OcFr => Locale::OcFr,
        vultrite_util::translation::Locale::Ovd => Locale::Ovd,
        vultrite_util::translation::Locale::PlPl => Locale::PlPl,
        vultrite_util::translation::Locale::PtBr => Locale::PtBr,
        vultrite_util::translation::Locale::PtPt => Locale::PtPt,
        vultrite_util::translation::Locale::QyaAa => Locale::QyaAa,
        vultrite_util::translation::Locale::RoRo => Locale::RoRo,
        vultrite_util::translation::Locale::Rpr => Locale::Rpr,
        vultrite_util::translation::Locale::RuRu => Locale::RuRu,
        vultrite_util::translation::Locale::RyUa => Locale::RyUa,
        vultrite_util::translation::Locale::SahSah => Locale::SahSah,
        vultrite_util::translation::Locale::SeNo => Locale::SeNo,
        vultrite_util::translation::Locale::SkSk => Locale::SkSk,
        vultrite_util::translation::Locale::SlSi => Locale::SlSi,
        vultrite_util::translation::Locale::SoSo => Locale::SoSo,
        vultrite_util::translation::Locale::SqAl => Locale::SqAl,
        vultrite_util::translation::Locale::SrCs => Locale::SrCs,
        vultrite_util::translation::Locale::SrSp => Locale::SrSp,
        vultrite_util::translation::Locale::SvSe => Locale::SvSe,
        vultrite_util::translation::Locale::Sxu => Locale::Sxu,
        vultrite_util::translation::Locale::Szl => Locale::Szl,
        vultrite_util::translation::Locale::TaIn => Locale::TaIn,
        vultrite_util::translation::Locale::ThTh => Locale::ThTh,
        vultrite_util::translation::Locale::TlPh => Locale::TlPh,
        vultrite_util::translation::Locale::TlhAa => Locale::TlhAa,
        vultrite_util::translation::Locale::Tok => Locale::Tok,
        vultrite_util::translation::Locale::TrTr => Locale::TrTr,
        vultrite_util::translation::Locale::TtRu => Locale::TtRu,
        vultrite_util::translation::Locale::UkUa => Locale::UkUa,
        vultrite_util::translation::Locale::ValEs => Locale::ValEs,
        vultrite_util::translation::Locale::VecIt => Locale::VecIt,
        vultrite_util::translation::Locale::ViVn => Locale::ViVn,
        vultrite_util::translation::Locale::YiDe => Locale::YiDe,
        vultrite_util::translation::Locale::YoNg => Locale::YoNg,
        vultrite_util::translation::Locale::ZhCn => Locale::ZhCn,
        vultrite_util::translation::Locale::ZhHk => Locale::ZhHk,
        vultrite_util::translation::Locale::ZhTw => Locale::ZhTw,
        vultrite_util::translation::Locale::ZlmArab => Locale::ZlmArab,
    }
}
