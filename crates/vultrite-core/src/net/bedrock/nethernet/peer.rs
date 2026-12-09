use std::{net::SocketAddr, sync::Arc, time::Duration};

use async_trait::async_trait;
use tokio::sync::{Mutex, mpsc};
use tracing::{debug, trace, warn};
use vultrite_auth::p384::PublicKey;
use webrtc::{
    data_channel::DataChannel,
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfiguration,
        RTCConfigurationBuilder, RTCIceCandidateInit, RTCIceConnectionState, RTCIceGatheringState,
        RTCIceServer, RTCPeerConnectionState, RTCSessionDescription,
    },
};

use super::{
    ice_router::{proxy_answer, proxy_offer},
    identity::{add_server_identity, authenticate_client_offer},
    session::NetherNetSession,
    state::NetherNetState,
};

pub(super) async fn negotiate(
    state: &NetherNetState,
    address: SocketAddr,
    offer: &str,
    candidates: Option<mpsc::UnboundedReceiver<RTCIceCandidateInit>>,
) -> Result<(String, Arc<NetherNetSession>), String> {
    Box::pin(negotiate_inner(state, address, offer, candidates, None)).await
}

pub(super) async fn negotiate_direct(
    state: &NetherNetState,
    address: SocketAddr,
    offer: &str,
    advertised_addr: SocketAddr,
) -> Result<(String, Arc<NetherNetSession>), String> {
    Box::pin(negotiate_inner(
        state,
        address,
        offer,
        None,
        Some(advertised_addr),
    ))
    .await
}

