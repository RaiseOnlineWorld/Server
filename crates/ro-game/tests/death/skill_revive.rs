//! The skill revive (Task 31 fix rounds 2 and 3; peer RE `docs/phase-3/task-31-skill-revive.md`,
//! K164): the offer `ClinetRegenePlayerWait`, the accept `ServerRegeneSkillIsOkey(true)`, the revive
//! in place with `RespawnClient`, one offer per dead player, no timeout, an offer whose caster left,
//! the decline to town, a forged accept and the refund once.

use std::time::Duration;

use glam::Vec3;
use ro_bitstream::BitWriter;
use ro_content::{MagicId, Nation};
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_protocol::FString;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_util::{Exp, ItemId, ItemSerial};

use super::{EXP_BEFORE_DEATH, OBSERVED_LOSS, apply, content, harness_with, kill_viewer, later};
use crate::remote::{Harness, VIEWER};
use crate::ue_client::call;

/// `Resurrect` of page 1127 (type 5 kind 3, recovery 75, `NeedStone` 30).
const RESURRECT: i32 = 30_156_973;
/// `Revive` of page 1127 (type 5 kind 3, recovery 50, `NeedStone` 4).
const REVIVE: i32 = 30_156_930;
/// `Resurrection Cube`, the stone (`UseItem` of both).
const CUBE: i32 = 379_006_000;

/// The test content with the stone as a countable item.
fn revive_content() -> ro_content::test_support::ContentBuilder {
    content(1500).item_def(crate::item_rows::def(CUBE, |d| {
        d.item.countable = 1;
        d.item.kind = 0;
    }))
}

/// The client calls `fields` on its own pawn (one reliable bunch) and a tick runs.
fn pawn_rpcs(h: &mut Harness, fields: &[BitWriter]) {
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(channel, true, fields);
    h.send(&[bunch]);
}

/// `ServerRegeneSkillIsOkey(succes)` of the client.
fn answer(succes: bool) -> BitWriter {
    call(
        &pawn::ServerRegeneSkillIsOkeyParams { succes },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )
}

/// `RegeneServer()` of the client.
fn regene() -> BitWriter {
    call(
        &pawn::RegeneServerParams {},
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )
}

/// The landing's offer of `magic` (recovery `percent`, `stones` cubes) by `caster` to the viewer.
fn offer(h: &mut Harness, caster: PlayerId, magic: i32, percent: i32, stones: u32) {
    let viewer = h.viewer;
    apply(
        h,
        vec![Effect::OfferRevive {
            by: UnitRef::Player(caster),
            player: viewer,
            magic: MagicId(magic),
            experience_recovery_percent: percent,
            stones: Some((ItemId(CUBE), stones)),
        }],
    );
    h.ack();
}

/// `count` cubes in the viewer's bag.
fn give_cubes(h: &mut Harness, count: u32) {
    give_cubes_at(h, 0, count);
}

/// `count` cubes in the viewer's bag slot `slot`.
fn give_cubes_at(h: &mut Harness, slot: u16, count: u32) {
    let at = SlotRef::new(Container::Inventory, slot).unwrap();
    h.instance
        .player_mut(h.viewer)
        .unwrap()
        .inventory
        .place(
            at,
            ItemInstance::plain(ItemSerial(77 + i64::from(slot)), ItemId(CUBE), count, 0),
            true,
        )
        .unwrap();
}

/// The cubes in the viewer's bag.
fn cubes(h: &Harness) -> u32 {
    h.instance
        .player(h.viewer)
        .unwrap()
        .player
        .inventory
        .iter(Container::Inventory)
        .filter(|(_, i)| i.item == ItemId(CUBE))
        .map(|(_, i)| i.amount)
        .sum()
}

/// The viewer killed by the monster, a Karus caster 2 m away, the death's records read.
async fn dead_with_caster() -> (
    Harness,
    PlayerId,
    tokio::sync::mpsc::Receiver<ro_game::persist::PersistJob>,
    metrics_exporter_prometheus::PrometheusHandle,
) {
    let (mut h, npc, jobs, metrics) = harness_with(revive_content(), None).await;
    let caster = super::other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Karus);
    kill_viewer(&mut h, npc);
    h.ack();
    let _ = h.tcp.drain().await;
    (h, caster, jobs, metrics)
}

