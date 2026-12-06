use std::{
    net::{IpAddr, SocketAddr},
    num::NonZero,
    sync::Arc,
};

use axum::{
    Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, Path, State, connect_info::Connected},
    http::{
        HeaderMap, HeaderValue, StatusCode, Uri,
        header::{CONTENT_TYPE, HOST},
        uri::Authority,
    },
    response::{IntoResponse, Response},
    routing::{get, post},
    serve::IncomingStream,
};
use serde::Serialize;
use tokio::{
    net::TcpListener,
    sync::{Mutex, OnceCell, mpsc},
};
use tracing::{debug, info, trace, warn};
use vultrite_auth::{jwt::Jwks, p384::ecdsa::SigningKey};
use vultrite_world::{CURRENT_BEDROCK_MC_PROTOCOL, CURRENT_BEDROCK_MC_VERSION};

use crate::server::Server;

use super::ice_socket::IceSocket;
use super::state::NetherNetState;
use super::{
    discovery::NetherNetDiscovery, ice_router::IceRouter, peer::negotiate_direct,
    session::IncomingSession,
};

const MAX_SDP_SIZE: usize = 1 << 20;

#[derive(Clone, Copy)]
struct SignalingConnection {
    remote: SocketAddr,
    local_ip: Option<IpAddr>,
}

impl Connected<IncomingStream<'_, TcpListener>> for SignalingConnection {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        Self {
            remote: *stream.remote_addr(),
            local_ip: stream
                .io()
                .local_addr()
                .ok()
                .map(|addr| addr.ip().to_canonical()),
        }
    }
}

/// Accepts Bedrock `NetherNet` connections negotiated through Mojang's HTTP endpoint.
pub struct NetherNetListener {
    incoming: Mutex<mpsc::Receiver<IncomingSession>>,
    local_addr: SocketAddr,
}

impl NetherNetListener {
    pub async fn bind(
        server: &Arc<Server>,
        identity_key: Arc<SigningKey>,
        oidc_verifier: Option<Arc<OnceCell<(String, Jwks)>>>,
        ice_socket: IceSocket,
    ) -> std::io::Result<Self> {
        let config = &server.advanced_config.networking.bedrock.nethernet;
        let address = config.address;
        let listener = TcpListener::bind(address).await?;
        let local_addr = listener.local_addr()?;
        let ice_router = Arc::new(
            IceRouter::bind(
                ice_socket,
                Arc::downgrade(server),
                server.server_guid,
                server.stop_token.clone(),
            )
            .await?,
        );
        let ice_local_addr = ice_router.public_addr();
        let (incoming, receiver) = mpsc::channel(128);
        let state = NetherNetState {
            server: Arc::downgrade(server),
            incoming,
            identity_key,
            require_client_identity: server.advanced_config.networking.bedrock.online_mode,
            oidc_verifier,
            stun_servers: config.stun_servers.clone().into(),
            ice_local_addr,
            external_ip: config.external_ip,
            external_port: config.external_port,
            ice_router,
            stop_token: server.stop_token.clone(),
        };
        let router = Router::new()
            .route("/v1/join", get(status))
            .route("/join", get(status))
            .route("/v1/ping", get(status))
            .route("/ping", get(status))
            .route("/status", get(status))
            .route("/v1/join/{network_id}", post(join))
            .fallback(unknown_request)
            .layer(DefaultBodyLimit::max(MAX_SDP_SIZE))
            .with_state(state.clone());

        match NetherNetDiscovery::bind(local_addr, server.server_guid).await {
            Ok(discovery) => {
                if let Ok(address) = discovery.local_addr() {
                    info!("Bedrock NetherNet LAN discovery is listening on {address}");
                }
                let state = state.clone();
                tokio::spawn(async move {
                    let mut buffer = vec![0; 65_535];
                    loop {
                        tokio::select! {
                            () = state.stop_token.cancelled() => break,
                            result = discovery.receive(&state, &mut buffer) => {
                                if let Err(error) = result {
                                    debug!("NetherNet LAN discovery packet failed: {error}");
                                }
                            }
                        }
                    }
                });
            }
            Err(error) => warn!("Failed to bind NetherNet LAN discovery: {error}"),
        }

        let stop_token = server.stop_token.clone();
        tokio::spawn(async move {
            let result = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SignalingConnection>(),
            )
            .with_graceful_shutdown(stop_token.cancelled_owned())
            .await;
            if let Err(error) = result {
                warn!("NetherNet signaling server stopped: {error}");
            }
        });

        info!("Bedrock NetherNet signaling is listening on {local_addr}");
        info!("Bedrock NetherNet ICE is listening on {ice_local_addr}");
        Ok(Self {
            incoming: Mutex::new(receiver),
            local_addr,
        })
    }

    pub async fn accept(&self) -> Option<IncomingSession> {
        self.incoming.lock().await.recv().await
    }

    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
}

async fn unknown_request(
    ConnectInfo(SignalingConnection {
        remote: address, ..
    }): ConnectInfo<SignalingConnection>,
    uri: Uri,
) -> Response {
    debug!(%address, %uri, "Unhandled NetherNet signaling request");
    (StatusCode::NOT_FOUND, "Unknown NetherNet endpoint").into_response()
}

