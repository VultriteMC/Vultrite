use vultrite_macros::{Event, cancellable};
use vultrite_util::text::TextComponent;
use std::net::SocketAddr;
use uuid::Uuid;

/// An asynchronous event that occurs when a connection attempts to pre-login.
#[cancellable]
#[derive(Event, Clone)]
pub struct AsyncPlayerPreLoginEvent {
    /// The player username.
    pub player_name: String,

    /// The player unique ID.
    pub player_uuid: Uuid,

    /// The remote IP address.
    pub ip_address: SocketAddr,

    /// The kick message if the connection is rejected.
    pub kick_message: TextComponent,
}

/// Allows a plugin to require Mojang authentication for a Java connection
/// when the server's global online mode is disabled.
#[derive(Event, Clone)]
pub struct JavaLoginAuthenticationEvent {
    pub player_name: String,
    pub ip_address: SocketAddr,
    pub require_mojang_auth: bool,
}
