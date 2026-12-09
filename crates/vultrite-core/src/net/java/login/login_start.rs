#[allow(clippy::wildcard_imports)]
use super::*;

impl PendingConnection {
    pub(super) async fn requires_mojang_authentication(
        server: &Arc<Server>,
        name: &str,
        ip_address: std::net::SocketAddr,
    ) -> bool {
        let java = &server.advanced_config.networking.java;
        java.online_mode
            || (java.encryption
                && server
                    .plugin_manager
                    .fire(
                        server,
                        crate::plugin::player::JavaLoginAuthenticationEvent {
                            player_name: name.to_string(),
                            ip_address,
                            require_mojang_auth: false,
                        },
                    )
                    .await
                    .require_mojang_auth)
    }

    pub(super) async fn request_login_encryption(
        &mut self,
        server: &Server,
        require_mojang_auth: bool,
    ) {
        let verify_token: [u8; 4] = rand::random();
        self.verify_token = Some(verify_token);
        self.require_mojang_auth = require_mojang_auth;
        let request = server.encryption_request(&verify_token, require_mojang_auth).await;
        self.send_packet_now(&request).await;
    }

    pub async fn handle_login_start(
        &mut self,
        server: &Arc<Server>,
        login_start: SLoginStart,
    ) -> Option<PacketHandlerResult> {
        debug!("login start");

        // A second login start would replace an already authenticated profile
        // with a freshly claimed name and uuid.
        if self.login_started {
            self.kick(TextComponent::text("Unexpected login start"))
                .await;
            return Some(PacketHandlerResult::Stop);
        }
        self.login_started = true;

        let max_players = server.advanced_config.networking.java.max_players;
        if max_players > 0 && server.get_player_count() >= max_players as usize {
            self.kick(TextComponent::translate_cross(
                translation::java::MULTIPLAYER_DISCONNECT_SERVER_FULL,
                translation::bedrock::DISCONNECTIONSCREEN_SERVERFULL,
                [],
            ))
            .await;
            return Some(PacketHandlerResult::Stop);
        }

        if !is_valid_player_name(&login_start.name) {
            self.kick(TextComponent::text("Invalid characters in username"))
                .await;
            return Some(PacketHandlerResult::Stop);
        }

        let proxy = &server.advanced_config.networking.proxy;
        if proxy.vultrite_proxy.enabled {
            velocity::velocity_login(self).await;
            None
        } else if proxy.vine.enabled {
            vine::vine_login(self).await;
            None
        } else if proxy.velocity.enabled {
            velocity::velocity_login(self).await;
            None
        } else if proxy.bungeecord.enabled {
            match bungeecord::bungeecord_login(
                &self.address,
                &self.server_address,
                login_start.name.into_string(),
                &proxy.bungeecord.secret,
            ) {
                Ok((_ip, profile)) => {
                    self.gameprofile = Some(profile.clone());
                    self.finish_login(server, &profile).await
                }
                Err(error) => {
                    self.kick(TextComponent::text(error.to_string())).await;
                    Some(PacketHandlerResult::Stop)
                }
            }
        } else if proxy.enabled {
            self.kick(TextComponent::text(
                "Proxy mode is enabled in vultrite.toml, but no proxy type (vultrite_proxy, velocity, bungeecord, vine) is enabled.",
            ))
            .await;
            Some(PacketHandlerResult::Stop)
        } else {
            let java = &server.advanced_config.networking.java;
            let name = login_start.name.into_string();
            let require_mojang_auth =
                Self::requires_mojang_authentication(server, &name, self.address).await;
            let id = if java.online_mode {
                login_start.uuid
            } else {
                offline_uuid(&name)
            };

            let profile = GameProfile {
                id,
                name,
                properties: ArcSwap::new(Arc::new(vec![])),
                profile_actions: None,
            };

            if java.compression.enabled {
                self.enable_compression(server).await;
            }

            self.gameprofile = Some(profile.clone());

            // Clients before 1.20.5 have no `should_authenticate` flag in `CEncryptionRequest`
            // and always contact Mojang's session server on encryption.
            if java.encryption
                && (require_mojang_auth
                    || self.version.load() >= vultrite_util::version::JavaMinecraftVersion::V_1_20_5)
            {
                self.request_login_encryption(server, require_mojang_auth).await;
                None
            } else {
                self.finish_login(server, &profile).await
            }
        }
    }
}
