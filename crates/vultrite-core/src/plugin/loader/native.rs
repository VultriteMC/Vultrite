use std::{
    any::Any,
    ffi::c_void,
    slice,
    sync::{Arc, LazyLock},
};

use libloading::Library;
use vultrite_util::text::TextComponent;
use vultrite_util::text::color::NamedColor;

use crate::{
    command::{
        CommandSender,
        argument_builder::{ArgumentBuilder, argument, command},
        argument_types::client_parsed::MessageArgumentType,
        context::command_context::CommandContext,
        node::{CommandExecutor, CommandExecutorResult},
    },
    entity::player::{Player, TitleMode},
    net::{ClientPlatform, DisconnectReason},
    plugin::{
        BoxFuture, Context, EventPriority, EventRwHandler, PLUGIN_API_VERSION, PluginFuture,
        api::events::player::{
            async_player_pre_login::JavaLoginAuthenticationEvent,
            player_chat::PlayerChatEvent,
            player_command_preprocess::PlayerCommandPreprocessEvent,
            player_join::PlayerJoinEvent,
            player_leave::PlayerLeaveEvent,
            player_move::PlayerMoveEvent,
            player_permission_check::PlayerPermissionCheckEvent,
        },
        loader::{PluginLoadFuture, PluginUnloadFuture},
    },
    server::Server,
};
use vultrite_util::{
    PermissionLvl,
    permission::{Permission, PermissionDefault},
};

use super::{LoaderError, Path, Plugin, PluginLoader, PluginMetadata};

/// ABI-safe static metadata exported by C-ABI native `.dll`/`.so`/`.dylib` plugins (`SERVER_METADATA`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NativeServerPluginMetadata {
    pub name: *const u8,
    pub name_len: usize,
    pub version: *const u8,
    pub version_len: usize,
    pub authors: *const u8,
    pub authors_len: usize,
    pub description: *const u8,
    pub description_len: usize,
}

// SAFETY: Static string pointers in loaded DLL read-only data segment.
unsafe impl Send for NativeServerPluginMetadata {}
unsafe impl Sync for NativeServerPluginMetadata {}

impl NativeServerPluginMetadata {
    unsafe fn str_from_raw<'a>(ptr: *const u8, len: usize) -> &'a str {
        if ptr.is_null() || len == 0 {
            return "";
        }
        let bytes = unsafe { slice::from_raw_parts(ptr, len) };
        std::str::from_utf8(bytes).unwrap_or("")
    }

    fn to_plugin_metadata(&self) -> PluginMetadata {
        let name = unsafe { Self::str_from_raw(self.name, self.name_len) }.to_string();
        let version = unsafe { Self::str_from_raw(self.version, self.version_len) }.to_string();
        let authors = unsafe { Self::str_from_raw(self.authors, self.authors_len) }
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let description =
            unsafe { Self::str_from_raw(self.description, self.description_len) }.to_string();
        PluginMetadata {
            name,
            version,
            authors,
            description,
            dependencies: Vec::new(),
            permissions: Vec::new(),
        }
    }
}

/// Pure C-ABI callbacks a native plugin registers with Vultrite Server.
/// Return `1` from move/chat/command hooks to cancel the event, `0` to allow.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ServerPluginCallbacks {
    pub on_player_join: Option<
        extern "C" fn(
            player: *const c_void,
            name: *const u8,
            name_len: usize,
            uuid: *const u8,
            uuid_len: usize,
            ip: *const u8,
            ip_len: usize,
            online_mode: u8,
            op_level: u8,
        ),
    >,
    pub on_player_leave: Option<extern "C" fn(uuid: *const u8, uuid_len: usize)>,
    pub on_player_move: Option<extern "C" fn(uuid: *const u8, uuid_len: usize) -> u8>,
    pub on_player_chat:
        Option<extern "C" fn(player: *const c_void, uuid: *const u8, uuid_len: usize) -> u8>,
    pub on_player_command: Option<
        extern "C" fn(
            player: *const c_void,
            name: *const u8,
            name_len: usize,
            uuid: *const u8,
            uuid_len: usize,
            ip: *const u8,
            ip_len: usize,
            op_level: u8,
            cmd: *const u8,
            cmd_len: usize,
        ) -> u8,
    >,
}

