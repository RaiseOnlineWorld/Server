//! The records through the simulated engine client: the switch and its answers, the end of a premium
//! during play, the gold of a box, a GM's orders and the login record.

use std::time::Duration;

use ro_bitstream::BitWriter;
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::gm::{GmError, GmOutcome, GmRefusal, PremiumOrder};
use ro_game::persist::PersistJob;
use ro_game::premium::{GiveError, Premiums};
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ESwitchPremiumResultCode as Code, MerchantState};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;

use super::harness::{Wire, wire};
use super::ue_client::call;
use super::{BATTLE, CRAFT, FARM, XP, row};

/// Gives the viewer the premiums `rows` as if stored at its entry.
fn own(w: &mut Wire, rows: &[ro_db::AccountPremium]) {
    let now_s = w.now_s();
    w.player_mut().premiums = Premiums::from_stored(
        rows,
        now_s,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
}

/// A Complete premium ending in an hour, Farm active.
async fn complete() -> Wire {
    let mut w = wire().await;
    let end = w.now_s() + 3600;
    own(
        &mut w,
        &[
            row(FARM, 0, end, true),
            row(XP, 0, end, false),
            row(BATTLE, 0, end, false),
        ],
    );
    w
}

// covers: rpc:MMOPlayerController_C.Server_SwitchPremiumType rpc:MMOPlayerController_C.Client_SwitchPremiumResult
// covers: rpc:SocialSystemComponent_C.Client_PremiumStateChange
#[tokio::test]
async fn a_switch_is_answered_and_the_client_told_the_new_state() {
    let mut w = complete().await;
    w.player_mut().level = 1;
    // The server's local time, 3 hours ahead (docs/phase-4/wire-times.md).
    let end = i32::try_from(w.now_s() + 4 * 3600).unwrap();
    let mark = w.mark();
    assert_eq!(w.switch(2), [(Code::Success, 5)]);
    assert_eq!(w.player().premiums.active().unwrap().kind, BATTLE);
    let result = &w.results(mark)[0];
    assert_eq!(result.premium_time, Some(end));
    let infos = result.premium_info_all.as_ref().unwrap();
    assert_eq!(
        infos.iter().map(|i| i.type_value).collect::<Vec<_>>(),
        [3, 4, 5],
        "the whole list, in the order the next switch indexes"
    );
    let changes = w.changes(mark);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (changes[0].b_premium_type, changes[0].i_premium_time),
        (Some(5), Some(end))
    );
    // The maximum weight of the new premium: 3550 and 20 %.
    let weights: Vec<u32> =
        w.h.tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|m| match m {
                TcpMessage::ItemWeightUpdate(u) => Some(u.max_weight),
                _ => None,
            })
            .collect();
    assert_eq!(weights, [4260]);
    // A second switch inside the cooldown is refused with the state as it is, and tells no change.
    let mark = w.mark();
    assert_eq!(w.switch(0), [(Code::CooldownNotCompleted, 5)]);
    assert!(w.changes(mark).is_empty());
    w.h.clock.advance(Duration::from_secs(60));
    assert_eq!(w.switch(0), [(Code::Success, 3)]);
}

#[tokio::test]
async fn every_refusal_reaches_the_client_and_changes_nothing() {
    let mut w = wire().await;
    let now = w.now_s();
    own(
        &mut w,
        &[
            row(FARM, 0, now + 3600, true),
            row(XP, 2, now + 3600, false),
            row(BATTLE, 0, now + 1, false),
            row(CRAFT, 0, now + 3600, false),
        ],
    );
    w.h.clock.advance(Duration::from_secs(1));
    assert_eq!(w.violations("unexpected_message"), 0.0);
    assert_eq!(w.switch(9), [(Code::InvalidPremiumType, 3)]);
    assert_eq!(
        w.violations("unexpected_message"),
        1.0,
        "a position the client was never given"
    );
    assert_eq!(w.switch(1), [(Code::InvalidServer, 3)]);
    assert_eq!(w.switch(2), [(Code::PremiumHasExpired, 3)]);
    assert_eq!(w.switch(0), [(Code::AlreadySameSelected, 3)]);
    w.player_mut().activity.merchant = MerchantState::MerchantStateSelling;
    assert_eq!(w.switch(3), [(Code::CharacterIsBusy, 3)]);
    w.player_mut().activity.merchant = MerchantState::MerchantStateNone;
    assert_eq!(w.violations("unexpected_message"), 1.0);
    assert_eq!(w.player().premiums.active().unwrap().kind, FARM);
    assert_eq!(w.player().premiums.save(), None, "nothing to write");
    assert_eq!(w.switch(3), [(Code::Success, 6)], "vacuum guard");
}

