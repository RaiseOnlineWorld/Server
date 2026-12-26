//! Channel change (Phase 2 Task 28): the strict-channel transfer; a GM's move into another channel of
//! the zone (Phase 2 Task 28 fix round 1) and a summon across channels.

use super::*;

// ------------------------------------------------------------------------------------------------
// Channel change (Phase 2 Task 28): the strict-channel transfer
// ------------------------------------------------------------------------------------------------

pub(super) const DORION_2: EndpointId = EndpointId(4);
const DORION_3: EndpointId = EndpointId(5);

/// Dorion channel `n`'s advertised address (RFC 5737; UDP port 7000 + n - 1, as K113 Q2's wire
/// zone number).
fn dorion_address(n: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 41), 6999 + n)
}

/// Dorion with three channels (instances 1, 4 and 5) of the given capacities; the players enter at
/// channel 1. Returns the channels' instance queues.
pub(super) async fn dorion_channels(
    f: &Fixture,
    capacities: [Option<u32>; 3],
) -> [mpsc::Receiver<InstanceInput>; 3] {
    let [c1, c2, c3] = capacities;
    [
        f.channel(
            1,
            DORION,
            "Dorion",
            1,
            DORION_ENDPOINT,
            Some(dorion_address(1)),
            c1,
        )
        .await,
        f.channel(
            4,
            DORION,
            "Dorion",
            2,
            DORION_2,
            Some(dorion_address(2)),
            c2,
        )
        .await,
        f.channel(
            5,
            DORION,
            "Dorion",
            3,
            DORION_3,
            Some(dorion_address(3)),
            c3,
        )
        .await,
    ]
}

/// The channel change refusal of an answer.
fn channel_refusal(answer: Result<TransferIssued, TransferRefusal>) -> ChannelChangeRefusal {
    match answer {
        Err(TransferRefusal::ChannelChange(refusal)) => refusal,
        other => panic!("expected a channel change refusal, got {other:?}"),
    }
}

// covers: tcp:0x05:channel_change_request
#[tokio::test]
async fn channel_change_moves_the_player_to_the_asked_channel() {
    // The asked channel 3 (fill-first's choice would be channel 1), its wire zone number and its
    // endpoint, through to the arrival. A zone transfer that asks for a channel with a seat keeps
    // it too (`Registry::pick`): that the change never falls back to fill-first is
    // `full_channel_is_refused` (review M-5).
    let f = fixture(10);
    let [mut d1, _d2, _d3] = dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    assert_eq!(player.instance.id, InstanceId(1));
    let issued = f.change_channel(&player, 3, &mut d1).await.unwrap();
    assert_eq!(issued.zone, DORION);
    assert_eq!(issued.channel.get(), 3);
    assert_eq!(issued.wire_zone, ZoneId(7002), "K113 Q2: 7000 + 3 - 1");
    assert_eq!(issued.address, dorion_address(3));

    // The handoff is the zone transfer's: after the old channel's final save the client logs in at
    // channel 3's endpoint with LoginType 2 and the hash, and arrives on channel 3.
    f.leave_for(player, DORION, 3).await;
    let arrived = f
        .world
        .resolve_teleport_login_from(
            DORION_3,
            key.as_str(),
            issued.hash.as_str(),
            character,
            None,
        )
        .await
        .unwrap();
    assert_eq!(arrived.instance.id, InstanceId(5));
    assert_eq!(arrived.row.zone_id, DORION.0);
    assert_eq!(arrived.row.channel, Some(3));
}

#[tokio::test]
async fn full_channel_is_refused() {
    // Channel 2 has one seat, which Kaan's change holds. Ali's change to it is refused as full,
    // never moved to channel 3 (which has seats): a channel change never falls back to fill-first.
    let f = fixture(10);
    let [mut d1, _d2, _d3] = dorion_channels(&f, [None, Some(1), None]).await;
    let (ali_account, ali) = f.account_with_character("Ali").await;
    let (kaan_account, kaan) = f.account_with_character("Kaan").await;
    let ali_key = f.session(&ali_account).await;
    let kaan_key = f.session(&kaan_account).await;
    let a = f.enter(&ali_account, &ali_key, ali).await;
    let b = f.enter(&kaan_account, &kaan_key, kaan).await;
    assert_eq!(
        f.change_channel(&b, 2, &mut d1)
            .await
            .unwrap()
            .channel
            .get(),
        2
    );
    assert_eq!(
        channel_refusal(f.change_channel(&a, 2, &mut d1).await),
        ChannelChangeRefusal::Full
    );
    // Vacuum guard: a channel with a seat is granted, and the refusal started no cooldown.
    assert_eq!(
        f.change_channel(&a, 3, &mut d1)
            .await
            .unwrap()
            .channel
            .get(),
        3
    );
}

