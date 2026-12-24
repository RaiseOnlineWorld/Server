//! K295: the skills a character has unlocked (`game.character_skill_quest`, K228) load at the entry and
//! open a quest skill (`TargetAction` 1) through the client's cast, with no database read per cast
//! (K171). Found by the audit of play rows 17 and 18: `Slide` was refused for every character.

use super::*;

use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, SkillFailedType, SkillMoral};
use ro_protocol::tcp::SkillCast;

/// `Slide` of Karus (`dump_ram_MAGIC` 30160988 of builds 2026-12-04 and 2026-12-17): page 1086 (Bounty
/// Hunter, category 6), 75 points, 100 MP, `ReCastTime` 60, `Range` 10, `Moral` 7, `SuccessRate` 0,
/// `ItemGroup` 1, `TargetAction` 1 (closed until its skill quest unlocks it); `MAGIC_TYPE18` row
/// `skillID` 108675, `skillType` 5 (a dash).
const SLIDE: i32 = 30_160_988;
/// The Bounty Hunter's page of `Slide`.
const SLIDE_PAGE: i32 = 1086;
/// The `Range` of `Slide`, cm.
const SLIDE_RANGE_CM: f32 = 1000.0;
/// A dagger (`Kind` 11): `Slide`'s `ItemGroup` 1 needs one in hand (gate 7 of the cast chain).
const DAGGER: i32 = 110_010_041;
/// The caster's mana before the cast, and what `Slide` costs.
const MANA: i32 = 3000;
const SLIDE_MANA: i32 = 100;

/// The real `Slide` row as the content loader builds it (`needs_unlock` from `TargetAction` 1).
fn slide() -> (ro_content::MagicBase, Vec<ro_content::MagicEffect>) {
    let mut base = rows::base(
        SLIDE,
        SLIDE_PAGE,
        75,
        SLIDE_MANA,
        0,
        0.0,
        60.0,
        10.0,
        SkillMoral::MoralEnemy,
        (18, 0),
        0,
        1,
    );
    base.english_name = "Slide".to_owned();
    base.needs_unlock = true;
    let row = ro_content::MagicType18 {
        magic_id: ro_content::MagicId(SLIDE),
        action_id: 108_675,
        action_type: 5,
        lifetime: ro_content::RawActorLifetime(0.0),
        radius: ro_content::RawActorRadius(0.0),
    };
    (base, vec![ro_content::MagicEffect::Actor(row)])
}

fn slide_content() -> Content {
    let (base, rows) = slide();
    common::content_builder(common::dorion())
        .item(ro_content::Item {
            kind: 11,
            slot: 1,
            ..item(DAGGER, 0, 30)
        })
        .magic_def(base, rows)
        .build()
        .unwrap()
}

/// c2s 0x19 of `Slide` without a target (mode 2 with the zero point: a self cast).
fn slide_cast() -> SkillCast {
    SkillCast {
        phase: MagicOpcodeBluePrint::MagicCasting,
        cast_mode: MagicSendType::TargetLocation,
        skill_id: u32::try_from(SLIDE).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(0.0),
        target_pos_y: Some(0.0),
        target_pos_z: Some(0.0),
    }
}

/// Makes the entered player a Karus Bounty Hunter of level 82 with the points of `Slide`, a dagger in its
/// right hand, full mana, facing east (test set-up; what the entry loaded of its unlocks is left alone).
fn hunter(instance: &mut Instance, id: PlayerId, dagger_serial: i64) {
    let player = instance.player_mut(id).unwrap();
    let right_hand = ro_game::item::SlotRef::new(Container::Equipment, 6).unwrap();
    let serial = ro_util::ItemSerial(dagger_serial);
    player
        .inventory
        .place(
            right_hand,
            ro_game::item::ItemInstance::plain(serial, ItemId(DAGGER), 1, 100),
            false,
        )
        .unwrap();
    player.class = ro_content::PlayerClass::BountyHunter;
    player.level = 82;
    player.skill_points = [0, 0, 0, 0, 0, 80, 80, 80, 80, 0, 0];
    player.abnormal_type = ro_game::player::AbnormalType::Normal;
    player.unit.max_mana = MANA;
    player.unit.mana = MANA;
    player.unit.yaw_deg = 0.0;
}