/// Pure C-ABI host vtable passed from Vultrite Server into `server_plugin_init`.
/// Zero Rust struct layout coupling and zero cross-allocator heap frees!
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ServerPluginHostApi {
    pub ctx: *const c_void,
    pub get_data_folder: extern "C" fn(ctx: *const c_void, out_buf: *mut u8, out_cap: usize) -> usize,
    pub send_title: extern "C" fn(
        player: *const c_void,
        title: *const u8,
        title_len: usize,
        subtitle: *const u8,
        subtitle_len: usize,
        stay_ticks: i32,
    ),
    /// `color`: 0=White, 1=Green, 2=Red, 3=Yellow, 4=Aqua, 5=Gray
    pub send_message:
        extern "C" fn(player: *const c_void, msg: *const u8, msg_len: usize, color: u8),
    pub kick_player: extern "C" fn(player: *const c_void, msg: *const u8, msg_len: usize),
    pub kick_player_by_uuid: extern "C" fn(
        ctx: *const c_void,
        uuid: *const u8,
        uuid_len: usize,
        msg: *const u8,
        msg_len: usize,
    ),
    pub register_callbacks: extern "C" fn(ctx: *const c_void, callbacks: ServerPluginCallbacks),
    pub get_player_locale:
        extern "C" fn(player: *const c_void, out_buf: *mut u8, out_cap: usize) -> usize,
    /// `level`: 0=INFO, 1=WARN, 2=ERROR
    pub log_message: extern "C" fn(ctx: *const c_void, level: u8, msg: *const u8, msg_len: usize),
    /// Registers a command (and comma-separated aliases) in the Minecraft Brigadier command tree
    /// so clients get TAB-autocomplete without "Unknown command" errors.
    pub register_command: extern "C" fn(
        ctx: *const c_void,
        name: *const u8,
        name_len: usize,
        desc: *const u8,
        desc_len: usize,
        aliases: *const u8,
        aliases_len: usize,
        op_only: u8,
    ),
}

// SAFETY: Host API pointers are static function pointers + opaque Context pointer managed by server.
unsafe impl Send for ServerPluginHostApi {}
unsafe impl Sync for ServerPluginHostApi {}

fn color_from_u8(code: u8) -> NamedColor {
    match code {
        1 => NamedColor::Green,
        2 => NamedColor::Red,
        3 => NamedColor::Yellow,
        4 => NamedColor::Aqua,
        5 => NamedColor::Gray,
        _ => NamedColor::White,
    }
}

extern "C" fn host_get_data_folder(ctx: *const c_void, out_buf: *mut u8, out_cap: usize) -> usize {
    if ctx.is_null() || out_buf.is_null() || out_cap == 0 {
        return 0;
    }
    let ctx = unsafe { &*(ctx.cast::<Context>()) };
    let folder = ctx.get_data_folder();
    let s = folder.to_string_lossy();
    let bytes = s.as_bytes();
    let n = bytes.len().min(out_cap);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
    }
    n
}

extern "C" fn host_get_player_locale(
    player: *const c_void,
    out_buf: *mut u8,
    out_cap: usize,
) -> usize {
    if player.is_null() || out_buf.is_null() || out_cap == 0 {
        return 0;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    let locale = player.config.load().locale.clone();
    let bytes = locale.as_bytes();
    let n = bytes.len().min(out_cap);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
    }
    n
}

type ConsoleCommandFn = extern "C" fn(*const u8, usize) -> u8;

#[derive(Clone, Copy)]
struct CAbiCommandExecutor(Option<ConsoleCommandFn>);

impl CommandExecutor for CAbiCommandExecutor {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        if let Some(callback) = self.0
            && matches!(&context.source.output, CommandSender::Console)
        {
            let args = context
                .get_argument::<String>("args")
                .map_or("", String::as_str);
            return Ok(i32::from(callback(args.as_ptr(), args.len())));
        }
        Ok(1)
    }
}

extern "C" fn host_register_command(
    ctx: *const c_void,
    name: *const u8,
    name_len: usize,
    desc: *const u8,
    desc_len: usize,
    aliases: *const u8,
    aliases_len: usize,
    op_only: u8,
) {
    register_native_command(
        ctx, name, name_len, desc, desc_len, aliases, aliases_len, op_only, None,
    );
}

extern "C" fn host_register_console_command(
    ctx: *const c_void,
    name: *const u8,
    name_len: usize,
    desc: *const u8,
    desc_len: usize,
    aliases: *const u8,
    aliases_len: usize,
    op_only: u8,
    callback: ConsoleCommandFn,
) {
    register_native_command(
        ctx, name, name_len, desc, desc_len, aliases, aliases_len, op_only, Some(callback),
    );
}

