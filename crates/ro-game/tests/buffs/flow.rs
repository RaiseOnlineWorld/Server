//! The buffs through a hand-ticked instance (Task 24's world, `../combat/world.rs`): a warrior of the
//! test content (whose class has its coefficients, so the recalc runs) 3 m from a monster, every buff
//! of [`crate::skills`] on its bar, cast over c2s 0x19.

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::MagicId;
use ro_game::buff::{BuffEnd, BuffType};
use ro_game::effect::Effect;
use ro_game::movement::SpeedSlot;
use ro_game::player::SkillShortcut;
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::SkillFailedType;
use ro_protocol::tcp::{PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState};

use crate::harness::{CASTING, on_self, targeted};
use crate::skills::{self, every_buff};
use crate::world::World;

/// The character id of the caster.
const ME: i64 = 7;
/// The run base, cm/s (the pawn's `MaxWalkSpeed`, observed).
const RUN: f32 = 450.0;

/// A vest of 30 defence (equipment slot 4).
fn vest() -> ro_content::ItemDef {
    crate::item_rows::armour(901, 5, 30)
}

/// A ring of 500 HP (equipment slot 12).
fn ring() -> ro_content::ItemDef {
    crate::item_rows::def(902, |d| {
        d.item.slot = 12;
        d.item.maximum_health_bonus = 500;
    })
}

/// The content of the world: the combat world's, the two items and every test buff.
fn builder() -> ro_content::test_support::ContentBuilder {
    let mut builder = crate::world::content(20_000)
        .item_def(vest())
        .item_def(ring());
    for (base, rows) in every_buff() {
        builder = builder.magic_def(base, rows);
    }
    builder
}

/// The world with every test buff and the warrior on whose bar they are.
pub(super) struct Buffs {
    pub(super) w: World,
    pub(super) p: PlayerId,
    /// The same content as the instance's (the recalc of a test reads it).
    content: ro_content::Content,
    /// The owner timestamp of the last movement state (client seconds).
    ts: f64,
}

impl Buffs {
    pub(super) fn new() -> Self {
        let ids: Vec<i32> = every_buff().iter().map(|s| s.0.magic_id.0).collect();
        let mut w = World::new(builder(), 1);
        let p = w.add_player(ME, 300.0);
        let player = w.instance.player_mut(p).unwrap();
        player.skill_bar = ids
            .iter()
            .zip(0_u8..)
            .map(|(&skill, slot)| SkillShortcut {
                column: slot / 10,
                slot: slot % 10,
                fill: [0, 0],
                skill,
            })
            .collect();
        Self {
            w,
            p,
            content: builder().build().unwrap(),
            ts: 0.0,
        }
    }

    pub(super) fn me(&self) -> UnitRef {
        UnitRef::Player(self.p)
    }

    pub(super) fn unit(&self) -> &ro_game::unit::Unit {
        self.w.unit(self.me())
    }

    fn player(&self) -> &ro_game::player::Player {
        &self.w.instance.player(self.p).unwrap().player
    }

    pub(super) fn now(&self) -> Instant {
        self.w.start + self.w.elapsed()
    }

    /// A self cast of `skill`, one tick.
    pub(super) fn cast(&mut self, skill: i32) {
        self.w
            .send(ME, TcpMessage::SkillCast(on_self(CASTING, skill)));
        self.w.step();
    }

    /// A cast of `skill` at the monster, one tick.
    fn cast_at_monster(&mut self, skill: i32) {
        let monster = self.w.monster_actor();
        self.w
            .send(ME, TcpMessage::SkillCast(targeted(CASTING, skill, monster)));
        self.w.step();
    }

    /// The buff `buff` on `to` through the apply phase (a landing's effect).
    pub(super) fn land(&mut self, to: UnitRef, magic: i32) {
        let effect = self.buff_effect(to, magic);
        self.w.apply(vec![effect]);
    }

    /// The [`Effect::ApplyBuff`] of [`Self::land`], not applied.
    pub(super) fn buff_effect(&self, to: UnitRef, magic: i32) -> Effect {
        let def = self.content.magic.get(MagicId(magic)).cloned().unwrap();
        let Some(ro_content::MagicEffect::Buff(row)) = def.first else {
            panic!("a buff")
        };
        let now = self.now();
        let unit = self.w.unit(to).clone();
        let victim = ro_game::buff::plan::Victim {
            who: to,
            unit: &unit,
            fields: None,
        };
        let source = ro_game::buff::plan::Source {
            caster: self.me(),
            magic: MagicId(magic),
            offensive: true,
            status_rate: None,
        };
        let mut stream = unit.streams.a;
        let buff = ro_game::buff::plan::victim(
            &source,
            &row,
            &victim,
            ro_game::buff::plan::duration_of(&row),
            now,
            &mut stream,
        )
        .unwrap();
        Effect::ApplyBuff { to, buff }
    }