/// K404 (3), P9-532: on a level whose `IsAlwaysSpawnTown` is true the dead revive in town only: a landed revive skill
/// offers nothing, and the dead player stays dead with no offer pending.
#[tokio::test]
async fn a_level_of_town_revives_only_makes_no_revive_offer() {
    let content = revive_content().level_reviving_in_town_only("L_Dorion");
    let (mut h, npc, _jobs, _metrics) = harness_with(content, None).await;
    let caster = super::other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Karus);
    kill_viewer(&mut h, npc);
    h.ack();
    let _ = h.tcp.drain().await;
    assert!(
        h.instance.player(h.viewer).unwrap().player.is_dead(),
        "vacuum guard: dead"
    );
    let from = h.client.delivered.len();
    offer(&mut h, caster, RESURRECT, 75, 30);
    let offers: Vec<pawn::ClinetRegenePlayerWaitParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(offers, vec![], "no offer");
    let placed = h.instance.player(h.viewer).unwrap();
    assert!(placed.revive_offer().is_none());
    assert!(placed.player.is_dead());
}

// covers: rpc:ModularPlayerCharacter_C.ClinetRegenePlayerWait rpc:ModularPlayerCharacter_C.ServerRegeneSkillIsOkey
#[tokio::test]
async fn revive_offer_then_accept_revives_in_place_with_its_records() {
    let (mut h, caster, _jobs, metrics) = dead_with_caster().await;
    let lies_at = h.instance.player(h.viewer).unwrap().player.unit.position;
    let caster_name = h.instance.player(caster).unwrap().player.name.clone();
    let from = h.client.delivered.len();
    offer(&mut h, caster, RESURRECT, 75, 30);
    let offers: Vec<pawn::ClinetRegenePlayerWaitParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(
        offers,
        vec![pawn::ClinetRegenePlayerWaitParams {
            player_name: Some(FString::new(&caster_name)),
            skill_id: Some(RESURRECT),
        }],
        "the offer names the caster and the skill"
    );
    assert!(
        h.instance.player(h.viewer).unwrap().player.is_dead(),
        "only an offer"
    );

    give_cubes(&mut h, 30);
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[answer(true)]);
    let respawns: Vec<pawn::RespawnClientParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(respawns, vec![pawn::RespawnClientParams {}]);
    let placed = h.instance.player(h.viewer).unwrap();
    let player = &placed.player;
    assert_eq!(player.unit.life, Life::Alive);
    assert!(placed.death().is_none() && placed.revive_offer().is_none());
    assert_eq!(player.unit.position, lies_at, "in place");
    assert_eq!(
        player.unit.health,
        player.unit.max_health * 75 / 100,
        "HP at the recovery percent"
    );
    assert_eq!(player.unit.mana, player.unit.max_mana * 75 / 100);
    assert_eq!(
        player.exp,
        Exp(EXP_BEFORE_DEATH - OBSERVED_LOSS + OBSERVED_LOSS * 75 / 100),
        "75 % of the loss back"
    );
    assert_eq!(cubes(&h), 0, "the dead player's stones");
    // The own HP and MP records.
    let msgs = h.tcp.drain().await;
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ro_protocol::TcpMessage::PartyMemberHpUpdate(_)))
    );
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ro_protocol::TcpMessage::PartyMemberMpUpdate(_)))
    );
    assert_eq!(super::violations(&metrics, "unexpected_message"), 0.0);
}

#[tokio::test]
async fn a_second_offer_replaces_the_first() {
    let (mut h, caster, _jobs, _metrics) = dead_with_caster().await;
    let second = super::other_player(&mut h, VIEWER + Vec3::Y * 200.0, Nation::Karus);
    offer(&mut h, caster, RESURRECT, 75, 30);
    offer(&mut h, second, REVIVE, 50, 4);
    let pending = *h.instance.player(h.viewer).unwrap().revive_offer().unwrap();
    assert_eq!((pending.caster, pending.magic), (second, MagicId(REVIVE)));
    give_cubes(&mut h, 4);
    pawn_rpcs(&mut h, &[answer(true)]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive);
    assert_eq!(
        player.unit.health,
        player.unit.max_health * 50 / 100,
        "the second offer's 50 %"
    );
    assert_eq!(cubes(&h), 0, "the second offer's 4 stones");
}