#[allow(clippy::too_many_arguments)]
fn register_native_command(
    ctx: *const c_void,
    name: *const u8,
    name_len: usize,
    desc: *const u8,
    desc_len: usize,
    aliases: *const u8,
    aliases_len: usize,
    op_only: u8,
    console_callback: Option<ConsoleCommandFn>,
) {
    if ctx.is_null() {
        return;
    }
    let ctx = unsafe { &*(ctx.cast::<Context>()) };
    let name_str = unsafe { NativeServerPluginMetadata::str_from_raw(name, name_len) };
    if name_str.is_empty() {
        return;
    }
    let desc_str = unsafe { NativeServerPluginMetadata::str_from_raw(desc, desc_len) };
    let aliases_str = unsafe { NativeServerPluginMetadata::str_from_raw(aliases, aliases_len) };

    let plugin_name = &ctx.get_metadata().name;
    let perm_node = format!("{plugin_name}:command.{name_str}");
    let default = if op_only != 0 {
        PermissionDefault::Op(PermissionLvl::Four)
    } else {
        PermissionDefault::Allow
    };
    if let Err(err) = ctx.register_permission(Permission::new(&perm_node, desc_str, default)) {
        tracing::warn!("[{plugin_name}] Failed to register permission '{perm_node}': {err}");
    }

    let alias_list: Vec<String> = aliases_str
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != name_str)
        .collect();

    let executor = CAbiCommandExecutor(console_callback);
    let tree = command(name_str.to_string(), desc_str.to_string())
        .executes(executor)
        .then(argument("args", MessageArgumentType).executes(executor));

    if alias_list.is_empty() {
        ctx.register_command(tree, perm_node);
    } else {
        ctx.register_command_with_aliases(tree, &alias_list, perm_node);
    }
}

extern "C" fn host_log_message(ctx: *const c_void, level: u8, msg: *const u8, msg_len: usize) {
    let text = unsafe { NativeServerPluginMetadata::str_from_raw(msg, msg_len) };
    let plugin_name = if ctx.is_null() {
        "Plugin"
    } else {
        let ctx = unsafe { &*(ctx.cast::<Context>()) };
        ctx.get_metadata().name.as_str()
    };
    match level {
        1 => tracing::warn!("[{plugin_name}] {text}"),
        2 => tracing::error!("[{plugin_name}] {text}"),
        _ => tracing::info!("[{plugin_name}] {text}"),
    }
}