#[tokio::test]
async fn cooldown_follows_the_evidence() {
    // K121 U-8: 30 s between two changes of a character. World keeps the last change with the
    // login session, so it holds across the change itself (a new admission on the new channel).
    let f = fixture(10);
    let [mut d1, mut d2, _d3] = dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.change_channel(&player, 2, &mut d1).await.unwrap();
    f.leave_for(player, DORION, 2).await;
    let arrived = f
        .world
        .resolve_teleport_login_from(
            DORION_2,
            key.as_str(),
            issued.hash.as_str(),
            character,
            None,
        )
        .await
        .unwrap()
        .hand_over();
    assert_eq!(arrived.instance.id, InstanceId(4));

    f.advance_ms(29_999);
    assert_eq!(
        channel_refusal(f.change_channel(&arrived, 3, &mut d2).await),
        ChannelChangeRefusal::Cooldown { elapsed_ms: 29_999 }
    );
    f.advance_ms(1);
    let again = f.change_channel(&arrived, 3, &mut d2).await.unwrap();
    assert_eq!(again.channel.get(), 3);
    // The accepted change starts the next cooldown.
    assert_eq!(
        channel_refusal(f.change_channel(&arrived, 1, &mut d2).await),
        ChannelChangeRefusal::Cooldown { elapsed_ms: 0 }
    );
}

#[tokio::test]
async fn world_checks_the_channel_again_same_and_unknown() {
    // World checks the instance's two rules again (its list may be older than World's): the
    // player's own channel, a channel that is not open, a strict request without a channel, and a
    // strict request into another zone (a channel change never leaves the zone).
    let f = fixture(10);
    let [mut d1, _d2, _d3] = dorion_channels(&f, [None, None, None]).await;
    let _lunaskar = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            Some(LUNASKAR_ADDRESS),
            None,
        )
        .await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    assert_eq!(
        channel_refusal(f.change_channel(&player, 1, &mut d1).await),
        ChannelChangeRefusal::SameChannel
    );
    assert_eq!(
        channel_refusal(f.change_channel(&player, 4, &mut d1).await),
        ChannelChangeRefusal::UnknownChannel
    );
    for (zone, channel) in [(DORION, None), (LUNASKAR, Some(ChannelNo::new(1).unwrap()))] {
        let request = TransferRequest {
            character,
            admission: player.admission,
            zone,
            channel,
            kind: ro_game::world::TransferKind::ChannelChange,
        };
        assert_eq!(
            channel_refusal(f.answer(request, &player, &mut d1).await),
            ChannelChangeRefusal::UnknownChannel
        );
    }
    // None of these started a cooldown.
    assert_eq!(
        f.change_channel(&player, 2, &mut d1)
            .await
            .unwrap()
            .channel
            .get(),
        2
    );
}

// ------------------------------------------------------------------------------------------------
// A GM's move into another channel of the zone (Phase 2 Task 28 fix round 1)
// ------------------------------------------------------------------------------------------------

/// Asks World for a GM's move of `player` into Dorion channel `channel` and reads its answer.
async fn gm_move(
    f: &Fixture,
    player: &HandedOver,
    channel: u16,
    old: &mut mpsc::Receiver<InstanceInput>,
) -> Result<TransferIssued, TransferRefusal> {
    let request = TransferRequest {
        character: player.character,
        admission: player.admission,
        zone: DORION,
        channel: Some(ChannelNo::new(channel).unwrap()),
        kind: ro_game::world::TransferKind::GmChannelMove,
    };
    f.answer(request, player, old).await
}