    /// Task 24's judge of a basic attack at the monster now: its refusal, if any.
    fn attack_refusal(&self) -> Option<ro_game::combat::validate::AttackRefusal> {
        let request = ro_protocol::tcp::BasicAttackRequest {
            request_flag: 1,
            target_registry: ro_protocol::enums::ReplicationType::AiRep,
            target_actor_id: self.w.monster_actor(),
        };
        let view = self.w.instance.view();
        let placed = self.w.instance.player(self.p).unwrap();
        ro_game::combat::on_request(&view, self.p, placed, &request, self.now()).refusal
    }

    /// Task 25's judge of a self cast of `skill` now: the s2c 0x20 result it would send, if any.
    fn cast_result(&self, skill: i32) -> Option<Option<SkillFailedType>> {
        let view = self.w.instance.view();
        let placed = self.w.instance.player(self.p).unwrap();
        let effects =
            ro_game::magic::on_cast(&view, self.p, placed, &on_self(CASTING, skill), self.now());
        crate::harness::result_of(&effects)
    }

    /// The player's c2s 0x22 cancel of `skill`, one tick.
    fn cancel(&mut self, skill: i32) {
        self.w.send(
            ME,
            TcpMessage::BuffCancelRequest(ro_protocol::tcp::BuffCancelRequest {
                skill_id: u32::try_from(skill).unwrap(),
            }),
        );
        self.w.step();
    }

    /// Runs `states` movement states east at `factor` × the run base, five a second; returns how many
    /// were refused (the unit is not where the state put it).
    pub(super) fn run(&mut self, factor: f32, states: u16) -> u32 {
        let mut refused = 0;
        for _ in 0..states {
            // 150 ms of ticks and the state's own tick: one state every 200 ms.
            self.w.run(Duration::from_millis(150));
            self.ts += 0.2;
            let from = self.unit().position;
            let to = from + Vec3::X * (RUN * factor * 0.2);
            self.w.send(ME, state(to, self.ts));
            self.w.step();
            if self.unit().position != to {
                refused += 1;
            }
        }
        refused
    }
}

