//! K364 (1): the attack-and-skill punishment (kind 5, `AttackAndSkillPunishment`, written by
//! `/DisableAttack`) stops the basic attack and the casts only. The mount and pet skills still go, as they
//! go from the saddle (K323): the gate is `magic::gates::punished`, which exempts the type-18 rows of a mount
//! or a pet (`is_animal`) and the use of an item that is no attack (`magic_types/punished.rs`).

use std::sync::Arc;

use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::combat::validate::AttackRefusal;
use ro_game::instance::InstanceInput;
use ro_game::moderation::punishment::Punishments;
use ro_game::world::AdmissionId;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_util::ItemId;

use crate::harness::Types;
use crate::mounted::{PASSES, PAST_COOLDOWN, REFUSED, judged, mount_of, rider, swing};
use crate::rows;
use crate::setup::{HEAL, MOUNT_ITEM, PET_ITEM};

/// World hands over the caster's rows (version `version`): kind 5 from the start of the clock on without
/// an end, as `/DisableAttack` writes it (K293 (1)), or none once it is lifted. The instance takes them at
/// the end of the tick that follows.
fn punish(t: &mut Types, version: u64, is_punished: bool) {
    let character = t.player(t.p).character;
    let rows: Vec<PunishmentRow> = is_punished
        .then_some(PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(character),
            kind: i16::from(u8::from(Kind::AttackAndSkillPunishment)),
            starts_at: Timestamp::UNIX_EPOCH,
            ends_at: None,
        })
        .into_iter()
        .collect();
    let admission = AdmissionId::new(u64::try_from(character.0).unwrap());
    t.w.inbound
        .try_send(InstanceInput::Punished {
            character,
            admission,
            version,
            punishments: Arc::new(Punishments::from_rows(&rows)),
        })
        .unwrap();
    t.w.step();
}

/// Under kind 5 the pet comes out and the mount is ridden and left through their skills, while a class
/// skill and the basic attack are refused; after the lift the class skill passes again.
#[test]
fn the_mount_and_pet_skills_go_under_kind_5() {
    let mut t = rider();
    assert_eq!(judged(&t, HEAL), PASSES, "vacuum guard: unpunished");
    punish(&mut t, 1, true);
    assert_eq!(judged(&t, HEAL), REFUSED, "vacuum guard: a class skill");
    assert_eq!(swing(&t), Some(AttackRefusal::Punished));
    assert_eq!(judged(&t, rows::RAE_PET), PASSES);
    t.cast_self(rows::RAE_PET);
    assert_eq!(t.player(t.p).animals.pet, Some(ItemId(PET_ITEM)));
    t.w.run(PAST_COOLDOWN);
    assert_eq!(judged(&t, rows::DINO_MOUNT), PASSES);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "rides");
    t.w.run(PAST_COOLDOWN);
    assert_eq!(judged(&t, rows::DINO_MOUNT), PASSES);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), 0, "got off");
    punish(&mut t, 2, false);
    assert_eq!(judged(&t, HEAL), PASSES, "lifted");
}
