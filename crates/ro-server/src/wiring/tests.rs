//! The wiring's own tests (P9-411: moved from `wiring.rs`).

use super::*;
use ro_util::ZoneId;

/// Fix round 1 (item 3): a global notice is addressed to every verified clan socket, a scoped
/// one to its players' characters.
#[test]
fn a_global_gm_notice_is_addressed_to_everyone() {
    let notice = |to| {
        social_notice(ro_game::gm::GmNotice {
            to,
            text: "t".to_owned(),
            top: true,
            shout: None,
        })
        .to
    };
    assert_eq!(
        notice(ro_game::gm::GmNoticeScope::Everyone),
        ro_social::NoticeScope::Everyone
    );
    assert_eq!(
        notice(ro_game::gm::GmNoticeScope::Characters(vec![CharacterId(7)])),
        ro_social::NoticeScope::Characters(vec![7])
    );
}

/// Records what [`forward_presence`] hands on (`None`: a resync).
#[derive(Clone, Default)]
struct Recorder(Arc<std::sync::Mutex<Vec<Option<ro_social::PresenceUpdate>>>>);

impl PresenceTarget for Recorder {
    fn update(
        &self,
        update: ro_social::PresenceUpdate,
    ) -> impl std::future::Future<Output = ()> + Send {
        let this = self.clone();
        async move { this.0.lock().unwrap().push(Some(update)) }
    }

    fn resync(&self) -> impl std::future::Future<Output = ()> + Send {
        let this = self.clone();
        async move { this.0.lock().unwrap().push(None) }
    }
}

/// Phase 2 Task 30 (review M-7): the forwarder maps World's updates to the chat task's form
/// (the admission's address canonical), asks for a resync when it fell behind, and ends when
/// World is gone or at `stop`.
#[tokio::test]
async fn forward_presence_maps_updates_and_resyncs_after_a_lag() {
    let (tx, rx) = broadcast::channel(2);
    let left = |c: i64| PresenceUpdate {
        character: CharacterId(c),
        presence: Presence::Offline,
    };
    let mapped = std::net::Ipv4Addr::LOCALHOST.to_ipv6_mapped();
    let online = PresenceUpdate {
        character: CharacterId(4),
        presence: Presence::Online {
            channel: ChannelKey::new(ZoneId(7000), ChannelNo::new(2).unwrap()),
            zone_number: ZoneId(7001),
            instance: InstanceId(5),
            peer: Some(std::net::IpAddr::V6(mapped)),
        },
    };
    // Capacity 2: the first two are lost before the forwarder reads.
    for update in [left(1), left(2), left(3), online] {
        tx.send(update).unwrap();
    }
    drop(tx);
    let recorder = Recorder::default();
    forward_presence(rx, recorder.clone(), std::future::pending()).await;
    assert_eq!(
        *recorder.0.lock().unwrap(),
        [
            None,
            Some(ro_social::PresenceUpdate {
                character: 3,
                presence: ro_social::Presence::Offline,
            }),
            Some(ro_social::PresenceUpdate {
                character: 4,
                presence: ro_social::Presence::Online {
                    zone_number: 7001,
                    instance: 5,
                    peer: Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)),
                },
            }),
        ]
    );
    // `stop` ends it while World still runs.
    let (_world, rx) = broadcast::channel::<PresenceUpdate>(2);
    let stopped = tokio::time::timeout(
        Duration::from_secs(5),
        forward_presence(rx, Recorder::default(), std::future::ready(())),
    )
    .await;
    assert!(stopped.is_ok(), "the forwarder did not stop");
}

#[test]
fn service_urls_have_the_announced_form() {
    assert_eq!(
        service_url(facts::SOCKETIO_CHAT_HOST, 8443),
        "https://chat.riseonlineworld.com:8443/"
    );
}

#[test]
fn world_errors_map_to_the_gateway_refusals() {
    use ro_game::world::CredentialKind;
    assert_eq!(
        gateway_error(WorldError::CredentialRejected {
            kind: CredentialKind::SessionKey
        }),
        GatewayError::SessionRejected
    );
    assert_eq!(
        gateway_error(WorldError::CharacterNotOwned(CharacterId(1))),
        GatewayError::CharacterNotOwned
    );
    assert_eq!(
        gateway_error(WorldError::ZoneNotServed { zone: ZoneId(1) }),
        GatewayError::ZoneNotServed
    );
    assert_eq!(
        gateway_error(WorldError::ChannelsFull { zone: ZoneId(1) }),
        GatewayError::ChannelsFull
    );
    assert_eq!(gateway_error(WorldError::Closed), GatewayError::Unavailable);
}