/// The answer of c2s 0x19 `cast` now (compute, read-only): the s2c 0x20 refusal, if any, and whether a
/// violation was logged.
fn verdict(
    f: &Fixture,
    instance: &Instance,
    id: PlayerId,
    cast: &SkillCast,
) -> (Option<Option<SkillFailedType>>, bool) {
    let placed = instance.player(id).unwrap();
    let effects = ro_game::magic::on_cast(&instance.view(), id, placed, cast, f.clock.now());
    let mut result = None;
    let mut violation = false;
    let mut pending: Vec<&Effect> = effects.iter().collect();
    while let Some(effect) = pending.pop() {
        match effect {
            Effect::CastLanding(landing) => pending.extend(landing.effects.iter()),
            Effect::CastResult { refusal, .. } => result = Some(*refusal),
            Effect::Violation(_) => violation = true,
            _ => {}
        }
    }
    (result, violation)
}

/// Enters `character` of `account` and makes it a hunter ([`hunter`]); returns its player and admission.
async fn enter(
    f: &Fixture,
    instance: &mut Instance,
    tx: &mpsc::Sender<InstanceInput>,
    account: &AccountRow,
    character: CharacterId,
    dagger_serial: i64,
) -> (PlayerId, AdmissionId) {
    let key = f.session(account).await;
    let admission = f.admit(account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(instance, tx, admission, &key).await.unwrap();
    hunter(instance, id, dagger_serial);
    (id, admitted)
}

/// Sends `Slide` through the client's path (an inbound TCP message) and ticks once.
fn send_slide(
    f: &Fixture,
    instance: &mut Instance,
    tx: &mpsc::Sender<InstanceInput>,
    character: CharacterId,
    admission: AdmissionId,
) {
    tx.try_send(InstanceInput::Tcp {
        character,
        admission,
        msg: ro_protocol::TcpMessage::SkillCast(slide_cast()),
    })
    .unwrap();
    instance.tick(f.clock.now());
}

/// A character whose unlock row is stored has `Slide` open from its entry: the client's cast lands, the
/// caster rushes its `Range` along its facing and pays the MP. A character without the row is refused,
/// without a violation (a quest skill the client may show, K221), and stays where it stood.
// covers-skill: dash
#[tokio::test(start_paused = true)]
async fn a_stored_unlock_opens_slide_from_the_entry() {
    let f = fixture(slide_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (owner, unlocked) = f.account("Ayse").await;
    let (stranger, locked) = f.account("Bora").await;
    f.characters.inner.unlock_skill(unlocked, SLIDE);

    let (id, admitted) = enter(&f, &mut instance, &tx, &owner, unlocked, 7_000_001).await;
    assert_eq!(
        instance.player(id).unwrap().player.unlocked_skills,
        [ro_content::MagicId(SLIDE)],
        "the stored unlock is in memory from the entry"
    );
    assert_eq!(
        verdict(&f, &instance, id, &slide_cast()),
        (Some(None), false)
    );
    let from = instance.player(id).unwrap().player.unit.position;
    send_slide(&f, &mut instance, &tx, unlocked, admitted);
    let unit = &instance.player(id).unwrap().player.unit;
    assert!(
        (unit.position - (from + Vec3::X * SLIDE_RANGE_CM)).length() < 0.1,
        "rushed 10 m east: {:?}",
        unit.position - from
    );
    assert_eq!(unit.mana, MANA - SLIDE_MANA);

    let (other, other_admission) =
        enter(&f, &mut instance, &tx, &stranger, locked, 7_000_002).await;
    assert!(
        instance
            .player(other)
            .unwrap()
            .player
            .unlocked_skills
            .is_empty()
    );
    assert_eq!(
        verdict(&f, &instance, other, &slide_cast()),
        (Some(Some(SkillFailedType::UnknowFailed)), false),
        "refused, no violation"
    );
    let from = instance.player(other).unwrap().player.unit.position;
    send_slide(&f, &mut instance, &tx, locked, other_admission);
    let unit = &instance.player(other).unwrap().player.unit;
    assert_eq!(unit.position, from, "no rush");
    assert_eq!(unit.mana, MANA, "nothing paid");
}