/// A c2s 0x02 state at `position` with owner timestamp `ts`.
fn state(position: Vec3, ts: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01 | 0x02,
            owner_timestamp: ts,
            world_time_seconds: ts,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(0),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

/// F11 (formula amendment): an attack buff writes the final attack percent `OPEN(+0x14DC)` and the
/// recalc computes the displayed attack from it (`fad` §1.5: `idiv(m_sTotalHit × 150, 100)`,
/// observed exact for `Aarvad's Myth`); STR reaches it through the skill bonus (observed exact for
/// `Strength of the Beast`). Nothing adds to the final attack directly.
// covers-skill: buff-4 buff-7
#[test]
fn buff_writes_its_amount_into_the_body_inputs_and_the_recalc_sees_it() {
    let mut b = Buffs::new();
    let base = b.player().derived.total_hit;
    assert!(base > 0);
    b.cast(skills::AARVAD);
    assert!(b.unit().buffs.get(BuffType::ATTACK).is_some(), "landed");
    assert_eq!(
        b.player().buffed_terms(&b.content).final_attack_percent,
        150
    );
    assert_eq!(
        b.player().derived.total_hit,
        base * 150 / 100,
        "through the recalc"
    );
    assert_eq!(
        b.player().combat.attack_power,
        base * 150 / 100,
        "the 0x13/0x02 value"
    );
    // The damage bodies read the recalc's attack, never a second buff term.
    let fields = ro_game::combat::stats::player_fields(b.player(), &b.content.items);
    assert_eq!(fields.total_hit, base * 150 / 100);
    assert_eq!(fields.attack_amount, 100, "m_bAttackAmount stays neutral");
    // STR: through the skill bonus into `S` (`fad` §1.5), the recalc's own input.
    b.cast(skills::BEAST);
    let terms = b.player().buffed_terms(&b.content);
    assert_eq!(terms.skill_bonus.strength, 30);
    assert_eq!(terms.final_attack_percent, 150, "both inputs at once");
}

/// P9-168 (`docs/phase-9/re-p9-168-169-type4-buff-fields.md`, build 3794): the client's type-4
/// handler `FUN_14568b450` keeps the attack buff's percent in the byte `MMO_Native_Player + 0x14DC`
/// (the store at 0x14568c26b), so our port's choice of `OPEN(+0x14DC)`, the recalc's final attack
/// percent, is the client's own field. Pinned: `Aarvad's Myth` (attack 150) writes 150 there, a
/// value a byte holds, and neither `m_bAttackAmount` (`+0x1508`) nor `m_bPlayerAttackAmount`
/// (`+0x150F`) moves; a cancel puts the neutral 100 back. (The client's clear path writes 0 under a
/// `PlayerResHpType` branch whose meaning is not resolved; that value is not pinned here.)
// covers-skill: buff-4
#[test]
fn the_attack_buff_writes_its_percent_into_the_0x14dc_byte_and_into_no_other_attack_field() {
    let mut b = Buffs::new();
    let neutral = b.player().buffed_terms(&b.content).final_attack_percent;
    assert_eq!(neutral, 100, "the neutral final attack percent");
    let before = ro_game::combat::stats::player_fields(b.player(), &b.content.items);
    b.cast(skills::AARVAD);
    assert!(b.unit().buffs.get(BuffType::ATTACK).is_some(), "landed");
    let percent = b.player().buffed_terms(&b.content).final_attack_percent;
    assert_eq!(percent, 150, "Aarvad's Myth: attack 150");
    assert_eq!(u8::try_from(percent), Ok(150_u8), "+0x14DC is a byte");
    let after = ro_game::combat::stats::player_fields(b.player(), &b.content.items);
    assert_eq!(
        (after.attack_amount, after.player_attack_amount),
        (before.attack_amount, before.player_attack_amount),
        "m_bAttackAmount (+0x1508) and m_bPlayerAttackAmount (+0x150F) do not move"
    );
    assert_eq!(
        (after.attack_amount, after.player_attack_amount),
        (100, 100)
    );
    let me = b.me();
    b.w.apply(vec![Effect::RemoveBuff {
        unit: me,
        kind: BuffType::ATTACK,
        magic: MagicId(skills::AARVAD),
        reason: BuffEnd::Cancelled,
    }]);
    assert!(b.unit().buffs.get(BuffType::ATTACK).is_none(), "cancelled");
    assert_eq!(
        b.player().buffed_terms(&b.content).final_attack_percent,
        100
    );
}

/// The inverse: the removal of a buff restores every input and the recalc's values exactly.
#[test]
fn buff_removal_restores_the_inputs_exactly() {
    let mut b = Buffs::new();
    let neutral = b.player().buffed_terms(&b.content);
    let derived = b.player().derived;
    for skill in [
        skills::AARVAD,
        skills::BEAST,
        skills::SHELTER,
        skills::CHOSEN,
    ] {
        b.cast(skill);
    }
    assert_eq!(b.unit().buffs.len(), 4);
    assert_ne!(
        b.player().derived,
        derived,
        "vacuum guard: the buffs moved the values"
    );
    let entries: Vec<(BuffType, MagicId)> =
        b.unit().buffs.iter().map(|x| (x.kind, x.magic)).collect();
    let me = b.me();
    // Ended before their time (a cancel): the apply phase's removal path.
    b.w.apply(
        entries
            .into_iter()
            .map(|(kind, magic)| Effect::RemoveBuff {
                unit: me,
                kind,
                magic,
                reason: BuffEnd::Cancelled,
            })
            .collect(),
    );
    assert_eq!(b.player().buffed_terms(&b.content), neutral);
    assert_eq!(b.player().derived, derived);
}

/// Review Focus 5: an equipment change between the apply and the expiry of a buff does not corrupt
/// the stats: the buff stored the exact amounts it wrote, so after the expiry the values are those of
/// the new equipment alone.
// covers-skill: buff-1 buff-2
#[test]
fn equipment_change_between_apply_and_expiry_keeps_the_stats_exact() {
    let mut b = Buffs::new();
    b.cast(skills::SHELTER);
    b.cast(skills::CHOSEN);
    let buffed = b.player().derived;
    // A vest of 30 defence and a ring of 500 HP put on while both run.
    let content = builder().build().unwrap();
    let player = b.w.instance.player_mut(b.p).unwrap();
    player
        .inventory
        .place(
            crate::item_rows::equip_at(4),
            crate::item_rows::instance(1, &vest(), 100),
            false,
        )
        .unwrap();
    player
        .inventory
        .place(
            crate::item_rows::equip_at(12),
            crate::item_rows::instance(2, &ring(), 100),
            false,
        )
        .unwrap();
    player.refresh_stats(&content, 0).unwrap();
    let both = player.derived;
    assert_eq!(
        both.total_ac,
        buffed.total_ac + 30,
        "the vest counts under the buff"
    );
    // The expiry: exactly the stats of the new equipment without any buff.
    player.unit.buffs = ro_game::buff::BuffSet::default();
    player.refresh_stats(&content, 0).unwrap();
    let bare = player.derived;
    assert_eq!(
        bare.total_ac,
        both.total_ac - 300,
        "Shelter's 300 out, the vest's 30 kept"
    );
    assert_eq!(
        bare.max_health,
        both.max_health - 2000,
        "Chosen's 2000 out, the ring's 500 kept"
    );
}

/// `magst` §4.2: a buff of an active kind is refused before any charge and the old one keeps running
/// (gate 8; the official session refused `Sprint` while it ran, `official-session-mining.md` §3); a
/// debuff of an active kind refreshes it.
#[test]
fn second_buff_of_an_active_type_is_refused_and_a_debuff_refreshes() {
    let mut b = Buffs::new();
    b.cast(skills::SHELTER);
    let first = *b.unit().buffs.get(BuffType::DEFENCE).unwrap();
    b.w.run(Duration::from_secs(2));
    let view_effects = {
        let view = b.w.instance.view();
        let placed = b.w.instance.player(b.p).unwrap();
        ro_game::magic::on_cast(
            &view,
            b.p,
            placed,
            &on_self(CASTING, skills::SHELTER),
            b.now(),
        )
    };
    assert_eq!(
        crate::harness::result_of(&view_effects),
        Some(Some(SkillFailedType::UnknowFailed)),
        "gate 8 refuses"
    );
    b.cast(skills::SHELTER);
    assert_eq!(
        *b.unit().buffs.get(BuffType::DEFENCE).unwrap(),
        first,
        "the old one runs on"
    );
    // A debuff refreshes.
    b.cast_at_monster(skills::TORTURE);
    let monster = UnitRef::Npc(b.w.npc);
    let torture = *b.w.unit(monster).buffs.get(BuffType::DEFENCE).unwrap();
    b.w.run(Duration::from_secs(3));
    b.w.run(Duration::from_secs(5));
    b.cast_at_monster(skills::TORTURE);
    let again = *b.w.unit(monster).buffs.get(BuffType::DEFENCE).unwrap();
    assert!(again.ends_at > torture.ends_at, "refreshed");
    assert_eq!(again.applied, torture.applied, "not stacked");
    assert_eq!(b.w.unit(monster).buffs.len(), 1);
}

/// The evidence on one buff type (`magst` §4.2; `tables/magic_type_4.md` question 2): a second
/// skill of an active buff type is refused like the same skill (the official refusals of a buff
/// still active, `official-session-mining.md` §3); a debuff of the type replaces whatever runs.
#[test]
fn same_buff_type_replaces_per_the_evidence() {
    let mut b = Buffs::new();
    b.cast(skills::SHELTER);
    b.cast(skills::DEF_300);
    assert_eq!(
        b.unit().buffs.get(BuffType::DEFENCE).unwrap().magic,
        MagicId(skills::SHELTER),
        "another skill of buff type 2 is refused while Shelter runs"
    );
    // A debuff of the same type replaces the buff.
    let me = b.me();
    b.land(me, skills::TORTURE);
    let entry = b.unit().buffs.get(BuffType::DEFENCE).unwrap();
    assert_eq!(entry.magic, MagicId(skills::TORTURE));
    assert!(entry.debuff);
    assert_eq!(entry.applied.defence, 0, "Shelter's 300 is gone");
}

/// K96 (study S23), deviation from the plan's name: a speed buff raises the limit the check judges
/// with through the speed slot, and pushes **no** s2c 0x24: a percent slot is not the run cap, and
/// the captured `Sprint` landings carry none (frame 4090: 0x08/0x01, 0x13/0x02, 0x23, 0x20).
// covers-skill: buff-6
#[test]
fn speed_buff_raises_the_speed_limit_without_a_0x24() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    assert!(
        b.run(1.5, 10) > 0,
        "vacuum guard: 1.5 times the run is refused unbuffed"
    );
    let cap = b.unit().speed.max_walk_speed();
    b.cast(crate::rows::SPRINT_112);
    assert_eq!(b.unit().speed.slot, SpeedSlot::Percent(150));
    assert_eq!(
        b.unit().speed.max_walk_speed(),
        cap,
        "the run cap does not move: no 0x24"
    );
    assert_eq!(b.run(1.5, 20), 0, "the check judges the raised speed");
}