extern "C" fn host_send_title(
    player: *const c_void,
    title: *const u8,
    title_len: usize,
    subtitle: *const u8,
    subtitle_len: usize,
    stay_ticks: i32,
) {
    if player.is_null() {
        return;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    let title_str = unsafe { NativeServerPluginMetadata::str_from_raw(title, title_len) };
    let sub_str = unsafe { NativeServerPluginMetadata::str_from_raw(subtitle, subtitle_len) };
    let t = TextComponent::text(title_str.to_string())
        .color_named(NamedColor::Green)
        .bold();
    let s = TextComponent::text(sub_str.to_string()).color_named(NamedColor::Gray);
    show_plugin_title(player, &t, &s, stay_ticks);
}

extern "C" fn host_send_title_components(
    player: *const c_void,
    title: *const u8,
    title_len: usize,
    subtitle: *const u8,
    subtitle_len: usize,
    stay_ticks: i32,
) -> u8 {
    if player.is_null() {
        return 0;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    let title = unsafe { NativeServerPluginMetadata::str_from_raw(title, title_len) };
    let subtitle = unsafe { NativeServerPluginMetadata::str_from_raw(subtitle, subtitle_len) };
    let (Ok(title), Ok(subtitle)) = (
        serde_json::from_str::<TextComponent>(title),
        serde_json::from_str::<TextComponent>(subtitle),
    ) else {
        return 0;
    };
    show_plugin_title(player, &title, &subtitle, stay_ticks);
    1
}

fn show_plugin_title(player: &Player, title: &TextComponent, subtitle: &TextComponent, stay_ticks: i32) {
    player.send_title_animation(10, stay_ticks, 10);
    player.show_title(title, &TitleMode::Title);
    player.show_title(subtitle, &TitleMode::SubTitle);
}

extern "C" fn host_send_message(player: *const c_void, msg: *const u8, msg_len: usize, color: u8) {
    if player.is_null() {
        return;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    let msg_str = unsafe { NativeServerPluginMetadata::str_from_raw(msg, msg_len) };
    player.send_system_message(
        &TextComponent::text(msg_str.to_string()).color_named(color_from_u8(color)),
    );
}

/// Sends a JSON text component to Java chat. Returns 0 when the component cannot be sent.
extern "C" fn host_send_java_chat_component(
    player: *const c_void,
    json: *const u8,
    json_len: usize,
) -> u8 {
    if player.is_null() {
        return 0;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    if !matches!(player.client.as_ref(), ClientPlatform::Java(_)) {
        return 0;
    }
    let json = unsafe { NativeServerPluginMetadata::str_from_raw(json, json_len) };
    let Ok(component) = serde_json::from_str::<TextComponent>(json) else {
        return 0;
    };
    player.send_system_message(&component);
    1
}

extern "C" fn host_send_action_bar(
    ctx: *const c_void,
    player_address: usize,
    uuid: *const u8,
    uuid_len: usize,
    msg: *const u8,
    msg_len: usize,
    color: u8,
) {
    if ctx.is_null() {
        return;
    }
    let ctx = unsafe { &*(ctx.cast::<Context>()) };
    let uuid = unsafe { NativeServerPluginMetadata::str_from_raw(uuid, uuid_len) };
    // Compare with the live player; the original handle may have gone stale.
    if let Ok(uuid) = uuid::Uuid::parse_str(uuid)
        && let Some(player) = ctx.server.get_player_by_uuid(uuid)
        && std::ptr::from_ref(player.as_ref()) as usize == player_address
    {
        let msg = unsafe { NativeServerPluginMetadata::str_from_raw(msg, msg_len) };
        let component = TextComponent::text(msg.to_string()).color_named(color_from_u8(color));
        player.show_title(&component, &TitleMode::ActionBar);
    }
}

// Native player auth API v1: 0 other edition, 1 Xbox-verified Bedrock.
// Call only with the borrowed player handle during a native player callback.
extern "C" fn host_get_bedrock_auth(player: *const c_void) -> u8 {
    if player.is_null() {
        return 0;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    u8::from(player.client.bedrock().is_some())
}

// Call only with the borrowed player handle during a native player callback.
extern "C" fn host_get_java_auth(player: *const c_void) -> u8 {
    if player.is_null() {
        return 0;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    u8::from(
        player
            .client
            .java()
            .is_some_and(|client| client.mojang_authenticated),
    )
}

extern "C" fn host_kick_player(player: *const c_void, msg: *const u8, msg_len: usize) {
    if player.is_null() {
        return;
    }
    let player = unsafe { &*(player.cast::<Player>()) };
    let msg_str = unsafe { NativeServerPluginMetadata::str_from_raw(msg, msg_len) };
    player.kick(
        DisconnectReason::Kicked,
        &TextComponent::text(msg_str.to_string()).color_named(NamedColor::Red),
    );
}

extern "C" fn host_kick_player_by_uuid(
    ctx: *const c_void,
    uuid: *const u8,
    uuid_len: usize,
    msg: *const u8,
    msg_len: usize,
) {
    if ctx.is_null() {
        return;
    }
    let ctx = unsafe { &*(ctx.cast::<Context>()) };
    let uuid_str = unsafe { NativeServerPluginMetadata::str_from_raw(uuid, uuid_len) };
    let msg_str = unsafe { NativeServerPluginMetadata::str_from_raw(msg, msg_len) };
    if let Ok(parsed) = uuid::Uuid::parse_str(uuid_str)
        && let Some(player) = ctx.server.get_player_by_uuid(parsed)
    {
        player.kick(
            DisconnectReason::Kicked,
            &TextComponent::text(msg_str.to_string()).color_named(NamedColor::Red),
        );
    }
}

struct CAbiJoinHandler(
    extern "C" fn(*const c_void, *const u8, usize, *const u8, usize, *const u8, usize, u8, u8),
);
impl EventRwHandler<PlayerJoinEvent> for CAbiJoinHandler {
    fn handle<'a>(
        &'a self,
        server: &'a Arc<Server>,
        event: &'a mut PlayerJoinEvent,
    ) -> BoxFuture<'a, ()> {
        let cb = self.0;
        Box::pin(async move {
            let p = &event.player;
            let name = &p.gameprofile.name;
            let uuid = p.gameprofile.id.to_string();
            let ip = p.client.address().ip().to_string();
            let online_mode = u8::from(server.advanced_config.networking.java.online_mode);
            let op_level = p.permission_lvl.load() as u8;
            cb(
                std::ptr::from_ref(p.as_ref()).cast(),
                name.as_ptr(),
                name.len(),
                uuid.as_ptr(),
                uuid.len(),
                ip.as_ptr(),
                ip.len(),
                online_mode,
                op_level,
            );
        })
    }
}

struct CAbiLeaveHandler(extern "C" fn(*const u8, usize));
impl EventRwHandler<PlayerLeaveEvent> for CAbiLeaveHandler {
    fn handle<'a>(
        &'a self,
        _server: &'a Arc<Server>,
        event: &'a mut PlayerLeaveEvent,
    ) -> BoxFuture<'a, ()> {
        let cb = self.0;
        Box::pin(async move {
            let uuid = event.player.gameprofile.id.to_string();
            cb(uuid.as_ptr(), uuid.len());
        })
    }
}

struct CAbiMoveHandler(extern "C" fn(*const u8, usize) -> u8);
impl EventRwHandler<PlayerMoveEvent> for CAbiMoveHandler {
    fn handle<'a>(
        &'a self,
        _server: &'a Arc<Server>,
        event: &'a mut PlayerMoveEvent,
    ) -> BoxFuture<'a, ()> {
        let cb = self.0;
        Box::pin(async move {
            let uuid = event.player.gameprofile.id.to_string();
            if cb(uuid.as_ptr(), uuid.len()) != 0 {
                event.cancelled = true;
            }
        })
    }
}

