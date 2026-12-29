//! The box of a party's kill and its gold (plan Phase 6 Task 6, `party::share`; `fpl` §5.3, §5.5): the
//! generator reads the owner's party (the party factor of the gold mode), the box names the party and lets
//! its members loot at once, and the gold that a member picks up is split among the members alive and within
//! 50 m of the victim, each share its member's own Exchange. The entry is taken at the pick-up and never
//! offered again; a refused share is lost (`guessed`), an unknown one disconnects its member alone (K145).

use glam::Vec3;
use ro_game::instance::{InstanceInput, LeaveReason};
use ro_game::item::ItemTxnFailure;
use ro_game::loot::GOLD_ITEM;
use ro_game::loot::container::EntryState;
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_game::persist::{ItemTxnJob, PersistJob};
use ro_game::player::AbnormalType;
use ro_game::unit::PlayerId;
use ro_util::{CharacterId, Gold};
use tokio::sync::mpsc;

use super::flow::{entries, kill, open, take};
use super::{CAP, content, harness, the_box};
use crate::remote::{Harness, VIEWER};

/// The party of the tests.
pub(super) const PARTY: PartyId = PartyId(77);
/// The level of the viewer ([`super::harness`]).
const VIEWER_LEVEL: i32 = 10;

/// A player of `level` at `offset` from the viewer (the monster stands 3 m east of the viewer).
pub(super) fn mate(h: &mut Harness, offset: Vec3, level: i32) -> PlayerId {
    let (id, _) = h.subject(VIEWER + offset);
    let player = h.instance.player_mut(id).unwrap();
    player.abnormal_type = AbnormalType::Normal;
    player.level = level;
    player.weight.maximum = 5000;
    id
}

/// World says that `players` are the party [`PARTY`].
pub(super) fn party_of(h: &mut Harness, players: &[PlayerId]) {
    let members: Vec<PartyMember> = players
        .iter()
        .map(|id| PartyMember::of(&h.instance.player(*id).unwrap().player).unwrap())
        .collect();
    let who = members.last().unwrap().character;
    let view = PartyView {
        id: PARTY,
        leader: members[0].character,
        members,
        version: 1,
    };
    let update = PartyUpdate::Changed {
        view,
        cause: PartyCause::Joined,
        who,
    };
    h.input(InstanceInput::Party(PartyInput::Update(update)));
    let here = h.instance.party_members_here(character(h, players[0]));
    assert_eq!(here, players, "vacuum guard: the party is here");
}

fn character(h: &Harness, id: PlayerId) -> CharacterId {
    h.instance.player(id).unwrap().player.character
}

fn gold(h: &Harness, id: PlayerId) -> Gold {
    h.instance.player(id).unwrap().player.gold
}

/// The item transactions queued so far, by character.
fn queued(jobs: &mut mpsc::Receiver<PersistJob>) -> Vec<ItemTxnJob> {
    let mut out = Vec::new();
    while let Ok(job) = jobs.try_recv() {
        if let PersistJob::ItemTxn(job) = job {
            out.push(job);
        }
    }
    out
}

/// The gold entry of the only box: its pieces.
fn pool(h: &Harness) -> i64 {
    let gold = entries(h, h.viewer)[0];
    assert_eq!(gold.0, GOLD_ITEM, "the gold entry comes first");
    assert!(gold.1 > 0, "vacuum guard: the box holds gold");
    i64::from(gold.1)
}

#[tokio::test]
async fn the_box_of_a_party_kill_names_the_party_and_its_gold_has_the_party_factor() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let near = mate(&mut h, Vec3::Y * 200.0, VIEWER_LEVEL);
    let far = mate(&mut h, Vec3::Y * 6_000.0, VIEWER_LEVEL);
    party_of(&mut h, &[viewer, near, far]);
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    assert_eq!(bx.owner, Some(viewer));
    assert_eq!(bx.owner_party, PARTY.0);
    assert_eq!(bx.loot_list, [viewer, near, far]);
    // `LootGoldMode` 3: the spread of `money` 100 (71 to 109 alone), then the factor of two members within
    // 50 m of the looter, `g + trunc(g × 0.56 × 2)`, applied once.
    let gold = pool(&h);
    let solo = 71..=109_i64;
    assert!(
        solo.clone()
            .any(|g| g + (g as f32 * 0.56 * 2.0) as i64 == gold),
        "{gold}"
    );
    assert!(!solo.contains(&gold), "the party factor is in the pool");
}

