use serde::{Deserialize, Serialize};

/// Configuration for proxy support.
///
/// Allows integration with proxy servers like **Vultrite Proxy**, `HAProxy`, Velocity, `BungeeCord`, and `Vine`.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct ProxyConfig {
    /// Whether proxy support is enabled.
    ///
    /// Note: Enabling any specific proxy section below (`vultrite_proxy`, `velocity`, `bungeecord`,
    /// or `vine`) also enforces proxy-only connections automatically.
    pub enabled: bool,
    /// Configuration for **Vultrite Proxy** integration (HMAC-SHA256 modern forwarding).
    pub vultrite_proxy: VultriteProxyConfig,
    /// Configuration for `HAProxy` PROXY protocol integration.
    pub haproxy: HAProxyConfig,
    /// Configuration for Velocity proxy integration.
    pub velocity: VelocityConfig,
    /// Configuration for `BungeeCord` proxy integration.
    pub bungeecord: BungeeCordConfig,
    /// Configuration for Vine modern proxy integration with Ed25519 authentication.
    pub vine: VineConfig,
}

impl ProxyConfig {
    /// Returns `true` if the master switch or any login-forwarding proxy backend is enabled.
    #[must_use]
    pub const fn is_any_proxy_active(&self) -> bool {
        self.enabled
            || self.vultrite_proxy.enabled
            || self.velocity.enabled
            || self.bungeecord.enabled
            || self.vine.enabled
    }
}

/// Configuration for **Vultrite Proxy** integration (Velocity Modern Forwarding HMAC-SHA256).
#[derive(Deserialize, Serialize, Default, Clone)]
#[serde(default)]
pub struct VultriteProxyConfig {
    /// Whether Vultrite Proxy forwarding is enabled. Direct connections will be rejected.
    pub enabled: bool,
    /// Shared secret matching `forwarding_secret` in Vultrite Proxy's `proxy.toml`.
    pub secret: String,
}

/// Configuration for `HAProxy` PROXY protocol integration.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct HAProxyConfig {
    /// Whether `HAProxy` PROXY protocol (v1 and v2) support is enabled.
    pub enabled: bool,
}

/// Configuration for `BungeeCord` proxy integration.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct BungeeCordConfig {
    /// Whether `BungeeCord` support is enabled.
    pub enabled: bool,
    /// Shared secret for authenticating connections from the `BungeeCord`
    /// proxy, as provided by the `BungeeGuard` plugin. When set, the forwarded
    /// profile properties must contain a `bungeeguard-token` property holding
    /// this secret, otherwise the connection is rejected. This also blocks
    /// players connecting directly instead of through the proxy.
    pub secret: String,
}

/// Configuration for Velocity proxy integration.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct VelocityConfig {
    /// Whether Velocity support is enabled.
    pub enabled: bool,
    /// Shared secret for authenticating connections from the Velocity proxy.
    pub secret: String,
}

/// Configuration for Vine proxy integration with Ed25519 authentication and replay protection.
#[derive(Deserialize, Serialize, Default, Clone)]
#[serde(default)]
pub struct VineConfig {
    /// Whether Vine support is enabled.
    pub enabled: bool,
    /// Ed25519 public key (64 hex characters) of the Vine proxy.
    /// Backend only needs this public key to verify forwarded player identities.
    pub public_key: String,
    /// Optional shared secret string. If provided and `public_key` is empty,
    /// the public key is automatically derived from this secret.
    pub secret: String,
}