struct CAbiChatHandler(extern "C" fn(*const c_void, *const u8, usize) -> u8);
impl EventRwHandler<PlayerChatEvent> for CAbiChatHandler {
    fn handle<'a>(
        &'a self,
        _server: &'a Arc<Server>,
        event: &'a mut PlayerChatEvent,
    ) -> BoxFuture<'a, ()> {
        let cb = self.0;
        Box::pin(async move {
            let uuid = event.player.gameprofile.id.to_string();
            if cb(
                std::ptr::from_ref(event.player.as_ref()).cast(),
                uuid.as_ptr(),
                uuid.len(),
            ) != 0
            {
                event.cancelled = true;
            }
        })
    }
}

struct CAbiCommandHandler(
    extern "C" fn(
        *const c_void,
        *const u8,
        usize,
        *const u8,
        usize,
        *const u8,
        usize,
        u8,
        *const u8,
        usize,
    ) -> u8,
    String,
);
impl EventRwHandler<PlayerCommandPreprocessEvent> for CAbiCommandHandler {
    fn handle<'a>(
        &'a self,
        server: &'a Arc<Server>,
        event: &'a mut PlayerCommandPreprocessEvent,
    ) -> BoxFuture<'a, ()> {
        let cb = self.0;
        Box::pin(async move {
            let p = &event.player;
            let command = event.command.split_whitespace().next().unwrap_or("");
            let dispatcher = server.command_dispatcher.load_full();
            let command = if dispatcher.has_command(command) {
                command
            } else {
                command.strip_prefix('/').unwrap_or(command)
            };
            let primary = dispatcher.primary_command_name(command);
            if let Some(id) = dispatcher.tree.get(&primary)
                && dispatcher.tree[id].meta.source.as_deref() == Some(self.1.as_str())
                && (dispatcher.is_disabled(command)
                    || dispatcher.is_disabled(&primary)
                    || !dispatcher.tree[id]
                        .owned
                        .requirements
                        .evaluate(&p.get_command_source(server)))
            {
                return;
            }

            let name = &p.gameprofile.name;
            let uuid = p.gameprofile.id.to_string();
            let ip = p.client.address().ip().to_string();
            let op_level = p.permission_lvl.load() as u8;
            let cmd = &event.command;
            if cb(
                std::ptr::from_ref(p.as_ref()).cast(),
                name.as_ptr(),
                name.len(),
                uuid.as_ptr(),
                uuid.len(),
                ip.as_ptr(),
                ip.len(),
                op_level,
                cmd.as_ptr(),
                cmd.len(),
            ) != 0
            {
                event.cancelled = true;
            }
        })
    }
}

extern "C" fn host_register_callbacks(ctx: *const c_void, callbacks: ServerPluginCallbacks) {
    if ctx.is_null() {
        return;
    }
    let ctx = unsafe { &*(ctx.cast::<Context>()) };
    if let Some(cb) = callbacks.on_player_join {
        ctx.register_event_blocking(Arc::new(CAbiJoinHandler(cb)), EventPriority::Normal);
    }
    if let Some(cb) = callbacks.on_player_leave {
        ctx.register_event_blocking(Arc::new(CAbiLeaveHandler(cb)), EventPriority::Normal);
    }
    if let Some(cb) = callbacks.on_player_move {
        ctx.register_event_blocking(Arc::new(CAbiMoveHandler(cb)), EventPriority::Highest);
    }
    if let Some(cb) = callbacks.on_player_chat {
        ctx.register_event_blocking(Arc::new(CAbiChatHandler(cb)), EventPriority::Highest);
    }
    if let Some(cb) = callbacks.on_player_command {
        ctx.register_event_blocking(
            Arc::new(CAbiCommandHandler(cb, ctx.get_metadata().name.clone())),
            EventPriority::Highest,
        );
    }
}

// Optional, versioned exports preserve the layout of the host table.
type SendJavaChatComponentFn = extern "C" fn(*const c_void, *const u8, usize) -> u8;
type NativeChatInitFn = extern "C" fn(SendJavaChatComponentFn);
type SendTitleComponentsFn =
    extern "C" fn(*const c_void, *const u8, usize, *const u8, usize, i32) -> u8;
type NativeTitleInitFn = extern "C" fn(SendTitleComponentsFn);
type SendActionBarFn =
    extern "C" fn(*const c_void, usize, *const u8, usize, *const u8, usize, u8);
