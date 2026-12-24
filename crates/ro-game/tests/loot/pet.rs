//! The pet as an actor of the world (plan Phase 4 Task 13, G-P4-83; `docs/phase-4/re-mount-pet.md`
//! section 24): its channel, its 0x03/0x05 entry and its movement as the official server sends them,
//! the loot run (out, the owner's pick-up, back), what it may not fetch, and its ends. The state and the
//! entry are compared byte for byte with a captured pet in `ro_game::pet::wire`; the steps alone are
//! tested in `ro_game::pet::rules`.

use std::time::Duration;

use glam::Vec3;
use ro_content::{Item, ItemDef, MagicEffect, MagicId, NpcTemplate, Pet as PetRow, RawBoxLife};
use ro_game::animal::AnimalEntry;
use ro_game::effect::Effect;
use ro_game::instance::LeaveReason;
use ro_game::item::ItemTxnFailure;
use ro_game::loot::container::EntryState;
use ro_game::magic::type9::{Stealth, StealthState};
use ro_game::npc::NpcKey;
use ro_game::persist::PersistJob;
use ro_game::pet::Pet;
use ro_game::pet::rules::{Errand, way_cm};
use ro_game::teleport::TeleportKind;
use ro_game::unit::{PlayerId, UnitRef};
use ro_net_ue::replication::{read_content_block_header, read_new_actor};
use ro_protocol::enums::{EChannelCloseReason, ItemFlag, UnitType};
use ro_protocol::rep::ReplicatedClass;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{
    ActorListRequest, ActorListRequestEntries, ActorSpawnCompactRemoteList,
    ActorSpawnFullListEntries, PositionSmoothsyncBroadcast,
};
use ro_protocol::udp::BpNpcBaseCRep;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{Clock, ItemId, ItemSerial, NpcId};
use tokio::sync::mpsc;

use super::flow::{calls, entries, kill};
use super::{content, harness, next_job, the_box};
use crate::remote::{Harness, VIEWER};
use crate::rows;
use crate::ue_client::{AnyRefs, take};

/// `Kitty (Siamese)` and its NPC, the pet of most captures (`docs/data/tables/pet.md` section 6).
const PET_ITEM: ItemId = ItemId(508_149_190);
const PET_NPC: NpcId = NpcId(100_211);
/// `Kitty (Grey)` of the other series: no `content.pet` row, the summon skill of [`PET_ITEM`].
const PET_SIBLING: ItemId = ItemId(508_150_130);
/// `Otto`: neither a row nor a skill of a pet that has one (6 of the build's 71).
const PET_UNKNOWN: ItemId = ItemId(508_149_410);
/// The tick period of the harness, rounded.
const TICK: Duration = Duration::from_millis(33);

fn with_pet(
    b: ro_content::test_support::ContentBuilder,
) -> ro_content::test_support::ContentBuilder {
    let item = |id: ItemId, skill: i32| {
        let mut def = ItemDef::from_item(Item {
            item_id: id,
            extension_number: 22,
            name: String::new(),
            kind: 221,
            slot: 17,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 1,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 720,
            countable: 0,
        });
        def.effect_magic = skill;
        def
    };
    let mut b = b;
    for skill in [PET_SKILL, OTHER_SKILL] {
        // `Rae`'s row under the other skills' numbers.
        let (mut base, mut effects) = rows::rae_pet();
        base.magic_id = MagicId(skill);
        for effect in &mut effects {
            if let MagicEffect::Actor(row) = effect {
                row.magic_id = MagicId(skill);
            }
        }
        b = b.magic_def(base, effects);
    }
    b.item_def(item(PET_ITEM, PET_SKILL))
        .item_def(item(PET_SIBLING, PET_SKILL))
        .item_def(item(PET_UNKNOWN, OTHER_SKILL))
        .pet(PetRow {
            item_id: PET_ITEM,
            npc_id: PET_NPC,
            loot_radius_cm: 2300.0,
        })
        .npc(NpcTemplate {
            npc_id: PET_NPC,
            name: "Kitty".to_owned(),
            actor_class_path: String::new(),
            skeletal_mesh_path: String::new(),
            animation_instance_path: String::new(),
            capsule_height_cm: 90.0,
            capsule_radius_cm: 40.0,
            pawn_capsule_height_cm: 90.0,
            pawn_capsule_radius_cm: 40.0,
            scale_x: 1.0,
            scale_y: 1.0,
            scale_z: 1.0,
            family_type: 0,
            npc_title: 0,
            is_target_select_disabled: false,
            box_life: RawBoxLife(0.0),
        })
}