#[tokio::test]
async fn a_party_splits_the_gold_it_picks_up_by_level() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let near = mate(&mut h, Vec3::Y * 200.0, 3 * VIEWER_LEVEL);
    let far = mate(&mut h, Vec3::Y * 6_000.0, VIEWER_LEVEL);
    party_of(&mut h, &[viewer, near, far]);
    kill(&mut h, npc);
    let pool = pool(&h);
    let before = [viewer, near, far].map(|id| gold(&h, id).0);
    open(&mut h);
    take(&mut h, 0);
    // Taken at the pick-up, before any commit: it is never offered again.
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Taken);
    let jobs = queued(&mut jobs);
    let owners: Vec<CharacterId> = jobs.iter().map(|j| j.record.character).collect();
    assert_eq!(
        owners,
        [character(&h, viewer), character(&h, near)],
        "one Exchange per sharer; the member 60 m away shares nothing"
    );
    for job in jobs {
        job.done.send(Ok(())).unwrap();
    }
    h.tick();
    // `LootGoldMode` 3 splits by level (10 and 30 of 40); the remainder is dropped.
    let (low, high) = (pool / 4, pool * 3 / 4);
    assert!(low + high <= pool);
    assert_eq!(
        [viewer, near, far].map(|id| gold(&h, id).0),
        [before[0] + low, before[1] + high, before[2]]
    );
}

#[tokio::test]
async fn a_refused_share_is_lost_and_not_paid_twice() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let near = mate(&mut h, Vec3::Y * 200.0, 3 * VIEWER_LEVEL);
    h.instance.player_mut(near).unwrap().gold = CAP;
    party_of(&mut h, &[viewer, near]);
    kill(&mut h, npc);
    let pool = pool(&h);
    let before = gold(&h, viewer).0;
    open(&mut h);
    take(&mut h, 0);
    let jobs = queued(&mut jobs);
    assert_eq!(
        jobs.iter().map(|j| j.record.character).collect::<Vec<_>>(),
        [character(&h, viewer)],
        "the member at the carry cap has no Exchange"
    );
    for job in jobs {
        job.done.send(Ok(())).unwrap();
    }
    h.tick();
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Taken);
    // The viewer keeps its own share only; the refused one goes to nobody.
    assert_eq!(gold(&h, viewer).0, before + pool / 4);
    assert_eq!(gold(&h, near), CAP);
}

#[tokio::test]
async fn an_unknown_share_disconnects_only_its_member() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let near = mate(&mut h, Vec3::Y * 200.0, VIEWER_LEVEL);
    party_of(&mut h, &[viewer, near]);
    kill(&mut h, npc);
    let pool = pool(&h);
    let before = gold(&h, viewer).0;
    open(&mut h);
    take(&mut h, 0);
    let jobs = queued(&mut jobs);
    assert_eq!(jobs.len(), 2, "vacuum guard: two shares");
    let near_character = character(&h, near);
    for job in jobs {
        let result = if job.record.character == near_character {
            Err(ItemTxnFailure::OutcomeUnknown)
        } else {
            Ok(())
        };
        job.done.send(result).unwrap();
    }
    h.tick();
    assert!(
        h.instance.player(near).is_none(),
        "its member is disconnected"
    );
    // Mode 3 by the equal levels: half each.
    assert_eq!(gold(&h, viewer).0, before + pool / 2);
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Taken);
}