type NativeActionBarInitFn = extern "C" fn(SendActionBarFn);
type NativePlayerAuthInitFn = extern "C" fn(extern "C" fn(*const c_void) -> u8);
type NativeJavaLoginInitFn = extern "C" fn(u8, extern "C" fn(*const c_void) -> u8);
type NativeJavaLoginRequireAuthFn = extern "C" fn(*const u8, usize, *const u8, usize) -> u8;
type RegisterConsoleCommandFn = extern "C" fn(
    *const c_void,
    *const u8,
    usize,
    *const u8,
    usize,
    *const u8,
    usize,
    u8,
    ConsoleCommandFn,
);
type NativeConsoleInitFn = extern "C" fn(RegisterConsoleCommandFn);
type NativePermissionCheckFn = extern "C" fn(*const u8, usize, *const u8, usize, u8) -> u8;
type RefreshCommandsFn = extern "C" fn(*const c_void, *const u8, usize);
type NativePermissionInitFn = extern "C" fn(*const c_void, RefreshCommandsFn);

struct CAbiPermissionHandler(NativePermissionCheckFn);

struct CAbiJavaLoginHandler(NativeJavaLoginRequireAuthFn);

impl EventRwHandler<JavaLoginAuthenticationEvent> for CAbiJavaLoginHandler {
    fn handle<'a>(
        &'a self,
        _server: &'a Arc<Server>,
        event: &'a mut JavaLoginAuthenticationEvent,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if !event.require_mojang_auth {
                let name = &event.player_name;
                let ip = event.ip_address.ip().to_string();
                event.require_mojang_auth =
                    (self.0)(name.as_ptr(), name.len(), ip.as_ptr(), ip.len()) != 0;
            }
        })
    }
}

impl EventRwHandler<PlayerPermissionCheckEvent> for CAbiPermissionHandler {
    fn handle<'a>(
        &'a self,
        _server: &'a Arc<Server>,
        event: &'a mut PlayerPermissionCheckEvent,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let uuid = event.player.gameprofile.id.hyphenated();
            let mut buffer = uuid::Uuid::encode_buffer();
            let uuid = uuid.encode_lower(&mut buffer);
            let permission = &event.permission;
            match (self.0)(
                uuid.as_ptr(),
                uuid.len(),
                permission.as_ptr(),
                permission.len(),
                u8::from(event.result),
            ) {
                1 => event.result = true,
                2 => event.result = false,
                _ => {}
            }
        })
    }
}

#[cfg(test)]
mod permission_tests {
    use super::*;
    use crate::entity::ai::test_support;
    use vultrite_data::dimension::Dimension;