async fn world() -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    harness(content(with_pet)).await
}

/// The summon skill of [`PET_ITEM`] (`Kitty Type5`) and another one.
const PET_SKILL: i32 = 30_076_603;
const OTHER_SKILL: i32 = 30_076_580;

/// `player` holds the entry of `item` and its pet comes out (a landed cast of its skill), or goes for
/// `false`.
fn summon(h: &mut Harness, player: PlayerId, item: ItemId, out: bool) {
    let animals = &mut h.instance.player_mut(player).unwrap().animals;
    if animals.entries.iter().all(|e| e.item != item) {
        animals.entries.push(AnimalEntry {
            serial: ItemSerial(i64::from(item.0)),
            item,
            expires_at: None,
            flag: ItemFlag::ItemFlagNone,
        });
    }
    h.instance.apply(&mut vec![Effect::SetPet {
        player,
        pet: out.then_some(item),
    }]);
}

fn pet_of(h: &Harness, player: PlayerId) -> Option<Pet> {
    h.instance.pets().of(player).cloned()
}

fn pet(h: &Harness) -> Pet {
    pet_of(h, h.viewer).expect("a pet is out")
}

fn step(h: &mut Harness) {
    h.clock.advance(TICK);
    h.ack();
}

/// Steps until the pet is on `errand`, at most ten seconds; the ticks it took.
fn until(h: &mut Harness, errand: impl Fn(Errand) -> bool) -> usize {
    for n in 0..300 {
        if errand(pet(h).errand) {
            return n;
        }
        step(h);
    }
    panic!("the pet stays on {:?}", pet(h).errand);
}

/// The viewer walks 20 m away from the monster and its pet follows, so that a loot run is a walk.
fn walk_away(h: &mut Harness) {
    let viewer = h.viewer;
    h.move_to(viewer, VIEWER - Vec3::X * 2000.0);
    step(h);
    until(h, |errand| errand == Errand::Rest);
}

/// Steps until the pet took the box it goes for; the ticks of its way.
fn until_looted(h: &mut Harness) -> usize {
    let busy = |errand| matches!(errand, Errand::Fetch(_) | Errand::Take { .. });
    until(h, busy);
    until(h, |errand| !busy(errand))
}

async fn received(h: &mut Harness) -> Vec<TcpMessage> {
    let messages = h.tcp.drain().await;
    messages
        .into_iter()
        .map(|msg| match msg {
            TcpMessage::ZlibEnvelopeS2c(envelope) => *envelope.compressed_block,
            other => other,
        })
        .collect()
}

/// The movement states of `pet` among `messages`.
fn states(pet: &Pet, messages: &[TcpMessage]) -> Vec<PositionSmoothsyncBroadcast> {
    messages
        .iter()
        .filter_map(|msg| match msg {
            TcpMessage::PositionSmoothsyncBroadcast(state)
                if state.actor_id == pet.actor_id.get() =>
            {
                Some(state.clone())
            }
            _ => None,
        })
        .collect()
}