#[tokio::test]
async fn an_offer_is_still_accepted_after_a_long_wait() {
    // K164: an offer has no timeout; it stays until the dead player accepts, declines or returns to
    // town.
    let (mut h, caster, _jobs, metrics) = dead_with_caster().await;
    offer(&mut h, caster, RESURRECT, 75, 30);
    give_cubes(&mut h, 30);
    later(&mut h, Duration::from_secs(600));
    assert!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .revive_offer()
            .is_some(),
        "the offer stays"
    );
    pawn_rpcs(&mut h, &[answer(true)]);
    let placed = h.instance.player(h.viewer).unwrap();
    assert_eq!(
        placed.player.unit.life,
        Life::Alive,
        "accepted after 10 minutes"
    );
    assert!(placed.revive_offer().is_none());
    assert_eq!(cubes(&h), 0);
    assert_eq!(super::violations(&metrics, "unexpected_message"), 0.0);
}

#[tokio::test]
async fn decline_goes_to_town() {
    let (mut h, caster, _jobs, _metrics) = dead_with_caster().await;
    offer(&mut h, caster, RESURRECT, 75, 30);
    let lies_at = h.instance.player(h.viewer).unwrap().player.unit.position;
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[regene()]);
    let respawns: Vec<pawn::RespawnClientParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(respawns, vec![pawn::RespawnClientParams {}]);
    let placed = h.instance.player(h.viewer).unwrap();
    assert_eq!(placed.player.unit.life, Life::Alive);
    assert_eq!(
        placed.player.unit.health, placed.player.unit.max_health,
        "the town revive's HP"
    );
    assert!(
        placed.revive_offer().is_none(),
        "the offer goes with the town revive"
    );
    assert_ne!(placed.player.unit.position, lies_at, "in town");
}

#[tokio::test]
async fn a_forged_accept_is_refused() {
    let (mut h, _caster, _jobs, metrics) = dead_with_caster().await;
    give_cubes(&mut h, 30);
    pawn_rpcs(&mut h, &[answer(true)]);
    assert!(
        h.instance.player(h.viewer).unwrap().player.is_dead(),
        "no offer, no revive"
    );
    assert_eq!(super::violations(&metrics, "unexpected_message"), 1.0);
}

#[tokio::test]
async fn an_offer_whose_caster_left_still_revives() {
    // K164: the offer stays valid; its percent and its stones are known, so the accept revives even
    // after its caster left (registered).
    let (mut h, caster, _jobs, metrics) = dead_with_caster().await;
    offer(&mut h, caster, RESURRECT, 75, 30);
    let character = h.instance.player(caster).unwrap().player.character;
    let admission = h.instance.player(caster).unwrap().admission;
    apply(
        &mut h,
        vec![Effect::Leave {
            character,
            admission,
            reason: ro_game::instance::LeaveReason::Logout,
        }],
    );
    assert!(h.instance.player(caster).is_none(), "the caster left");
    give_cubes(&mut h, 30);
    pawn_rpcs(&mut h, &[answer(true)]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive, "revived");
    assert_eq!(player.unit.health, player.unit.max_health * 75 / 100);
    assert_eq!(cubes(&h), 0, "its stones taken");
    assert_eq!(super::violations(&metrics, "unexpected_message"), 0.0);
}

#[tokio::test]
async fn the_refund_happens_only_once() {
    let (mut h, caster, _jobs, metrics) = dead_with_caster().await;
    offer(&mut h, caster, RESURRECT, 75, 30);
    give_cubes(&mut h, 60);
    // A double click: two accepts in one bunch.
    pawn_rpcs(&mut h, &[answer(true), answer(true)]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive);
    assert_eq!(
        player.exp,
        Exp(EXP_BEFORE_DEATH - OBSERVED_LOSS + OBSERVED_LOSS * 75 / 100),
        "one refund"
    );
    assert_eq!(cubes(&h), 30, "one accept's stones");
    assert_eq!(
        super::violations(&metrics, "unexpected_message"),
        1.0,
        "the second answer comes from a living player"
    );
}