#[tokio::test]
async fn a_gm_channel_move_neither_checks_nor_starts_the_cooldown() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    // The GM's move starts no cooldown: the player's own change right after it is granted.
    assert_eq!(
        gm_move(&f, &player, 2, &mut d1)
            .await
            .unwrap()
            .channel
            .get(),
        2
    );
    assert_eq!(
        f.change_channel(&player, 3, &mut d1)
            .await
            .unwrap()
            .channel
            .get(),
        3
    );
    // The player's change started one; a GM's move does not check it.
    assert_eq!(
        gm_move(&f, &player, 2, &mut d1)
            .await
            .unwrap()
            .channel
            .get(),
        2
    );
    // Vacuum guard: the player's own change is still within its cooldown.
    assert_eq!(
        channel_refusal(f.change_channel(&player, 2, &mut d1).await),
        ChannelChangeRefusal::Cooldown { elapsed_ms: 0 }
    );
}

#[tokio::test]
async fn a_gm_channel_move_into_a_full_channel_is_refused() {
    // Channel 2's one seat is held by Kaan's change; the GM's move of Ali there is refused as full,
    // never put on channel 3.
    let f = fixture(10);
    let [mut d1, _d2, _d3] = dorion_channels(&f, [None, Some(1), None]).await;
    let (ali_account, ali) = f.account_with_character("Ali").await;
    let (kaan_account, kaan) = f.account_with_character("Kaan").await;
    let ali_key = f.session(&ali_account).await;
    let kaan_key = f.session(&kaan_account).await;
    let a = f.enter(&ali_account, &ali_key, ali).await;
    let b = f.enter(&kaan_account, &kaan_key, kaan).await;
    f.change_channel(&b, 2, &mut d1).await.unwrap();
    assert_eq!(
        channel_refusal(gm_move(&f, &a, 2, &mut d1).await),
        ChannelChangeRefusal::Full
    );
    // Same and unknown are refused for a GM's move too.
    assert_eq!(
        channel_refusal(gm_move(&f, &a, 1, &mut d1).await),
        ChannelChangeRefusal::SameChannel
    );
    assert_eq!(
        channel_refusal(gm_move(&f, &a, 4, &mut d1).await),
        ChannelChangeRefusal::UnknownChannel
    );
}

/// The next GM order on an instance's queue (the channel lists are skipped).
async fn next_order(rx: &mut mpsc::Receiver<InstanceInput>) -> Box<ro_game::gm::GmOrder> {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap()
        {
            InstanceInput::Gm(order) => return order,
            InstanceInput::ChannelList(_) => {}
            other => panic!("unexpected input {other:?}"),
        }
    }
}