/// The answer to the client's c2s 0x03/0x05 for `actor_id`.
async fn asked(h: &mut Harness, actor_id: u64) -> Vec<ActorSpawnFullListEntries> {
    let _ = received(h).await;
    h.send_tcp(TcpMessage::ActorListRequest(ActorListRequest {
        entries: vec![ActorListRequestEntries {
            cached_actor_ptr: 0,
            actor_id,
        }],
    }));
    received(h)
        .await
        .into_iter()
        .filter_map(|msg| match msg {
            TcpMessage::ActorSpawnFullList(list) => Some(list.entries),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The s2c 0x03 lists of the answer to the client's c2s 0x03/0x05 for `actor_id`, in their order.
async fn answer_lists(h: &mut Harness, actor_id: u64) -> Vec<TcpMessage> {
    let _ = received(h).await;
    h.send_tcp(TcpMessage::ActorListRequest(ActorListRequest {
        entries: vec![ActorListRequestEntries {
            cached_actor_ptr: 0,
            actor_id,
        }],
    }));
    received(h)
        .await
        .into_iter()
        .filter(|msg| {
            matches!(
                msg,
                TcpMessage::ActorSpawnFullList(_) | TcpMessage::ActorSpawnCompactRemoteList(_)
            )
        })
        .collect()
}

/// The export name of the archetype the pet's first open names.
fn archetype(h: &Harness, pet: &Pet) -> String {
    let open = h.opens_of(pet.net.net_guid)[0];
    let mut r = h.client.delivered[open].data.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let archetype = actor.spawn.expect("a dynamic actor").archetype;
    let guids = h.instance.zone().unwrap().netguids();
    let path = guids.lookup(archetype).unwrap().path.as_ref().unwrap();
    path.name.to_text().unwrap()
}

#[tokio::test]
async fn a_summoned_pet_appears_to_its_owner_as_the_official_pets_do() {
    let (mut h, _, _jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    h.update();
    let kitty = pet(&h);
    assert_eq!(kitty.npc, PET_NPC);
    assert!(kitty.net.is_replicated());
    assert_eq!(
        kitty.owner_pawn,
        h.instance
            .udp_session(viewer)
            .unwrap()
            .actor_ids()
            .unwrap()
            .pawn,
        "its Instigator is the owner's pawn"
    );
    assert_eq!(h.opens_of(kitty.net.net_guid).len(), 1);
    assert_eq!(archetype(&h, &kitty), "Default__Pet_C");
    // The client asks for its entry by the actor id of the open (`IRep`).
    let list = asked(&mut h, kitty.actor_id.get()).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].character.unit_type, UnitType::UnitPet);
    let name = h.instance.player(viewer).unwrap().player.name.clone();
    assert_eq!(
        list[0]
            .character
            .short_body
            .as_ref()
            .unwrap()
            .player_name
            .to_ascii(),
        Some(format!("<{name}>").as_str())
    );
    // Called back: the channel closes and the entry is gone.
    let open = h.opens_of(kitty.net.net_guid)[0];
    let channel = h.channel_of(kitty.net.net_guid);
    summon(&mut h, viewer, PET_ITEM, false);
    h.update();
    assert_eq!(
        h.closes_since(channel, open),
        [Some(EChannelCloseReason::Destroyed)]
    );
    assert!(asked(&mut h, kitty.actor_id.get()).await.is_empty());
}

/// Play test 2026-12-24: a summoned pet showed no name until a town return or a while later. On its
/// FIRST open the owner's client gets everything the name needs, in the official order
/// (`docs/phase-4/evidence-official-pet.md` A, B): the opening bunch names the owner's pawn as
/// `Instigator`, the client's request is answered with the entry `<Owner>`, and an empty 0x03/0x06
/// list follows it, as after every official answer that names no player.
#[tokio::test]
async fn the_first_open_of_a_pet_gets_its_entry_and_the_empty_identity_list() {
    let (mut h, _, _jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    h.update();
    let kitty = pet(&h);
    assert_eq!(h.opens_of(kitty.net.net_guid).len(), 1, "its first open");
    let (instigator, _, _) = opening(&h, &kitty);
    assert_eq!(
        instigator, kitty.owner_pawn.0,
        "the opening bunch names its owner"
    );
    let lists = answer_lists(&mut h, kitty.actor_id.get()).await;
    let name = h.instance.player(viewer).unwrap().player.name.clone();
    let [
        TcpMessage::ActorSpawnFullList(full),
        TcpMessage::ActorSpawnCompactRemoteList(identities),
    ] = &lists[..]
    else {
        panic!("the entry, then the 0x03/0x06 list: {lists:?}");
    };
    assert_eq!(full.entries.len(), 1, "vacuum guard: the pet's entry");
    let entry = &full.entries[0];
    assert_eq!(entry.actor_id, kitty.actor_id.get());
    assert_eq!(entry.character.unit_type, UnitType::UnitPet);
    assert_eq!(
        entry
            .character
            .short_body
            .as_ref()
            .unwrap()
            .player_name
            .to_ascii(),
        Some(format!("<{name}>").as_str())
    );
    assert!(identities.entries.is_empty(), "it names no player");
}

/// The empty 0x03/0x06 the official server sends after an answer without a player is 6 bytes
/// (452 of 452 in `phase3-official-20261212-173003`, read with `ro-pcap walk-tcp`): ours is the same.
#[test]
fn the_empty_identity_list_is_the_official_six_bytes() {
    let mut bytes = Vec::new();
    let empty = TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList {
        entries: Vec::new(),
    });
    empty.encode(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 6);
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), empty);
}