/// A slow lowers the speed the check judges with: a run at the base is refused while it runs, and
/// accepted again after it.
// covers-skill: buff-40
#[test]
fn slow_lowers_it_and_the_check_judges_the_new_speed() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    assert_eq!(b.run(1.0, 5), 0, "vacuum guard: the run base passes");
    let me = b.me();
    b.land(me, skills::SLOW_40);
    assert_eq!(b.unit().speed.slot, SpeedSlot::Percent(50));
    assert!(b.run(1.0, 10) > 0, "the base is twice the slowed speed");
    assert_eq!(b.run(0.5, 5), 0, "the slowed speed passes");
    b.w.run(Duration::from_secs(5));
    assert!(b.unit().buffs.get(BuffType::SLOW).is_none(), "ended");
    assert_eq!(b.unit().speed.slot, SpeedSlot::Neutral);
    assert_eq!(b.run(1.0, 10), 0, "the base passes again");
}

/// Study S23: a stun fills the single freeze slot: the unit does not move, attack or cast until it
/// ends (Task 24's first gate, Task 25's gate 3).
// covers-skill: buff-47
#[test]
fn stun_fills_the_single_freeze_slot_and_stops_movement_and_actions() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    let me = b.me();
    b.land(me, skills::STUN_47);
    let frozen = b.unit().speed.freeze.expect("frozen");
    assert_eq!(frozen.magic, MagicId(skills::STUN_47));
    assert_eq!(frozen.until - b.now(), Duration::from_secs(3));
    assert_eq!(b.unit().effective_speed().cm_per_s, 0.0);
    assert!(b.run(0.5, 3) > 0, "no move");
    // No attack (Task 24's first gate).
    let request = ro_protocol::tcp::BasicAttackRequest {
        request_flag: 1,
        target_registry: ro_protocol::enums::ReplicationType::AiRep,
        target_actor_id: b.w.monster_actor(),
    };
    let outcome = {
        let view = b.w.instance.view();
        let placed = b.w.instance.player(b.p).unwrap();
        ro_game::combat::on_request(&view, b.p, placed, &request, b.now())
    };
    assert_eq!(
        outcome.refusal,
        Some(ro_game::combat::validate::AttackRefusal::CannotAct)
    );
    // No cast.
    let effects = {
        let view = b.w.instance.view();
        let placed = b.w.instance.player(b.p).unwrap();
        ro_game::magic::on_cast(
            &view,
            b.p,
            placed,
            &on_self(CASTING, skills::SHELTER),
            b.now(),
        )
    };
    assert_eq!(
        crate::harness::result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    // It ends with its clamp.
    b.w.run(Duration::from_secs(3));
    assert!(b.unit().speed.freeze.is_none());
    assert_eq!(b.run(0.5, 3), 0, "moves again");
    let outcome = {
        let view = b.w.instance.view();
        let placed = b.w.instance.player(b.p).unwrap();
        ro_game::combat::on_request(&view, b.p, placed, &request, b.now())
    };
    assert_ne!(
        outcome.refusal,
        Some(ro_game::combat::validate::AttackRefusal::CannotAct),
        "vacuum guard: it may act again"
    );
    // A stunned monster does not move or swing either.
    let monster = UnitRef::Npc(b.w.npc);
    b.land(monster, skills::STUN_47);
    assert!(b.w.unit(monster).is_frozen(b.now()));
}