    extern "C" fn check(
        _uuid: *const u8,
        _uuid_len: usize,
        node: *const u8,
        node_len: usize,
        _current: u8,
    ) -> u8 {
        // The host passes a permission string valid for this callback.
        match unsafe { slice::from_raw_parts(node, node_len) } {
            b"minecraft:command.teleport" => 1,
            b"vultrite:command.tps" => 2,
            _ => 0,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn native_permission_provider_grants_alias_and_denies_operator_command()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let server = test_support::server(&dir).await?;
        let world = server.get_world_from_dimension(&Dimension::OVERWORLD);
        let (player, _peer) = test_support::java_sound_recipient(&server, &world, "PermissionTest")?;
        let dispatcher = server.command_dispatcher.load_full();
        player.permission_lvl.store(PermissionLvl::Zero);
        let source = player.get_command_source(&server);
        let alias = dispatcher.tree.get("tp").ok_or("missing tp alias")?;
        let teleport = dispatcher.tree.get("teleport").ok_or("missing teleport")?;
        let tps = dispatcher.tree.get("tps").ok_or("missing tps")?;
        assert!(!dispatcher.tree[alias].owned.requirements.evaluate(&source));
        assert!(player.has_permission_at_level(&server, "vultrite:command.tps", PermissionLvl::Four));

        server.plugin_manager.register_blocking(
            Arc::new(CAbiPermissionHandler(check)), EventPriority::Highest, None,
        );
        assert!(dispatcher.tree[alias].owned.requirements.evaluate(&source));
        assert!(dispatcher.tree[teleport].owned.requirements.evaluate(&source));
        assert_eq!(player.permission_lvl.load(), PermissionLvl::Zero);

        player.permission_lvl.store(PermissionLvl::Four);
        assert!(!dispatcher.tree[tps].owned.requirements.evaluate(&source));
        Ok(())
    }
}

extern "C" fn host_refresh_commands(ctx: *const c_void, uuid: *const u8, uuid_len: usize) {
    if ctx.is_null() {
        return;
    }
    let player = if uuid.is_null() && uuid_len == 0 {
        None
    } else {
        let uuid = unsafe { NativeServerPluginMetadata::str_from_raw(uuid, uuid_len) };
        let Ok(uuid) = uuid::Uuid::parse_str(uuid) else {
            return;
        };
        Some(uuid)
    };
    // The native host's existing, retained Arc owns this pointer.
    let context = unsafe {
        Arc::increment_strong_count(ctx.cast::<Context>());
        Arc::from_raw(ctx.cast::<Context>())
    };
    context.schedule_command_refresh(player);
}

type NativeServerInitFn = extern "C" fn(ServerPluginHostApi) -> i32;
type NativeServerUnloadFn = extern "C" fn();

struct NativeCAbiPlugin {
    init_fn: NativeServerInitFn,
    unload_fn: Option<NativeServerUnloadFn>,
    chat_init: Option<NativeChatInitFn>,
    title_init: Option<NativeTitleInitFn>,
    action_bar_init: Option<NativeActionBarInitFn>,
    player_auth_init: Option<NativePlayerAuthInitFn>,
    java_login_init: Option<NativeJavaLoginInitFn>,
    java_login_require_auth: Option<NativeJavaLoginRequireAuthFn>,
    console_init: Option<NativeConsoleInitFn>,
    permission_check: Option<NativePermissionCheckFn>,
    permission_init: Option<NativePermissionInitFn>,
}

// SAFETY: Function pointers exported by a loaded dynamic library are safe to store & invoke.
unsafe impl Send for NativeCAbiPlugin {}
unsafe impl Sync for NativeCAbiPlugin {}

impl Plugin for NativeCAbiPlugin {
    fn on_load(&self, server: Arc<Context>) -> PluginFuture<'_, Result<(), String>> {
        let init_fn = self.init_fn;
        let chat_init = self.chat_init;
        let title_init = self.title_init;
        let action_bar_init = self.action_bar_init;
        let player_auth_init = self.player_auth_init;
        let java_login_init = self.java_login_init;
        let java_login_require_auth = self.java_login_require_auth;
        let console_init = self.console_init;
        let permission_check = self.permission_check;
        let permission_init = self.permission_init;
        Box::pin(async move {
            let plugin_name = server.get_metadata().name.clone();
            let plugin_version = server.get_metadata().version.clone();
            tracing::info!("[{plugin_name}] Enabling {plugin_name} v{plugin_version}...");
            let started = std::time::Instant::now();

            // Keep Context alive for the duration of the server so opaque `ctx` pointer stays valid.
            let ctx_ptr = Arc::into_raw(server.clone()).cast::<c_void>();
            let api = ServerPluginHostApi {
                ctx: ctx_ptr,
                get_data_folder: host_get_data_folder,
                send_title: host_send_title,
                send_message: host_send_message,
                kick_player: host_kick_player,
                kick_player_by_uuid: host_kick_player_by_uuid,
                register_callbacks: host_register_callbacks,
                get_player_locale: host_get_player_locale,
                log_message: host_log_message,
                register_command: host_register_command,
            };
            if let Some(init) = chat_init {
                init(host_send_java_chat_component);
            }
            if let Some(init) = title_init {
                init(host_send_title_components);
            }
            if let Some(init) = action_bar_init {
                init(host_send_action_bar);
            }
            if let Some(init) = player_auth_init {
                init(host_get_bedrock_auth);
            }
            if let Some(init) = java_login_init {
                let encryption = server.server.advanced_config.networking.java.encryption;
                init(
                    u8::from(encryption && java_login_require_auth.is_some()),
                    host_get_java_auth,
                );
            }
            if let Some(init) = console_init {
                init(host_register_console_command);
            }
            let code = init_fn(api);
            let elapsed_ms = started.elapsed().as_millis();
            if code == 0 {
                if let Some(require_auth) = java_login_require_auth {
                    server.register_event_blocking(
                        Arc::new(CAbiJavaLoginHandler(require_auth)),
                        EventPriority::Normal,
                    );
                }
                if let Some(init) = permission_init {
                    init(ctx_ptr, host_refresh_commands);
                }
                if let Some(check) = permission_check {
                    server.register_event_blocking(
                        Arc::new(CAbiPermissionHandler(check)),
                        EventPriority::Highest,
                    );
                    server.schedule_command_refresh(None);
                }
                tracing::info!(
                    "[{plugin_name}] Enabled {plugin_name} v{plugin_version} ({elapsed_ms}ms)"
                );
                Ok(())
            } else {
                tracing::error!(
                    "[{plugin_name}] Failed to enable {plugin_name} v{plugin_version} (exit code {code})"
                );
                Err(format!("Native C-ABI plugin server_plugin_init returned {code}"))
            }
        })
    }

    fn on_unload(&self, _server: Arc<Context>) -> PluginFuture<'_, Result<(), String>> {
        let unload_fn = self.unload_fn;
        Box::pin(async move {
            if let Some(f) = unload_fn {
                f();
            }
            Ok(())
        })
    }
}

pub struct NativePluginLoader;