/// The state of the pet's first open: its `Instigator`, its `Owner`, and the index of the open.
fn opening(h: &Harness, pet: &Pet) -> (u64, u64, usize) {
    let open = h.opens_of(pet.net.net_guid)[0];
    let mut r = h.client.delivered[open].data.reader();
    let _ = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    let payload = take(&mut r, header.payload_bits);
    let tape = BpNpcBaseCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap();
    let guid = |object: Option<&ObjectRef>| object.expect("in the opening bunch").net_guid;
    (
        guid(tape.values.instigator.value()),
        guid(tape.values.owner.value()),
        open,
    )
}

/// The client looks the owner up when the pet appears (`ReceiveBeginPlay`): the opening bunch names
/// the owner's pawn, and that pawn's channel is open before, for the owner and for an observer, to
/// whom the pet is nearer than its owner.
#[tokio::test]
async fn the_pet_opens_after_its_owners_pawn_and_names_it() {
    for observed in [false, true] {
        let (mut h, _, _jobs) = world().await;
        let owner = if observed {
            // Facing +Y, so the pet behind it stands between it and the observer.
            h.subject(VIEWER + Vec3::Y * 1000.0).0
        } else {
            h.viewer
        };
        summon(&mut h, owner, PET_ITEM, true);
        h.update();
        let kitty = pet_of(&h, owner).unwrap();
        let first = kitty.owner_pawn;
        assert!(first.is_dynamic(), "observed {observed}");
        let (instigator, controller, open) = opening(&h, &kitty);
        assert_eq!(instigator, first.0, "observed {observed}");
        assert_eq!(controller, kitty.net.controller.0, "observed {observed}");
        let pawn = h.opens_of(first);
        assert!(pawn[0] < open, "observed {observed}: {pawn:?}, {open}");
        if observed {
            let away = |at: Vec3| at.distance(h.viewer_at());
            let owner_at = h.instance.player(owner).unwrap().player.unit.position;
            assert!(away(kitty.position) < away(owner_at), "vacuum guard");
        }
    }
}

/// It comes out 200 cm straight behind its owner.
#[tokio::test]
async fn it_comes_out_behind_its_owner() {
    let (mut h, _, _jobs) = world().await;
    let at = VIEWER + Vec3::Y * 1000.0;
    let (owner, _) = h.subject(at);
    summon(&mut h, owner, PET_ITEM, true);
    let spot = pet_of(&h, owner).unwrap().position;
    let behind = at - Vec3::Y * 200.0;
    assert!(way_cm(spot, behind) < 0.1, "{spot} is not {behind}");
}

/// A pet item without a row of its own is the pet of its summon skill; without either no actor comes
/// out.
#[tokio::test]
async fn an_item_without_a_row_takes_the_pet_of_its_skill() {
    let (mut h, _, _jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_UNKNOWN, true);
    assert!(pet_of(&h, viewer).is_none());
    assert_eq!(
        h.instance.player(viewer).unwrap().player.animals.pet,
        Some(PET_UNKNOWN)
    );
    summon(&mut h, viewer, PET_SIBLING, true);
    assert_eq!(pet(&h).npc, PET_NPC);
}