#[tokio::test]
async fn a_malformed_switch_is_a_violation_without_an_answer() {
    let mut w = complete().await;
    let mark = w.mark();
    // The RPC's parameter cut off after its "present" bit.
    let mut short = BitWriter::new();
    short.write_bit(true);
    short.write_bits(1, 3);
    let class = &udp::MMO_PLAYER_CONTROLLER_C;
    let index = pc::ServerSwitchPremiumTypeParams::INFO.index.unwrap();
    let mut field = BitWriter::new();
    field.write_int_wrapped(
        u32::from(index),
        u32::from(class.net_field_count.unwrap()) + 1,
    );
    field.write_int_packed(u32::try_from(short.num_bits()).unwrap());
    field.append(&short);
    let channel = w.h.pc_channel();
    let bunch = w.h.client.actor_calls(channel, true, &[field]);
    w.h.send(&[bunch]);
    assert!(w.results(mark).is_empty());
    assert!(w.violations("malformed_packet") > 0.0);
    assert_eq!(w.player().premiums.active().unwrap().kind, FARM);
}

#[tokio::test]
async fn a_premium_ends_during_play_without_a_new_login() {
    let mut w = wire().await;
    let now = w.now_s();
    own(
        &mut w,
        &[
            row(FARM, 0, now + 60, true),
            row(BATTLE, 0, now + 120, false),
        ],
    );
    let mark = w.mark();
    w.h.clock.advance(Duration::from_secs(59));
    w.h.ack();
    assert!(w.changes(mark).is_empty(), "its last second still counts");
    w.h.clock.advance(Duration::from_secs(1));
    w.h.ack();
    let changes = w.changes(mark);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].b_premium_type, Some(5), "the next one");
    assert_eq!(
        changes[0].i_premium_time,
        Some(i32::try_from(now + 120 + 3 * 3600).unwrap())
    );
    w.h.clock.advance(Duration::from_secs(60));
    w.h.ack();
    let changes = w.changes(mark);
    assert_eq!(changes.len(), 2);
    // Zero is the engine's absent value: the client reads kind 0 and shows "expired".
    assert_eq!(
        (
            changes[1].b_premium_type.unwrap_or(0),
            changes[1].i_premium_time.unwrap_or(0)
        ),
        (0, 0)
    );
    w.h.clock.advance(Duration::from_secs(60));
    w.h.ack();
    assert_eq!(w.changes(mark).len(), 2, "told once");
}

#[tokio::test]
async fn the_gold_of_a_box_is_raised_when_it_is_taken() {
    let mut w = complete().await;
    let hp = w.h.instance.npc(w.npc).unwrap().unit.health;
    let mut effects = vec![Effect::Damage {
        from: UnitRef::Player(w.h.viewer),
        to: UnitRef::Npc(w.npc),
        amount: hp,
        kind: DamageKind::Basic,
        magic: None,
    }];
    w.h.instance.apply(&mut effects);
    w.h.ack();
    let (guid, in_box) = {
        let (_, b) = w.h.instance.loot_boxes().next().unwrap();
        (b.net_guid.0, b.entries_for(w.h.viewer)[0].drop.count)
    };
    assert!((71..=109).contains(&in_box), "the box shows {in_box}");
    let channel = w.h.pawn_channel();
    for rpc in [
        call(
            &pawn::TryToLootBoxParams {
                target_box: Some(ObjectRef::new(guid)),
            },
            &udp::MODULAR_PLAYER_CHARACTER_C,
        ),
        call(
            &pawn::LootItemParams { slot: Some(0) },
            &udp::MODULAR_PLAYER_CHARACTER_C,
        ),
    ] {
        let bunch = w.h.client.actor_calls(channel, true, &[rpc]);
        w.h.send(&[bunch]);
    }
    let job = std::iter::from_fn(|| w.jobs.try_recv().ok())
        .find_map(|job| match job {
            PersistJob::ItemTxn(job) => Some(job),
            _ => None,
        })
        .expect("the pick-up's Exchange");
    // Farm: 100 % more.
    assert_eq!(
        job.record.gold.map(|g| g.delta.get()),
        Some(i64::from(in_box) * 2)
    );
    let mark = w.mark();
    job.done.send(Ok(())).unwrap();
    w.h.tick();
    assert_eq!(w.player().gold.0, i64::from(in_box) * 2);
    let told: Vec<pawn::ChangeGoldClinetSendParams> = w.h.calls_since(mark, channel);
    assert_eq!(told.len(), 1);
    assert_eq!(
        told[0].new_gold,
        Some(u64::try_from(in_box * 2).unwrap()),
        "the client hears what it got"
    );
}