/// Server description returned by `GET /v1/join`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NetherNetStatus<'a> {
    name: &'a str,
    protocol: u32,
    version: &'static str,
    level: &'a str,
    players: u32,
    max_players: u32,
    game_type: u8,
}

async fn status(
    State(state): State<NetherNetState>,
    ConnectInfo(SignalingConnection {
        remote: address, ..
    }): ConnectInfo<SignalingConnection>,
) -> Response {
    let Some(server) = state.server.upgrade() else {
        warn!(%address, "Rejected NetherNet status request because the server is stopping");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let players = u32::try_from(server.get_player_count()).unwrap_or(u32::MAX);
    let game_type = server
        .defaultgamemode
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .gamemode as u8;
    let status = NetherNetStatus {
        name: &server.advanced_config.networking.bedrock.motd,
        protocol: CURRENT_BEDROCK_MC_PROTOCOL,
        version: CURRENT_BEDROCK_MC_VERSION,
        level: &server.basic_config.default_level_name,
        players,
        max_players: server.advanced_config.networking.bedrock.max_players,
        game_type,
    };
    let Ok(body) = serde_json::to_vec(&status) else {
        warn!(%address, "Failed to encode NetherNet server status");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut response = (StatusCode::OK, body).into_response();
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    trace!(
        %address,
        players,
        max_players = status.max_players,
        protocol = status.protocol,
        "Sent NetherNet server status"
    );
    response
}

async fn join(
    State(state): State<NetherNetState>,
    ConnectInfo(SignalingConnection {
        remote: address,
        local_ip,
    }): ConnectInfo<SignalingConnection>,
    Path(network_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    offer: Bytes,
) -> Response {
    trace!(%address, %network_id, length = offer.len(), "Received NetherNet SDP offer");
    if offer.is_empty() {
        debug!(%address, %network_id, "Rejected empty NetherNet SDP offer");
        return (StatusCode::BAD_REQUEST, "Missing SDP offer").into_response();
    }
    let Ok(offer) = String::from_utf8(offer.to_vec()) else {
        debug!(%address, %network_id, "Rejected non-UTF-8 NetherNet SDP offer");
        return (StatusCode::BAD_REQUEST, "SDP offer must be UTF-8").into_response();
    };

    let host = headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .and_then(|host| host.parse::<Authority>().ok());
    let Some(advertised_addr) = ice_advertisement(
        state.external_ip,
        state.external_port,
        uri.authority().or(host.as_ref()),
        local_ip,
        state.ice_local_addr.port(),
    ) else {
        warn!(%address, "Unable to determine a NetherNet UDP address to advertise");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    trace!(%address, %advertised_addr, "Resolved NetherNet advertised address");
    match Box::pin(negotiate_direct(&state, address, &offer, advertised_addr)).await {
        Ok((answer, _session)) => {
            trace!(%address, %network_id, length = answer.len(), "Returning NetherNet SDP answer");
            let mut response = (StatusCode::OK, answer).into_response();
            response
                .headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static("application/sdp"));
            response
        }
        Err(error) => {
            warn!("NetherNet negotiation with {address} failed: {error}");
            (StatusCode::BAD_REQUEST, error).into_response()
        }
    }
}

fn ice_advertisement(
    external_ip: Option<IpAddr>,
    external_port: Option<NonZero<u16>>,
    authority: Option<&Authority>,
    local_ip: Option<IpAddr>,
    local_port: u16,
) -> Option<SocketAddr> {
    let host_ip = authority.and_then(|authority| {
        let host = authority.host();
        host.strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host)
            .parse::<IpAddr>()
            .ok()
    });
    let ip = external_ip.or(host_ip).or(local_ip)?;
    let port = external_port
        .map(NonZero::get)
        .or_else(|| {
            authority
                .and_then(Authority::port_u16)
                .filter(|port| *port != 0)
        })
        .unwrap_or(local_port);
    Some(SocketAddr::new(ip, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_local_interface_for_domains_and_advertises_the_public_port() {
        let authority = "bedrock.example:19132".parse().unwrap();
        let advertised = ice_advertisement(
            None,
            None,
            Some(&authority),
            Some("192.0.2.5".parse().unwrap()),
            19133,
        );
        assert_eq!(advertised, Some("192.0.2.5:19132".parse().unwrap()));
    }

    #[test]
    fn accepts_literal_ipv6_and_configured_proxy_endpoint() {
        let authority = "[2001:db8::1]:19132".parse().unwrap();
        let advertised = ice_advertisement(None, None, Some(&authority), None, 19133);
        assert_eq!(advertised, Some("[2001:db8::1]:19132".parse().unwrap()));
        let advertised = ice_advertisement(
            Some("203.0.113.7".parse().unwrap()),
            NonZero::new(19134),
            Some(&authority),
            None,
            19133,
        );
        assert_eq!(advertised, Some("203.0.113.7:19134".parse().unwrap()));
    }
}