/// Study S23: a new freeze overwrites the old one (one slot, the last write).
#[test]
fn new_freeze_overwrites_the_old_one() {
    let mut b = Buffs::new();
    let me = b.me();
    b.land(me, skills::STUN_47);
    let first = b.unit().speed.freeze.unwrap();
    b.w.run(Duration::from_secs(2));
    b.land(me, skills::STUN_47);
    let second = b.unit().speed.freeze.unwrap();
    assert_eq!(
        second.until - first.until,
        Duration::from_secs(2),
        "overwritten, not added"
    );
    assert_eq!(b.unit().buffs.len(), 1, "one stun entry");
}

/// Review Focus 5: when a maximum-HP buff ends, the maximum goes back and the current HP is clamped
/// to it in the same tick; the stats come back exactly.
// covers-skill: buff-1
#[test]
fn buff_expiry_restores_stats_and_clamps_hp() {
    let mut b = Buffs::new();
    let max = b.unit().max_health;
    let hp = b.unit().health;
    b.cast(skills::CHOSEN);
    assert_eq!(b.unit().max_health, max + 2000);
    // Observed (`Chosen`'s four records): the current HP rises by the amount too.
    assert_eq!(b.unit().health, hp + 2000);
    b.w.instance.player_mut(b.p).unwrap().unit.health = max + 1500;
    b.w.run(Duration::from_secs(900));
    assert!(
        b.unit().buffs.get(BuffType::MAX_HEALTH).is_none(),
        "expired"
    );
    assert_eq!(b.unit().max_health, max);
    assert_eq!(b.unit().health, max, "clamped to the restored maximum");
}

/// Death (`guessed (HDKO)`; observed at the dead Priest: every buff ended in the death frame) removes
/// the over-time slots and every buff, and the freeze.
#[test]
fn death_removes_slots_and_non_saved_buffs() {
    let mut b = Buffs::new();
    b.cast(skills::SHELTER);
    b.cast(skills::AARVAD);
    let me = b.me();
    b.land(me, skills::STUN_47);
    assert_eq!(b.unit().buffs.len(), 3);
    b.w.apply(vec![Effect::Kill {
        unit: me,
        killer: None,
    }]);
    assert!(matches!(b.unit().life, Life::Dead { .. }));
    assert!(b.unit().buffs.is_empty(), "every buff ended");
    assert!(b.unit().speed.freeze.is_none());
    assert!(b.unit().combat.over_time.is_empty());
    // A monster's debuffs go with its death too.
    let monster = UnitRef::Npc(b.w.npc);
    b.land(monster, skills::TORTURE);
    assert!(!b.w.unit(monster).buffs.is_empty());
    b.w.apply(vec![Effect::Kill {
        unit: monster,
        killer: Some(me),
    }]);
    assert!(b.w.unit(monster).buffs.is_empty());
}