async fn negotiate_inner(
    state: &NetherNetState,
    address: SocketAddr,
    offer: &str,
    candidates: Option<mpsc::UnboundedReceiver<RTCIceCandidateInit>>,
    advertised_addr: Option<SocketAddr>,
) -> Result<(String, Arc<NetherNetSession>), String> {
    let direct_ip = advertised_addr.is_some();
    let (offer, client_public_key) = {
        let offer = offer.to_string();
        let oidc_verifier = state.oidc_verifier.get().cloned();
        if direct_ip && oidc_verifier.is_none() {
            return Err("Bedrock authentication keys are not ready".to_owned());
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let compute_pool = state.server.upgrade().map(|s| s.compute_pool.clone());
        let compute_task = move || {
            let res = authenticate_client_offer(&offer, direct_ip, oidc_verifier.as_ref());
            let _ = tx.send(res);
        };
        if let Some(pool) = compute_pool {
            pool.spawn(compute_task);
        } else {
            rayon::spawn(compute_task);
        }
        rx.await.map_err(|_| "Task cancelled".to_string())?
    }?;

    negotiate_transport(
        state,
        address,
        offer,
        client_public_key,
        candidates,
        advertised_addr,
    )
    .await
}

#[allow(clippy::too_many_lines, reason = "Negotiation coordinates the peer lifecycle")]
async fn negotiate_transport(
    state: &NetherNetState,
    address: SocketAddr,
    offer: String,
    client_public_key: Option<PublicKey>,
    candidates: Option<mpsc::UnboundedReceiver<RTCIceCandidateInit>>,
    advertised_addr: Option<SocketAddr>,
) -> Result<(String, Arc<NetherNetSession>), String> {
    let direct_ip = advertised_addr.is_some();
    let signaling = if direct_ip { "HTTP" } else { "LAN" };
    let gathering_notify = Arc::new(tokio::sync::Notify::new());
    let handler = Arc::new(NetherNetEventHandler {
        session: Mutex::new(None),
        address,
        gathering_notify: gathering_notify.clone(),
    });

    let configuration = rtc_configuration(&state.stun_servers);

    let offer = if direct_ip {
        proxy_offer(&offer, state.ice_router.internal_addr())
    } else {
        offer
    };
    let peer = Box::pin(build_peer(state, configuration, handler.clone(), direct_ip)).await?;
    let session = Arc::new(NetherNetSession::new(
        peer.clone(),
        client_public_key,
        address,
        state.incoming.clone(),
    ));
    *handler.session.lock().await = Some(session.clone());

    let mut candidate_task = None;
    let result: Result<String, String> = async {
        let offer = RTCSessionDescription::offer(offer).map_err(|error| error.to_string())?;
        peer.set_remote_description(offer)
            .await
            .map_err(|error| error.to_string())?;
        if let Some(mut candidates) = candidates {
            let peer = peer.clone();
            candidate_task = Some(tokio::spawn(async move {
                while let Some(candidate) = candidates.recv().await {
                    if let Err(error) = peer.add_ice_candidate(candidate).await {
                        debug!("Failed to add NetherNet LAN ICE candidate: {error}");
                    }
                }
            }));
        }
        let answer = peer
            .create_answer(None)
            .await
            .map_err(|error| error.to_string())?;
        peer.set_local_description(answer)
            .await
            .map_err(|error| error.to_string())?;
        let _ = tokio::time::timeout(Duration::from_secs(2), gathering_notify.notified()).await;
        let answer = peer
            .local_description()
            .await
            .ok_or_else(|| "WebRTC did not produce a local description".to_string())?;
        let answer = remove_component_two_candidates(&answer.sdp);
        let answer = if let Some(advertised_addr) = advertised_addr {
            let (answer, ufrag, internal) = proxy_answer(&answer, advertised_addr)?;
            session.set_ice_route(state.ice_router.register(ufrag, internal));
            answer
        } else {
            answer
        };
        trace!(%address, signaling, "Completed NetherNet negotiation");

        let identity_key = state.identity_key.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let compute_pool = state.server.upgrade().map(|s| s.compute_pool.clone());
        let compute_task = move || {
            let res = add_server_identity(&answer, &identity_key);
            let _ = tx.send(res);
        };
        if let Some(pool) = compute_pool {
            pool.spawn(compute_task);
        } else {
            rayon::spawn(compute_task);
        }
        rx.await.map_err(|_| "Task cancelled".to_string())?
    }
    .await;

    match result {
        Ok(answer) => Ok((answer, session)),
        Err(error) => {
            if let Some(task) = candidate_task {
                task.abort();
            }
            *handler.session.lock().await = None;
            session.close().await;
            Err(error)
        }
    }
}

async fn build_peer(
    state: &NetherNetState,
    configuration: RTCConfiguration,
    handler: Arc<NetherNetEventHandler>,
    direct_ip: bool,
) -> Result<Arc<dyn PeerConnection>, String> {
    let ice_bind_addr = if direct_ip {
        // Direct connections are relayed through the router's loopback socket.
        // Binding every interface would make the inner ICE source differ from
        // the loopback route registered after SDP generation.
        SocketAddr::new(state.ice_router.internal_addr().ip(), 0)
    } else {
        SocketAddr::new(state.ice_local_addr.ip(), 0)
    };
    Ok(Arc::new(
        Box::pin(
            PeerConnectionBuilder::new()
                .with_configuration(configuration)
                .with_handler(handler)
                .with_udp_addrs(vec![ice_bind_addr])
                .build(),
        )
        .await
        .map_err(|error| error.to_string())?,
    ))
}

fn rtc_configuration(stun_servers: &[String]) -> RTCConfiguration {
    if stun_servers.is_empty() {
        RTCConfigurationBuilder::default().build()
    } else {
        RTCConfigurationBuilder::default()
            .with_ice_servers(vec![RTCIceServer {
                urls: stun_servers.to_vec(),
                ..Default::default()
            }])
            .build()
    }
}

struct NetherNetEventHandler {
    session: Mutex<Option<Arc<NetherNetSession>>>,
    address: SocketAddr,
    gathering_notify: Arc<tokio::sync::Notify>,
}

#[async_trait]
impl PeerConnectionEventHandler for NetherNetEventHandler {
    async fn on_data_channel(&self, channel: Arc<dyn DataChannel>) {
        if let Some(session) = self.session.lock().await.as_ref()
            && let Err(error) = session.attach_channel(channel).await
        {
            warn!("Rejected NetherNet data channel: {error}");
            session.close().await;
        }
    }

    async fn on_connection_state_change(&self, connection_state: RTCPeerConnectionState) {
        trace!(?connection_state, address = %self.address, "NetherNet peer connection state changed");
        if matches!(
            connection_state,
            RTCPeerConnectionState::Failed
                | RTCPeerConnectionState::Disconnected
                | RTCPeerConnectionState::Closed
        ) && let Some(session) = self.session.lock().await.as_ref()
        {
            session.mark_closed();
        }
    }

    async fn on_ice_connection_state_change(&self, connection_state: RTCIceConnectionState) {
        trace!(?connection_state, address = %self.address, "NetherNet ICE connection state changed");
    }

    async fn on_ice_gathering_state_change(&self, state: RTCIceGatheringState) {
        trace!(?state, address = %self.address, "NetherNet ICE gathering state changed");
        if state == RTCIceGatheringState::Complete {
            self.gathering_notify.notify_one();
        }
    }
}

fn remove_component_two_candidates(sdp: &str) -> String {
    let mut filtered = String::with_capacity(sdp.len());
    for line in sdp.lines().filter(|line| {
        line.strip_prefix("a=candidate:")
            .and_then(|candidate| candidate.split_whitespace().nth(1))
            != Some("2")
    }) {
        filtered.push_str(line);
        filtered.push_str("\r\n");
    }
    filtered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn direct_negotiation_opens_data_channels_through_shared_udp() {
        use std::sync::Weak;
        use tokio_util::sync::CancellationToken;
        use vultrite_auth::p384::ecdsa::SigningKey;
        use webrtc::data_channel::RTCDataChannelInit;

        use crate::net::bedrock::nethernet::{ice_router::IceRouter, ice_socket::IceSocket};

        let loopback: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let stop_token = CancellationToken::new();
        let router = IceRouter::bind(
            IceSocket::bind(loopback).await.unwrap(),
            Weak::new(),
            1,
            stop_token.clone(),
        )
        .await
        .unwrap();
        let advertised_addr = router.public_addr();
        let (incoming, mut accepted) = mpsc::channel(1);
        let state = NetherNetState {
            server: Weak::new(),
            incoming,
            identity_key: Arc::new(SigningKey::from_slice(&[7; 48]).unwrap()),
            oidc_verifier: Arc::new(tokio::sync::OnceCell::new()),
            stun_servers: Arc::from([]),
            ice_local_addr: advertised_addr,
            external_ip: None,
            external_port: None,
            ice_router: Arc::new(router),
            stop_token,
        };

        let gathering_notify = Arc::new(tokio::sync::Notify::new());
        let client = PeerConnectionBuilder::new()
            .with_udp_addrs(vec![loopback])
            .with_handler(Arc::new(NetherNetEventHandler {
                session: Mutex::new(None),
                address: loopback,
                gathering_notify: gathering_notify.clone(),
            }))
            .build()
            .await
            .unwrap();
        client
            .create_data_channel("ReliableDataChannel", None)
            .await
            .unwrap();
        client
            .create_data_channel(
                "UnreliableDataChannel",
                Some(RTCDataChannelInit {
                    ordered: false,
                    max_retransmits: Some(0),
                    ..Default::default()
                }),
            )
            .await
            .unwrap();

        let offer = client.create_offer(None).await.unwrap();
        client.set_local_description(offer).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), gathering_notify.notified())
            .await
            .unwrap();
        let offer = client.local_description().await.unwrap();
        assert!(matches!(
            negotiate_direct(&state, loopback, &offer.sdp, advertised_addr).await,
            Err(error) if error == "Bedrock authentication keys are not ready"
        ));
        state
            .oidc_verifier
            .set((
                "https://example.invalid".to_owned(),
                vultrite_auth::jwt::Jwks { keys: Vec::new() },
            ))
            .unwrap();
        assert!(matches!(
            negotiate_direct(&state, loopback, &offer.sdp, advertised_addr).await,
            Err(error) if error == "SDP offer is missing its identity assertion"
        ));
        let (answer, session) = negotiate_transport(
            &state,
            loopback,
            offer.sdp,
            None,
            None,
            Some(advertised_addr),
        )
        .await
        .unwrap();
        assert!(answer.contains(&format!("127.0.0.1 {} typ host", advertised_addr.port())));
        client
            .set_remote_description(RTCSessionDescription::answer(answer).unwrap())
            .await
            .unwrap();
        let (accepted_session, _) = tokio::time::timeout(Duration::from_secs(5), accepted.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&session, &accepted_session));
        let _ = client.close().await;
        session.close().await;
        state.stop_token.cancel();
    }

    #[test]
    fn data_channel_sdp_only_advertises_component_one() {
        let sdp = "v=0\r\na=candidate:1 1 udp 1 192.0.2.1 19134 typ host\r\na=candidate:1 2 udp 1 192.0.2.1 19134 typ host\r\na=end-of-candidates\r\n";
        assert_eq!(
            remove_component_two_candidates(sdp),
            "v=0\r\na=candidate:1 1 udp 1 192.0.2.1 19134 typ host\r\na=end-of-candidates\r\n"
        );
    }
}