// covers: tcp:0x05:channel_change_request
#[tokio::test]
async fn a_summon_across_channels_lands_at_the_gms_position_on_the_gms_channel() {
    // GM commands between two channels of one zone (fix round 1): the GM (Ali) plays on channel 1,
    // Kaan on channel 2. The test plays both instances: it answers the GM's `Locate` and reads the
    // channel move the moved player's instance is ordered to make.
    use ro_game::gm::{
        GmAction, GmCall, GmCommand, GmContext, GmError, GmForward, GmOutcome, GmReply,
        NoZoneTransfer, execute, execute_call,
    };
    let f = fixture(10);
    let [mut d1, mut d2, _d3] = dorion_channels(&f, [None, None, None]).await;
    let (ali_account, ali) = f.account_with_character("Ali").await;
    let (kaan_account, kaan) = f.account_with_character("Kaan").await;
    let ali_key = f.session(&ali_account).await;
    let kaan_key = f.session(&kaan_account).await;
    let _gm = f.enter(&ali_account, &ali_key, ali).await;
    let b = f.enter(&kaan_account, &kaan_key, kaan).await;
    let issued = f.change_channel(&b, 2, &mut d1).await.unwrap();
    f.leave_for(b, DORION, 2).await;
    let _kaan_on_2 = f
        .world
        .resolve_teleport_login_from(
            DORION_2,
            kaan_key.as_str(),
            issued.hash.as_str(),
            kaan,
            None,
        )
        .await
        .unwrap()
        .hand_over();
    let ctx = GmContext {
        world: f.world.clone(),
        transfer: Arc::new(NoZoneTransfer),
        development: true,
        notices: None,
        clock: f.clock.clone(),
        audit: None,
        events: None,
    };
    let gm_at = Vec3::new(5_000.0, 6_000.0, 700.0);
    let kaan_at = Vec3::new(-1_000.0, 2_000.0, 300.0);

    // The summon: Kaan comes to the GM's position on the GM's channel 1.
    let summon = tokio::spawn({
        let ctx = ctx.clone();
        async move {
            execute(
                &ctx,
                GmCommand::Summon {
                    character: kaan,
                    to: ali,
                },
            )
            .await
        }
    });
    let locate = next_order(&mut d1).await;
    assert_eq!(locate.action, GmAction::Locate { character: ali });
    locate
        .reply
        .send(GmReply::Located {
            zone: DORION,
            position: gm_at,
        })
        .unwrap();
    let moving = next_order(&mut d2).await;
    assert_eq!(
        moving.action,
        GmAction::ChannelMove {
            character: kaan,
            channel: ChannelNo::new(1).unwrap(),
            position: gm_at,
        }
    );
    moving.reply.send(GmReply::Done).unwrap();
    assert_eq!(summon.await.unwrap(), Ok(GmOutcome::Accepted));

    // The go-to: the GM goes to Kaan on channel 2; World found channel 2 full.
    let go_to = tokio::spawn({
        let ctx = ctx.clone();
        async move {
            execute(
                &ctx,
                GmCommand::Summon {
                    character: ali,
                    to: kaan,
                },
            )
            .await
        }
    });
    let locate = next_order(&mut d2).await;
    assert_eq!(locate.action, GmAction::Locate { character: kaan });
    locate
        .reply
        .send(GmReply::Located {
            zone: DORION,
            position: kaan_at,
        })
        .unwrap();
    let moving = next_order(&mut d1).await;
    assert_eq!(
        moving.action,
        GmAction::ChannelMove {
            character: ali,
            channel: ChannelNo::new(2).unwrap(),
            position: kaan_at,
        }
    );
    moving
        .reply
        .send(GmReply::ChannelChangeRefused(ChannelChangeRefusal::Full))
        .unwrap();
    assert_eq!(
        go_to.await.unwrap(),
        Err(GmError::ChannelFull {
            zone: DORION.0,
            channel: 2
        })
    );

    // The panel's position update: read in the GM's zone and channel, Kaan moves to channel 1.
    let spot = Vec3::new(7_000.0, 8_000.0, 900.0);
    let update = tokio::spawn({
        let ctx = ctx.clone();
        async move {
            execute_call(
                &ctx,
                GmForward {
                    gm: ali,
                    call: GmCall::UpdatePosition {
                        name: "Kaan_hero".to_owned(),
                        position: spot,
                    },
                },
            )
            .await
        }
    });
    let moving = next_order(&mut d2).await;
    assert_eq!(
        moving.action,
        GmAction::ChannelMove {
            character: kaan,
            channel: ChannelNo::new(1).unwrap(),
            position: spot,
        }
    );
    moving.reply.send(GmReply::Done).unwrap();
    assert_eq!(update.await.unwrap(), Ok(GmOutcome::Accepted));

    // Review M-4: the admin route `channel` maps World's answers (cooldown, under way).
    for (reply, expected) in [
        (
            GmReply::ChannelChangeRefused(ChannelChangeRefusal::Cooldown { elapsed_ms: 5 }),
            Err(GmError::ChannelChange(ChannelChangeRefusal::Cooldown {
                elapsed_ms: 5,
            })),
        ),
        (
            GmReply::TransferUnderWay,
            Err(GmError::TransferUnderWay(kaan.0)),
        ),
        (GmReply::Done, Ok(GmOutcome::Accepted)),
    ] {
        let asked = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                execute(
                    &ctx,
                    GmCommand::Channel {
                        character: kaan,
                        channel: ChannelNo::new(3).unwrap(),
                    },
                )
                .await
            }
        });
        let order = next_order(&mut d2).await;
        assert_eq!(
            order.action,
            GmAction::ChangeChannel {
                character: kaan,
                channel: ChannelNo::new(3).unwrap(),
            }
        );
        order.reply.send(reply).unwrap();
        assert_eq!(asked.await.unwrap(), expected);
    }
}