/// K352 (2), the user's official play: at a death every buff and debuff of a skill ends, while the buff of a
/// consumed item (a scroll, a potion) goes on after the respawn with its time; a pending saved buff of an item
/// stays pending too. Which buffs are an item's is the save's rule (`buff::saved::item_buff`, K158). How the
/// client is told at the death (the s2c 0x11 ends) still waits for a capture of a death with buffs.
#[test]
fn a_death_ends_the_skill_buffs_and_keeps_the_item_buffs() {
    let mut b = Buffs::new();
    b.cast(skills::SHELTER);
    let me = b.me();
    b.land(me, skills::STRENGTH_SCROLL);
    b.land(me, skills::STUN_47);
    assert_eq!(b.unit().buffs.len(), 3, "vacuum guard: three entries");
    let scroll_ends = b
        .unit()
        .buffs
        .iter()
        .find(|buff| buff.magic == MagicId(skills::STRENGTH_SCROLL))
        .map(|buff| buff.ends_at)
        .unwrap();
    {
        let player = b.w.instance.player_mut(b.p).unwrap();
        player.restore = vec![
            ro_game::buff::Pending {
                magic: MagicId(skills::STRENGTH_SCROLL),
                left: Duration::from_secs(300),
            },
            ro_game::buff::Pending {
                magic: MagicId(skills::CHOSEN),
                left: Duration::from_secs(300),
            },
        ];
    }
    b.w.apply(vec![Effect::Kill {
        unit: me,
        killer: None,
    }]);
    assert!(matches!(b.unit().life, Life::Dead { .. }));
    let left: Vec<(MagicId, Instant)> = b
        .unit()
        .buffs
        .iter()
        .map(|buff| (buff.magic, buff.ends_at))
        .collect();
    assert_eq!(left, [(MagicId(skills::STRENGTH_SCROLL), scroll_ends)]);
    let pending: Vec<MagicId> = b.player().restore.iter().map(|p| p.magic).collect();
    assert_eq!(pending, [MagicId(skills::STRENGTH_SCROLL)]);
}

/// The expiry pass costs nothing for a unit without buffs: it proposes nothing for it.
#[test]
fn units_without_buffs_cost_nothing_in_the_expiry_pass() {
    let mut b = Buffs::new();
    for c in 20..60 {
        b.w.add_player(c, 500.0);
    }
    let mut out = Vec::new();
    b.w.instance
        .compute(b.now() + Duration::from_secs(10_000), &mut out);
    assert!(
        !out.iter()
            .any(|e| matches!(e, Effect::RemoveBuff { .. } | Effect::EndFreeze { .. })),
        "{out:?}"
    );
    // Vacuum guard: one ended buff is proposed once.
    b.cast(skills::CHOSEN);
    let mut out = Vec::new();
    b.w.instance
        .compute(b.now() + Duration::from_secs(10_000), &mut out);
    assert_eq!(
        out.iter()
            .filter(|e| matches!(e, Effect::RemoveBuff { .. }))
            .count(),
        1
    );
}

/// `magst` §4.4, K158: a pending saved buff is replayed at the entry through its type-4 row with
/// the time it has left, without validation, cost or cooldown, and without the landing's heal.
#[test]
fn saved_buff_replays_with_its_remaining_time_and_no_cost() {
    let mut b = Buffs::new();
    let mana = b.unit().mana;
    let health = b.unit().health;
    {
        let player = b.w.instance.player_mut(b.p).unwrap();
        player.restore = vec![ro_game::buff::Pending {
            magic: MagicId(skills::CHOSEN),
            left: Duration::from_secs(300),
        }];
        // Not on the bar and on cooldown: a replay needs neither.
        player.skill_bar.clear();
        player.unit.combat.cooldowns.stamp(
            MagicId(skills::CHOSEN),
            b.w.start + Duration::from_secs(10_000),
        );
    }
    b.w.step();
    let chosen = b
        .unit()
        .buffs
        .get(BuffType::MAX_HEALTH)
        .copied()
        .expect("replayed");
    assert_eq!(chosen.ends_at - b.now(), Duration::from_secs(300));
    assert_eq!(b.unit().mana, mana, "no cost");
    assert_eq!(b.unit().health, health, "no heal");
    assert!(b.player().restore.is_empty(), "replayed once");
}

/// HDKO `ME:4669-4724`: a player cancels only its own buffs, never a debuff (c2s 0x22).
#[test]
fn a_cancel_never_ends_a_debuff() {
    let mut b = Buffs::new();
    let me = b.me();
    b.land(me, skills::SLOW_40);
    let cancel = |skill: i32| {
        TcpMessage::BuffCancelRequest(ro_protocol::tcp::BuffCancelRequest {
            skill_id: skill as u32,
        })
    };
    b.w.send(ME, cancel(skills::SLOW_40));
    b.w.step();
    assert!(
        b.unit().buffs.get(BuffType::SLOW).is_some(),
        "the slow stays"
    );
    // Vacuum guard: an own buff ends.
    b.cast(skills::SHELTER);
    b.w.send(ME, cancel(skills::SHELTER));
    b.w.step();
    assert!(b.unit().buffs.get(BuffType::DEFENCE).is_none());
}