#[tokio::test]
async fn a_gm_gives_switches_and_removes_premiums() {
    let mut w = wire().await;
    let now = w.now_s();
    let mark = w.mark();
    assert_eq!(
        w.gm(PremiumOrder::GiveComplete { hours: 720 }).await,
        Ok(GmOutcome::Accepted)
    );
    let kinds = |w: &Wire| -> Vec<u8> {
        w.player()
            .premiums
            .entries()
            .iter()
            .map(|e| e.kind.0)
            .collect()
    };
    assert_eq!(kinds(&w), [3, 4, 5], "Farm, XP and Battle");
    let active = w.player().premiums.active().unwrap();
    assert_eq!(active.kind, FARM);
    assert_eq!(i64::from(active.ends_at_s()), now + 720 * 3600);
    assert_eq!(w.changes(mark).len(), 1, "the client is told once");
    // What a GM gives is saved at once, the account's rows with the snapshot.
    let saved = std::iter::from_fn(|| w.jobs.try_recv().ok()).find_map(|job| match job {
        PersistJob::Snapshot(s) => s.premiums,
        _ => None,
    });
    assert_eq!(saved.map(|s| s.rows.len()), Some(3));
    // A GM's switch waits for no cooldown.
    for kind in [XP, BATTLE] {
        assert_eq!(
            w.gm(PremiumOrder::Switch { kind }).await,
            Ok(GmOutcome::Accepted)
        );
        assert_eq!(w.player().premiums.active().unwrap().kind, kind);
    }
    let refused = |r| Err(GmError::Refused(r));
    assert_eq!(
        w.gm(PremiumOrder::Switch { kind: BATTLE }).await,
        refused(GmRefusal::PremiumSwitch(Code::AlreadySameSelected))
    );
    assert_eq!(
        w.gm(PremiumOrder::Switch { kind: CRAFT }).await,
        refused(GmRefusal::PremiumSwitch(Code::InvalidPremiumType))
    );
    assert_eq!(
        w.gm(PremiumOrder::Remove { kind: CRAFT }).await,
        refused(GmRefusal::NoSuchPremium(6))
    );
    assert_eq!(
        w.gm(PremiumOrder::Give {
            kind: ro_content::PremiumKind(9),
            hours: 1
        })
        .await,
        refused(GmRefusal::PremiumNotGiven(GiveError::UnknownKind(9)))
    );
    assert_eq!(
        w.gm(PremiumOrder::GiveComplete { hours: u32::MAX }).await,
        refused(GmRefusal::PremiumNotGiven(GiveError::OutOfRange))
    );
    assert_eq!(
        w.gm(PremiumOrder::Give {
            kind: FARM,
            hours: 0
        })
        .await,
        Err(GmError::OutOfRange("hours"))
    );
    assert_eq!(kinds(&w), [3, 4, 5], "a refusal changes nothing");
    assert_eq!(
        w.gm(PremiumOrder::Remove { kind: BATTLE }).await,
        Ok(GmOutcome::Accepted)
    );
    assert_eq!(kinds(&w), [3, 4]);
    assert_eq!(w.player().premiums.active().unwrap().kind, FARM);
}