/// A teleport of its owner inside the zone takes it along: the same actor, told by its own s2c 0x05
/// after the owner's.
#[tokio::test]
async fn it_comes_along_with_a_teleport() {
    let (mut h, _, _jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    h.update();
    let before = pet(&h);
    let _ = received(&mut h).await;
    let to = VIEWER + Vec3::X * 20_000.0;
    h.move_to(viewer, to);
    h.instance.apply(&mut vec![Effect::Teleported {
        unit: UnitRef::Player(viewer),
        kind: TeleportKind::Town,
    }]);
    step(&mut h);
    let after = pet(&h);
    assert_eq!((after.id, after.actor_id), (before.id, before.actor_id));
    assert_eq!(way_cm(after.position, to), 0.0);
    let placed: Vec<(u8, u64, f64)> = received(&mut h)
        .await
        .into_iter()
        .filter_map(|msg| match msg {
            TcpMessage::ActorInitTransform(t) => Some((t.actor_kind, t.actor_id, t.location_x)),
            _ => None,
        })
        .collect();
    let me = h.instance.player(viewer).unwrap().player.actor_id.get();
    let x = f64::from(to.x);
    assert_eq!(placed, [(3, me, x), (100, before.actor_id.get(), x)]);
}

#[tokio::test]
async fn it_walks_to_the_box_loots_it_for_its_owner_and_comes_back() {
    let (mut h, npc, mut jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    h.update();
    let home = pet(&h).position;
    assert!(way_cm(home, h.viewer_at()) <= 250.0, "it comes out nearby");
    walk_away(&mut h);
    let _ = received(&mut h).await;
    let mark = h.client.delivered.len();
    let gold = h.instance.player(viewer).unwrap().player.gold;
    kill(&mut h, npc);
    let (box_id, bx) = the_box(&h);
    until(&mut h, |errand| errand == Errand::Fetch(box_id));
    assert!(jobs.try_recv().is_err(), "nothing is taken from afar");
    let walked = until_looted(&mut h);
    assert!(walked > 40, "it walks there: {walked} ticks");
    assert!(way_cm(pet(&h).position, bx.position) <= 350.0);
    assert!(
        way_cm(h.viewer_at(), bx.position) > 1100.0,
        "farther than its owner's own reach"
    );
    // The box ends its life after the pick-up, not after the kill.
    let (_, looted) = the_box(&h);
    assert!(looted.expires_at > bx.expires_at, "its life starts again");
    assert_eq!(looted.expires_at, h.clock.now() + bx.life);
    // The owner's own pick-ups, one Exchange per entry, with their answers.
    let (first, second) = (next_job(&mut jobs), next_job(&mut jobs));
    assert!(jobs.try_recv().is_err());
    first.done.send(Ok(())).unwrap();
    second.done.send(Ok(())).unwrap();
    until(&mut h, |errand| errand == Errand::Rest);
    assert!(way_cm(pet(&h).position, h.viewer_at()) <= 250.0);
    assert!(
        entries(&h, viewer)
            .iter()
            .all(|(_, _, state)| *state == EntryState::Taken)
    );
    assert!(h.instance.player(viewer).unwrap().player.gold.0 > gold.0);
    assert_eq!(calls::<pawn::ClientReceiveLootParams>(&h, mark).len(), 1);
    assert_eq!(calls::<pawn::ChangeGoldClinetSendParams>(&h, mark).len(), 1);
    // The walk went out as movement states of the kind of NPCs, monsters and pets, ending at rest.
    for _ in 0..10 {
        step(&mut h);
    }
    let shown = states(&pet(&h), &received(&mut h).await);
    assert!(shown.len() >= 4, "{} states", shown.len());
    assert!(shown.iter().all(|state| state.actor_kind == 1));
    let last = &shown.last().unwrap().smooth_sync_state;
    assert_eq!(last.position_x, Some(pet(&h).position.x));
    assert_eq!(last.velocity_x_byte, Some(128), "still");
}

/// K238 (4): 60 m, measured from the pet and not from its owner, who stands 2 m farther away.
#[tokio::test]
async fn it_goes_for_a_box_within_60_m_of_itself() {
    for (from_pet, goes) in [(5900.0, true), (6100.0, false)] {
        let (mut h, npc, _jobs) = world().await;
        let viewer = h.viewer;
        kill(&mut h, npc);
        let (box_id, bx) = the_box(&h);
        h.move_to(viewer, bx.position - Vec3::X * (from_pet + 200.0));
        // Its back to the box: the pet comes out between the two.
        h.instance.player_mut(viewer).unwrap().unit.yaw_deg = 180.0;
        summon(&mut h, viewer, PET_ITEM, true);
        assert!((way_cm(pet(&h).position, bx.position) - from_pet).abs() < 0.1);
        assert!(way_cm(h.viewer_at(), bx.position) > 6000.0);
        step(&mut h);
        let expected = if goes {
            Errand::Fetch(box_id)
        } else {
            Errand::Rest
        };
        assert_eq!(pet(&h).errand, expected, "{from_pet} cm");
    }
}

/// A refused pick-up offers the entry again, but the pet went for the box once.
#[tokio::test]
async fn it_goes_for_a_box_once() {
    let (mut h, npc, mut jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    kill(&mut h, npc);
    until_looted(&mut h);
    for _ in 0..2 {
        let job = next_job(&mut jobs);
        job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    }
    for _ in 0..90 {
        step(&mut h);
    }
    assert!(
        entries(&h, viewer)
            .iter()
            .all(|(_, _, state)| *state == EntryState::Available)
    );
    assert_eq!(pet(&h).errand, Errand::Rest);
    assert!(jobs.try_recv().is_err());
}

/// What the owner may not loot, its pet does not fetch: another player's box, before the owner's window
/// ends.
#[tokio::test]
async fn it_leaves_another_players_box_alone() {
    // A box that outlives the owner's window (`LootOwnershipMs` and `LootBoxLifeMs` are both 30 s).
    let mut template = super::world::template();
    template.box_life = RawBoxLife(180.0);
    let (mut h, npc, mut jobs) = harness(content(|b| with_pet(b).npc(template))).await;
    let (other, _) = h.subject(VIEWER + Vec3::X * 200.0);
    summon(&mut h, other, PET_ITEM, true);
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    for _ in 0..60 {
        step(&mut h);
    }
    assert_eq!(pet_of(&h, other).unwrap().errand, Errand::Rest);
    assert!(jobs.try_recv().is_err());
    // Vacuum guard: once the window ends anyone may loot, and it goes.
    h.clock
        .advance(bx.owner_until.saturating_duration_since(h.clock.now()));
    step(&mut h);
    assert!(matches!(
        pet_of(&h, other).unwrap().errand,
        Errand::Fetch(_) | Errand::Take { .. }
    ));
}

/// No loot run while its owner rides or is stealthed; one under way is broken off. The pet stays.
#[tokio::test]
async fn it_does_not_loot_for_a_rider_or_a_hidden_owner() {
    for hidden in [false, true] {
        let (mut h, npc, mut jobs) = world().await;
        let viewer = h.viewer;
        summon(&mut h, viewer, PET_ITEM, true);
        walk_away(&mut h);
        kill(&mut h, npc);
        until(&mut h, |errand| matches!(errand, Errand::Fetch(_)));
        let until_later = h.clock.now() + Duration::from_secs(3600);
        let owner = h.instance.player_mut(viewer).unwrap();
        if hidden {
            owner.unit.combat.stealth = Some(Stealth {
                magic: MagicId(1),
                state: StealthState::UntilAttacking,
                until: until_later,
            });
        } else {
            owner.activity.mount_item = 800_450_350;
        }
        for _ in 0..60 {
            step(&mut h);
        }
        assert_eq!(pet(&h).errand, Errand::Rest, "hidden {hidden}");
        assert!(jobs.try_recv().is_err(), "hidden {hidden}");
        // Vacuum guard: on foot and seen again, it goes.
        let owner = h.instance.player_mut(viewer).unwrap();
        owner.unit.combat.stealth = None;
        owner.activity.mount_item = 0;
        until_looted(&mut h);
        let _ = next_job(&mut jobs);
    }
}

#[tokio::test]
async fn it_follows_its_owner_and_is_put_beside_one_too_far_away() {
    let (mut h, _, _jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    h.update();
    let to = h.viewer_at() + Vec3::Y * 1000.0;
    h.move_to(viewer, to);
    step(&mut h);
    let from = pet(&h).position;
    step(&mut h);
    let way = way_cm(pet(&h).position, from);
    // 750 cm/s for one tick of 33 ms.
    assert!((way - 24.75).abs() < 0.5, "{way} cm");
    let ticks = until(&mut h, |errand| errand == Errand::Rest);
    assert!(ticks > 20, "it walks: {ticks} ticks");
    assert!(way_cm(pet(&h).position, to) <= 250.0);
    // Beyond the leash it is placed, and its observers get its new place.
    let far = to + Vec3::Y * 8500.0;
    h.move_to(viewer, far);
    let _ = received(&mut h).await;
    step(&mut h);
    assert!(way_cm(pet(&h).position, far) <= 250.0);
    let told = received(&mut h).await;
    let id = pet(&h).actor_id.get();
    assert!(
        told.iter().any(|msg| matches!(
            msg,
            TcpMessage::ActorInitTransform(t) if t.actor_kind == 100 && t.actor_id == id
        )),
        "its observers are told"
    );
}

/// The pet outlives its owner: it stays the same actor, loots nothing for the dead, and gets its own
/// s2c 0x05 at the owner's respawn (capture 2026-12-22).
#[tokio::test]
async fn it_outlives_its_owner_and_comes_to_the_respawn() {
    let (mut h, npc, mut jobs) = world().await;
    let viewer = h.viewer;
    summon(&mut h, viewer, PET_ITEM, true);
    h.update();
    let before = pet(&h);
    walk_away(&mut h);
    kill(&mut h, npc);
    let unit = UnitRef::Player(viewer);
    h.instance
        .apply(&mut vec![Effect::Kill { unit, killer: None }]);
    for _ in 0..90 {
        step(&mut h);
    }
    assert!(h.instance.player(viewer).unwrap().player.is_dead());
    assert_eq!(pet(&h).id, before.id);
    assert_eq!(pet(&h).errand, Errand::Rest);
    assert!(jobs.try_recv().is_err(), "nothing for the dead");
    let _ = received(&mut h).await;
    let at = h.clock.now();
    h.instance
        .apply(&mut vec![Effect::Revive { player: viewer, at }]);
    let spot = h.viewer_at();
    h.instance.apply(&mut vec![Effect::Teleported {
        unit,
        kind: TeleportKind::Town,
    }]);
    step(&mut h);
    let id = before.actor_id.get();
    let told = received(&mut h).await;
    assert!(
        told.iter().any(|msg| matches!(
            msg,
            TcpMessage::ActorInitTransform(t)
                if (t.actor_kind, t.actor_id, t.location_x) == (100, id, f64::from(spot.x))
        )),
        "{told:?}"
    );
}

#[tokio::test]
async fn a_leave_ends_the_pet() {
    for end in ["leave", "vacuum guard"] {
        let (mut h, _, _jobs) = world().await;
        let (other, _) = h.subject(VIEWER + Vec3::X * 200.0);
        summon(&mut h, other, PET_ITEM, true);
        h.update();
        let shown = pet_of(&h, other).unwrap();
        let open = h.opens_of(shown.net.net_guid)[0];
        let channel = h.channel_of(shown.net.net_guid);
        let placed = h.instance.player(other).unwrap();
        let effect = match end {
            "leave" => Some(Effect::Leave {
                character: placed.player.character,
                admission: placed.admission,
                reason: LeaveReason::Logout,
            }),
            _ => None,
        };
        let ends = effect.is_some();
        h.instance.apply(&mut effect.into_iter().collect());
        h.update();
        assert_eq!(pet_of(&h, other).is_none(), ends, "{end}");
        assert_eq!(
            h.closes_since(channel, open),
            if ends {
                vec![Some(EChannelCloseReason::Destroyed)]
            } else {
                Vec::new()
            },
            "{end}: another player's client sees it go"
        );
        assert_eq!(
            h.instance
                .pets()
                .by_actor_id(shown.actor_id.get())
                .is_none(),
            ends,
            "{end}"
        );
    }
}