impl PluginLoader for NativePluginLoader {
    fn load<'a>(&'a self, path: &'a Path) -> PluginLoadFuture<'a> {
        Box::pin(async {
            let path = path.to_owned();

            // SAFETY: Loading dynamic library from path configured by server administrator.
            let library = unsafe { Library::new(&path) }
                .map_err(|e| LoaderError::LibraryLoad(e.to_string()))?;

            let plugin_api_version = unsafe {
                match library.get::<*const u32>(b"VULTRITE_API_VERSION\0") {
                    Ok(symbol) => **symbol,
                    Err(_) => return Err(LoaderError::ApiVersionMissing),
                }
            };

            if plugin_api_version != PLUGIN_API_VERSION {
                return Err(LoaderError::ApiVersionMismatch {
                    plugin_version: plugin_api_version,
                    server_version: PLUGIN_API_VERSION,
                });
            }

            // Preferred pure C-ABI path (`SERVER_METADATA` + `server_plugin_init`):
            // Zero Rust struct layout coupling, zero cross-allocator heap corruption!
            let c_abi_meta = unsafe {
                library
                    .get::<*const NativeServerPluginMetadata>(b"SERVER_METADATA\0")
                    .ok()
                    .map(|s| (**s).to_plugin_metadata())
            };
            let c_abi_init = unsafe {
                library
                    .get::<NativeServerInitFn>(b"server_plugin_init\0")
                    .ok()
                    .map(|s| *s)
            };

            if let (Some(metadata), Some(init_fn)) = (c_abi_meta, c_abi_init) {
                let unload_fn = unsafe {
                    library
                        .get::<NativeServerUnloadFn>(b"server_plugin_unload\0")
                        .ok()
                        .map(|s| *s)
                };
                let chat_init = unsafe {
                    library
                        .get::<NativeChatInitFn>(b"server_plugin_init_chat_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let title_init = unsafe {
                    library
                        .get::<NativeTitleInitFn>(b"server_plugin_init_title_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let action_bar_init = unsafe {
                    library
                        .get::<NativeActionBarInitFn>(b"server_plugin_init_action_bar_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let player_auth_init = unsafe {
                    library
                        .get::<NativePlayerAuthInitFn>(b"server_plugin_init_player_auth_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let java_login_init = unsafe {
                    library
                        .get::<NativeJavaLoginInitFn>(b"server_plugin_init_java_login_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let java_login_require_auth = unsafe {
                    library
                        .get::<NativeJavaLoginRequireAuthFn>(b"server_plugin_require_java_auth_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let console_init = unsafe {
                    library
                        .get::<NativeConsoleInitFn>(b"server_plugin_init_console_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let permission_check = unsafe {
                    library
                        .get::<NativePermissionCheckFn>(b"server_plugin_permission_check_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let permission_init = unsafe {
                    library
                        .get::<NativePermissionInitFn>(b"server_plugin_init_permission_api_v1\0")
                        .ok()
                        .map(|symbol| *symbol)
                };
                let plugin: Arc<dyn Plugin> = Arc::new(NativeCAbiPlugin {
                    init_fn,
                    unload_fn,
                    chat_init,
                    title_init,
                    action_bar_init,
                    player_auth_init,
                    java_login_init,
                    java_login_require_auth,
                    console_init,
                    permission_check,
                    permission_init,
                });
                return Ok((
                    plugin,
                    metadata,
                    Box::new(library) as Box<dyn Any + Send + Sync>,
                ));
            }

            // Legacy Rust-ABI fallback
            let metadata = unsafe {
                let metadata = library
                    .get::<*const LazyLock<PluginMetadata>>(b"METADATA\0")
                    .map_err(|_| LoaderError::MetadataMissing)?;
                (**metadata).clone()
            };

            let plugin_factory = unsafe {
                library
                    .get::<fn() -> Box<dyn Plugin>>(b"plugin\0")
                    .map_err(|_| LoaderError::EntrypointMissing)?
            };

            Ok((
                Arc::from(plugin_factory()),
                metadata,
                Box::new(library) as Box<dyn Any + Send + Sync>,
            ))
        })
    }

    fn can_load(&self, path: &Path) -> bool {
        let ext = path.extension().unwrap_or_default();

        if cfg!(target_os = "windows") {
            ext.eq_ignore_ascii_case("dll")
        } else if cfg!(target_os = "macos") {
            ext.eq_ignore_ascii_case("dylib")
        } else {
            ext.eq_ignore_ascii_case("so")
        }
    }

    fn unload(&self, data: Box<dyn Any + Send + Sync>) -> PluginUnloadFuture<'_> {
        Box::pin(async {
            data.downcast::<Library>()
                .map_or(Err(LoaderError::InvalidLoaderData), |library| {
                    drop(library);
                    Ok(())
                })
        })
    }

    /// Windows specific issue: Windows locks DLLs, so we must indicate they cannot be unloaded.
    fn can_unload(&self) -> bool {
        !cfg!(target_os = "windows")
    }

    fn binding_language(&self, _data: &(dyn Any + Send + Sync)) -> Option<String> {
        Some("native".to_string())
    }
}