/// Review M-3: the refund is no gain: a counter that waits above the level's maximum (one gain raises one
/// level) goes back up without a level and without the refill of a level-up.
#[tokio::test]
async fn a_refund_raises_no_level_and_fills_nothing() {
    let (mut h, caster, _jobs, _) = dead_with_caster().await;
    let rest = 100_000_000_000;
    let (level, maximum) = {
        let player = h.instance.player_mut(h.viewer).unwrap();
        player.exp = Exp(rest);
        (player.level, player.unit.max_health)
    };
    offer(&mut h, caster, REVIVE, 50, 4);
    give_cubes(&mut h, 4);
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[answer(true)]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive);
    assert_eq!(player.level, level);
    assert_eq!(player.exp, Exp(rest + OBSERVED_LOSS * 50 / 100));
    assert_eq!(player.unit.health, maximum * 50 / 100);
    let changes: Vec<pawn::ChangeExpClinetParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].i_exp, Some(OBSERVED_LOSS * 50 / 100));
}

#[tokio::test]
async fn an_accept_without_its_stones_keeps_the_offer() {
    // Re-review I-2: 29 of the 30 stones refuse the accept quietly; the offer stays and a later
    // accept with the 30th revives.
    let (mut h, caster, _jobs, metrics) = dead_with_caster().await;
    offer(&mut h, caster, RESURRECT, 75, 30);
    give_cubes(&mut h, 29);
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[answer(true)]);
    let respawns: Vec<pawn::RespawnClientParams> = h.calls_since(from, h.pawn_channel());
    assert!(respawns.is_empty(), "no RespawnClient");
    let placed = h.instance.player(h.viewer).unwrap();
    assert!(placed.player.is_dead(), "still dead");
    assert!(placed.revive_offer().is_some(), "the offer stays");
    assert_eq!(cubes(&h), 29, "no stone taken");
    assert_eq!(super::violations(&metrics, "unexpected_message"), 0.0);
    give_cubes_at(&mut h, 1, 1);
    pawn_rpcs(&mut h, &[answer(true)]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive, "the second accept revives");
    assert_eq!(cubes(&h), 0, "its 30 stones");
}

#[tokio::test]
async fn a_false_answer_declines_the_offer() {
    // Re-review m-2: the client never sends `false` in the RE (its decline is `RegeneServer`); the
    // server reads it as a decline (guessed): the offer goes, the player stays dead, no violation.
    let (mut h, caster, _jobs, metrics) = dead_with_caster().await;
    offer(&mut h, caster, RESURRECT, 75, 30);
    give_cubes(&mut h, 30);
    pawn_rpcs(&mut h, &[answer(false)]);
    let placed = h.instance.player(h.viewer).unwrap();
    assert!(placed.player.is_dead());
    assert!(placed.revive_offer().is_none(), "declined");
    assert_eq!(cubes(&h), 30);
    assert_eq!(super::violations(&metrics, "unexpected_message"), 0.0);
}

#[tokio::test]
async fn observers_get_the_revived_players_hp_record() {
    // Re-review m-3: a player revived in place is announced to its observers with s2c 0x15/0x02 (the
    // other player here dies and revives; the viewer observes it).
    let (mut h, npc, _jobs, _metrics) = harness_with(revive_content(), None).await;
    let other = super::other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Karus);
    h.update();
    apply(
        &mut h,
        vec![Effect::Kill {
            unit: UnitRef::Player(other),
            killer: Some(UnitRef::Npc(npc)),
        }],
    );
    h.ack();
    let _ = h.tcp.drain().await;
    let viewer = h.viewer;
    apply(
        &mut h,
        vec![Effect::SkillRevive {
            by: UnitRef::Player(viewer),
            player: other,
            magic: MagicId(RESURRECT),
            experience_recovery_percent: 75,
        }],
    );
    h.ack();
    let actor = h.instance.player(other).unwrap().player.actor_id.get();
    let hp = h.instance.player(other).unwrap().player.unit.health;
    let records: Vec<_> = h
        .tcp
        .drain()
        .await
        .into_iter()
        .filter_map(|m| match m {
            ro_protocol::TcpMessage::NameMessageHp2(r) if r.actor_id == actor => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(records.len(), 1, "one HP record about the revived player");
    assert_eq!(records[0].hp, u32::try_from(hp).unwrap());
    assert_eq!(records[0].attached_value, hp);
}