#[tokio::test]
async fn a_party_alone_in_range_picks_up_as_a_solo_player() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let far = mate(&mut h, Vec3::Y * 6_000.0, VIEWER_LEVEL);
    party_of(&mut h, &[viewer, far]);
    kill(&mut h, npc);
    let pool = pool(&h);
    let before = gold(&h, viewer).0;
    let far_before = gold(&h, far);
    open(&mut h);
    take(&mut h, 0);
    // One sharer: the solo pick-up, whose entry waits for its commit.
    assert_eq!(
        entries(&h, viewer)[0].2,
        EntryState::Claimed { player: viewer }
    );
    let jobs = queued(&mut jobs);
    assert_eq!(jobs.len(), 1);
    for job in jobs {
        job.done.send(Ok(())).unwrap();
    }
    h.tick();
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Taken);
    assert_eq!(gold(&h, viewer).0, before + pool);
    assert_eq!(gold(&h, far), far_before);
}

/// Phase 6 T6's `a_member_leaving_during_the_pickup_is_paid_once_or_not_at_all` (carried as A-9, P9-413, to
/// Phase 7 Task 1): a member whose share is on its way when it leaves gets that one Exchange and no second
/// one; the looter keeps its own share, and the entry stays taken.
#[tokio::test]
async fn a_member_leaving_during_the_pickup_is_paid_once_or_not_at_all() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let near = mate(&mut h, Vec3::Y * 200.0, VIEWER_LEVEL);
    party_of(&mut h, &[viewer, near]);
    kill(&mut h, npc);
    let pool = pool(&h);
    let before = gold(&h, viewer).0;
    open(&mut h);
    take(&mut h, 0);
    let shares = queued(&mut jobs);
    assert_eq!(shares.len(), 2, "vacuum guard: two shares");
    let near_character = character(&h, near);
    let admission = h.instance.player(near).unwrap().admission;
    h.input(InstanceInput::PlayerLeave {
        character: near_character,
        admission,
        reason: LeaveReason::Disconnected,
    });
    for job in shares {
        // The member that left may be gone with its waiting transaction: its answer finds nobody.
        let _ = job.done.send(Ok(()));
    }
    h.tick();
    h.tick();
    let later = queued(&mut jobs);
    assert!(
        later
            .iter()
            .all(|job| job.record.character != near_character),
        "no second share for the member that left"
    );
    // Mode 3 by the equal levels: half each.
    assert_eq!(gold(&h, viewer).0, before + pool / 2);
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Taken);
}

/// Matrix-86 #50 (`docs/phase-9/re-matrix86-parentclass-wire-items.md`): a member who takes an item from the box
/// the party shares is named to the other members in `PartyLootNotification`, with the entry's slot in the box
/// (the client removes that row from its loot popup); the looter is not told, and a gold entry has its own
/// shares. Here the mate takes the potion (slot 1) and the viewer hears of it.
// covers: rpc:ModularPlayerCharacter_C.PartyLootNotification
#[tokio::test]
async fn a_member_taking_an_item_is_named_to_the_party() {
    use ro_game::instance::LootRpc;
    use ro_protocol::rpcs::modular_player_character_c as pawn;
    use ro_protocol::ue::ObjectRef;

    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    let near = mate(&mut h, Vec3::Y * 200.0, VIEWER_LEVEL);
    party_of(&mut h, &[viewer, near]);
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let (item, count, _) = entries(&h, viewer)[1];
    assert_eq!(
        item,
        super::POTION,
        "vacuum guard: the item entry is slot 1"
    );
    let mark = h.client.delivered.len();
    h.instance
        .loot_request(near, LootRpc::TryToLootBox(ObjectRef::new(bx.net_guid.0)));
    h.instance.loot_request(near, LootRpc::LootItem(1));
    h.tick();
    let jobs = queued(&mut jobs);
    assert_eq!(jobs.len(), 1, "the mate's pick-up");
    for job in jobs {
        job.done.send(Ok(())).unwrap();
    }
    h.ack();
    let name = h.instance.player(near).unwrap().player.name.clone();
    assert_eq!(
        super::flow::calls::<pawn::PartyLootNotificationParams>(&h, mark),
        [pawn::PartyLootNotificationParams {
            item_id: Some(item.0),
            count: Some(count),
            name: Some(ro_protocol::FString::new(&name)),
            slot: Some(1),
        }]
    );
}