/// Review I-1: the player's own cancel (c2s 0x22) of its speed buff frees it from neither a stun nor
/// a slow. Under a stun the cancel is ignored and the player still can neither attack nor cast until
/// the stun's own end, also when the speed buff runs out under the stun (a speed removal releases the
/// client's movement only); under a slow the cancel is ignored and the slow keeps the slot.
#[test]
fn a_cancel_of_the_speed_buff_frees_from_neither_a_stun_nor_a_slow() {
    use ro_game::combat::validate::AttackRefusal;
    let sprint = crate::rows::SPRINT_112;
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    b.cast(sprint);
    let me = b.me();
    b.land(me, skills::STUN_47);
    b.cancel(sprint);
    assert!(
        b.unit().buffs.get(BuffType::SPEED).is_some(),
        "the cancel is ignored under a stun"
    );
    assert_eq!(b.attack_refusal(), Some(AttackRefusal::CannotAct));
    assert_eq!(
        b.cast_result(skills::SHELTER),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    // Sprint runs out (10 s) while a new stun runs (3 s from 8.9 s): the actions stay locked.
    b.w.run(Duration::from_millis(7_800));
    b.land(me, skills::STUN_47);
    let stun_end = b.unit().buffs.get(BuffType::STUN).unwrap().ends_at;
    while b.unit().buffs.get(BuffType::SPEED).is_some() {
        b.w.step();
    }
    assert!(
        b.now() < stun_end,
        "vacuum guard: Sprint ended under the stun"
    );
    assert_eq!(b.attack_refusal(), Some(AttackRefusal::CannotAct));
    assert_eq!(
        b.cast_result(skills::SHELTER),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    while b.now() < stun_end {
        b.w.step();
    }
    assert_ne!(
        b.attack_refusal(),
        Some(AttackRefusal::CannotAct),
        "vacuum guard: it acts again after the stun"
    );
    // A slow on a sped-up player: the cancel of the speed buff is ignored, the slow keeps the slot.
    b.w.run(Duration::from_secs(6));
    b.cast(sprint);
    assert!(
        b.unit().buffs.get(BuffType::SPEED).is_some(),
        "vacuum guard"
    );
    b.land(me, skills::SLOW_40);
    assert_eq!(b.unit().speed.slot, SpeedSlot::Percent(50));
    b.cancel(sprint);
    assert!(b.unit().buffs.get(BuffType::SPEED).is_some());
    assert_eq!(b.unit().speed.slot, SpeedSlot::Percent(50), "still slowed");
    // Vacuum guard: without the slow the same cancel ends it.
    while b.unit().buffs.get(BuffType::SLOW).is_some() {
        b.w.step();
    }
    b.cancel(sprint);
    assert!(b.unit().buffs.get(BuffType::SPEED).is_none());
}

/// Review I-4: a slow or a stun refreshed in the very tick its entry ends survives (the landing is
/// computed before the expiry pass): the end removes only the entry it saw, and the freeze of the new
/// stun holds.
#[test]
fn a_refresh_in_the_expiry_tick_survives() {
    let mut b = Buffs::new();
    {
        // The monster hits back while the test waits: the warrior must outlive it.
        let unit = &mut b.w.instance.player_mut(b.p).unwrap().unit;
        unit.max_health = 1_000_000;
        unit.health = 1_000_000;
    }
    b.w.run(Duration::from_secs(1));
    let monster = UnitRef::Npc(b.w.npc);
    for (skill, kind, secs) in [
        (skills::SLOW_40, BuffType::SLOW, 5),
        (skills::STUN_47, BuffType::STUN, 3),
    ] {
        b.cast_at_monster(skill);
        let first =
            b.w.unit(monster)
                .buffs
                .get(kind)
                .copied()
                .expect("vacuum guard: landed");
        while b.now() + crate::world::TICK < first.ends_at {
            b.w.step();
        }
        // The next cast lands in the tick the first entry ends.
        b.cast_at_monster(skill);
        assert_eq!(b.now(), first.ends_at, "vacuum guard: the expiry tick");
        let second =
            b.w.unit(monster)
                .buffs
                .get(kind)
                .copied()
                .expect("the refresh survives its predecessor's end");
        assert_eq!(second.ends_at, first.ends_at + Duration::from_secs(secs));
        if kind == BuffType::STUN {
            assert!(
                b.w.unit(monster).is_frozen(b.now()),
                "the new stun's freeze holds"
            );
            assert!(b.w.unit(monster).speed.freeze.is_some());
        }
        // Let it end for the next round.
        while b.w.unit(monster).buffs.get(kind).is_some() {
            b.w.step();
        }
    }
}

/// Review m-A: a death before the replay ends the pending saved buffs like the running ones (Task
/// 26's death ends every buff), so nothing replays after the revival and the HP the entry's clamp
/// took off is not given back on top of the revival.
#[test]
fn a_death_before_the_replay_ends_the_pending_saved_buffs() {
    let mut b = Buffs::new();
    {
        let player = b.w.instance.player_mut(b.p).unwrap();
        player.restore = vec![ro_game::buff::Pending {
            magic: MagicId(skills::CHOSEN),
            left: Duration::from_secs(300),
        }];
        player.restore_health = 500;
    }
    let me = b.me();
    b.w.apply(vec![Effect::Kill {
        unit: me,
        killer: None,
    }]);
    assert!(
        matches!(b.unit().life, Life::Dead { .. }),
        "vacuum guard: dead"
    );
    assert!(
        b.player().restore.is_empty(),
        "the pending buffs end with the death"
    );
    assert_eq!(b.player().restore_health, 0);
    assert_eq!(b.player().saved_health(), 0, "a save writes the dead HP");
}

/// Review m-F (RE `task-28-buffs.md` at `8911cb16`): a type-4 attack buff raises the basic-attack
/// damage against a monster. The monster branch of `GetDamage` reads `m_sTotalHit` times
/// `m_bAttackAmount` and never the player-only `m_bPlayerAttackAmount`; the buff lands in the
/// recalc's `m_sTotalHit`, so the attack term and the damage of the same roll rise by its percent,
/// and `m_bPlayerAttackAmount` stays neutral.
#[test]
fn an_attack_buff_raises_the_basic_attack_damage_against_a_monster() {
    use ro_game::combat::damage::{Terms, get_damage, terms};
    let mut b = Buffs::new();
    let monster = UnitRef::Npc(b.w.npc);
    let settings = ro_game::combat::settings::CombatSettings::from_mechanics(&b.content.mechanics);
    let measure = |b: &Buffs| {
        let view = b.w.instance.view();
        let a = ro_game::combat::attack::fields_of(&view, b.me()).unwrap();
        let t = ro_game::combat::attack::fields_of(&view, monster).unwrap();
        let Terms::Computed { ap, .. } = terms(&a, &t).unwrap() else {
            panic!("a computed attack term")
        };
        let mut streams = ro_game::random_stream::UnitStreams::seeded(11);
        let damage = get_damage(&a, &t, None, &mut streams, &settings, b.now())
            .unwrap()
            .damage;
        (a, ap, damage)
    };
    let (unbuffed, ap, damage) = measure(&b);
    assert!(damage > 0, "vacuum guard: the seeded roll hits");
    assert_eq!(
        ap,
        i32::from(unbuffed.attack_amount) * unbuffed.total_hit,
        "the monster branch's attack term: m_bAttackAmount × m_sTotalHit"
    );
    b.cast(skills::AARVAD);
    let (buffed, buffed_ap, buffed_damage) = measure(&b);
    assert_eq!(buffed.total_hit, unbuffed.total_hit * 150 / 100);
    assert_eq!(buffed.attack_amount, unbuffed.attack_amount);
    assert_eq!(
        buffed.player_attack_amount, 100,
        "the player-only multiplier stays neutral"
    );
    assert_eq!(
        buffed_ap,
        i32::from(buffed.attack_amount) * buffed.total_hit,
        "the buff is in the attack term the monster branch reads"
    );
    assert!(buffed_ap > ap);
    assert!(
        buffed_damage > damage,
        "the same roll deals more: {damage} → {buffed_damage}"
    );
}

/// A food of a profession (`BuffType` 209, crafting experience) is the player's own buff: a second one is
/// refused and the first keeps its time, and the player can cancel it (c2s 0x22). Its cast is accepted since
/// the professions read its kind (it was refused by K222 before); the entry is put on as a landing would.
#[test]
fn a_food_is_a_buff_the_player_can_cancel() {
    let food = BuffType::CRAFTING_EXPERIENCE;
    let mut b = Buffs::new();
    assert_eq!(
        b.cast_result(skills::EGGPLANT),
        Some(None),
        "it does something"
    );
    let me = b.me();
    let effect = b.buff_effect(me, skills::EGGPLANT);
    let Effect::ApplyBuff { buff, .. } = &effect else {
        panic!("{effect:?}")
    };
    let buff = *buff;
    assert!(!buff.debuff, "the player's own");
    b.w.apply(vec![effect.clone()]);
    let ends_at = b.unit().buffs.get(food).expect("landed").ends_at;
    b.w.run(Duration::from_secs(2));
    // A second food, judged on its own: the plan refuses it (an active buff of its kind), and an entry that
    // came anyway is refused at apply.
    let ends_at_again = ends_at + Duration::from_secs(2);
    b.w.apply(vec![Effect::ApplyBuff {
        to: me,
        buff: ro_game::buff::Buff {
            ends_at: ends_at_again,
            ..buff
        },
    }]);
    assert_eq!(
        b.unit().buffs.get(food).map(|f| f.ends_at),
        Some(ends_at),
        "one runs"
    );
    b.cancel(skills::EGGPLANT);
    assert!(b.unit().buffs.get(food).is_none(), "cancelled");
}
