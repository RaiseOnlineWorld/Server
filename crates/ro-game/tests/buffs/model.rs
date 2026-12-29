//! The buff model without an instance: the set, its exact amounts, the column choice, the inputs, the
//! speed fold, the freeze clamp and the kept buffs of a save.

use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::MagicId;
use ro_game::buff::plan::{self, Source, Victim, VictimRefusal};
use ro_game::buff::speed::{FreezeClamp, fold};
use ro_game::buff::{
    AppliedAmounts, Buff, BuffChange, BuffSet, BuffType, ColumnSet, CombatInputs, SavedBuff,
    SpeedChange, Unbuffed, amounts, columns, erase, is_debuff, write,
};
use ro_game::combat::CombatFields;
use ro_game::movement::SpeedSlot;
use ro_game::player::RecalcTerms;
use ro_game::random_stream::FRandomStream;
use ro_game::unit::{PlayerId, Unit, UnitRef};

use crate::skills::{self, row};

fn me() -> UnitRef {
    UnitRef::Player(PlayerId::default())
}

/// A buff of `kind` from skill `magic` ending `secs` after `now`.
fn buff(magic: i32, kind: BuffType, debuff: bool, speed: i32, now: Instant, secs: u64) -> Buff {
    Buff {
        magic: MagicId(magic),
        kind,
        ends_at: now + Duration::from_secs(secs),
        caster: me(),
        applied: AppliedAmounts::default(),
        debuff,
        speed_percent: speed,
    }
}

fn unit() -> Unit {
    crate::common::player(&crate::common::warrior_row(), 1).unit
}

fn source(magic: i32, offensive: bool) -> Source {
    Source {
        caster: me(),
        magic: MagicId(magic),
        offensive,
        status_rate: None,
    }
}

fn set_of(kind: BuffType) -> ColumnSet {
    columns(kind).expect("a kind of the table")
}

fn stream() -> FRandomStream {
    ro_game::random_stream::UnitStreams::seeded(7).a
}

/// Study S22: the set holds one entry per `BuffType`; two skills of one kind share the entry, two
/// kinds are two entries.
#[test]
fn buff_set_holds_one_entry_per_buff_type() {
    let now = Instant::now();
    let mut set = BuffSet::default();
    assert!(matches!(
        set.apply(buff(
            skills::SHELTER,
            BuffType::DEFENCE,
            false,
            100,
            now,
            900
        )),
        BuffChange::Applied { replaced: None, .. }
    ));
    assert!(matches!(
        set.apply(buff(
            skills::CHOSEN,
            BuffType::MAX_HEALTH,
            false,
            100,
            now,
            900
        )),
        BuffChange::Applied { replaced: None, .. }
    ));
    assert_eq!(set.len(), 2, "two kinds, two entries");
    // A second skill of an active kind: one entry per kind (the buff is refused).
    assert_eq!(
        set.apply(buff(
            skills::DEF_300,
            BuffType::DEFENCE,
            false,
            100,
            now,
            3600
        )),
        BuffChange::Refused {
            kind: BuffType::DEFENCE
        }
    );
    assert_eq!(set.len(), 2);
    assert_eq!(
        set.get(BuffType::DEFENCE).unwrap().magic,
        MagicId(skills::SHELTER)
    );
}

/// `magst` §4.2 (the invariant): an entry stores the exact amounts it wrote; removing it subtracts
/// them, so the inputs come back to what they were, whatever else changed in between.
#[test]
fn buff_stores_the_exact_amounts_it_added_and_removal_subtracts_them() {
    let shelter = row(skills::SHELTER, 2, 900, |r| r.defense = 300);
    let aarvad = row(skills::AARVAD, 4, 240, |r| r.attack = 150);
    let beast = row(skills::BEAST, 7, 700, |r| r.strength = 30);
    let base = Unbuffed { max_health: 4154 };
    let a = amounts(set_of(BuffType::DEFENCE), &shelter, base);
    let b = amounts(set_of(BuffType::ATTACK), &aarvad, base);
    let c = amounts(set_of(BuffType::STATS), &beast, base);
    assert_eq!(a.defence, 300, "Shelter: +300 flat (observed)");
    assert_eq!(
        b.attack_percent, 50,
        "Aarvad's Myth: the final percent 100 → 150"
    );
    assert_eq!(
        c.stats.strength, 30,
        "Strength of the Beast: STR +30 (observed)"
    );
    let neutral = CombatInputs::new(RecalcTerms::neutral(true, 85));
    let mut inputs = neutral;
    for amounts in [&a, &b, &c] {
        write(amounts, &mut inputs);
    }
    assert_eq!(inputs.recalc.bonus_defence, 300);
    assert_eq!(inputs.recalc.final_attack_percent, 150);
    assert_eq!(inputs.recalc.skill_bonus.strength, 30);
    // Removed in another order: exact.
    erase(&b, &mut inputs);
    assert_eq!(inputs.recalc.final_attack_percent, 100);
    erase(&a, &mut inputs);
    erase(&c, &mut inputs);
    assert_eq!(inputs, neutral, "every input back to its neutral value");
    // The set's terms are the sum of its entries' stored amounts.
    let now = Instant::now();
    let mut set = BuffSet::default();
    let mut s = buff(skills::SHELTER, BuffType::DEFENCE, false, 100, now, 900);
    s.applied = a;
    let mut t = buff(skills::AARVAD, BuffType::ATTACK, false, 100, now, 240);
    t.applied = b;
    set.apply(s);
    set.apply(t);
    assert_eq!(set.terms(), a.plus(&b));
    set.remove(BuffType::DEFENCE);
    assert_eq!(set.terms(), b);
}

/// `magst` §3.4: a debuff of an active kind refreshes it, and its percent reads the stat without the
/// old entry: an 80 % maximum-HP debuff cast twice takes 20 % of the unbuffed maximum both times
/// (HDKO's first version read the debuffed maximum, so the curse grew weaker each time).
#[test]
fn replaced_debuff_is_removed_before_the_percent_is_read() {
    let wither = row(skills::WITHER, 1, 60, |r| r.maximum_health_percent = 80);
    assert!(is_debuff(&wither));
    let now = Instant::now();
    let mut u = unit();
    u.max_health = 1000;
    u.health = 1000;
    let victim = Victim {
        who: me(),
        unit: &u,
        fields: None,
    };
    let first = plan::victim(
        &source(skills::WITHER, true),
        &wither,
        &victim,
        Duration::from_secs(60),
        now,
        &mut stream(),
    )
    .unwrap();
    assert_eq!(first.applied.max_health, -200, "20 % of 1000");
    // The unit as the first one left it: 800 with the entry.
    u.buffs.apply(first);
    u.max_health = 800;
    let victim = Victim {
        who: me(),
        unit: &u,
        fields: None,
    };
    let later = now + Duration::from_secs(5);
    let second = plan::victim(
        &source(skills::WITHER, true),
        &wither,
        &victim,
        Duration::from_secs(60),
        later,
        &mut stream(),
    )
    .unwrap();
    assert_eq!(
        second.applied.max_health, -200,
        "the old entry is out before the percent is read (not 20 % of 800)"
    );
    assert!(matches!(
        u.buffs.apply(second),
        BuffChange::Applied {
            replaced: Some(_),
            ..
        }
    ));
    assert_eq!(u.buffs.terms().max_health, -200, "a refresh, not a stack");
}

/// R-PROTO-1: a buff type without a column set (a Rise type without a row in `buff::kinds`, as 211, an
/// unknown type) applies nothing: an entry with its duration,
/// no amounts; never "all columns".
#[test]
fn unknown_buff_type_applies_nothing() {
    /// `Staff Defence Scroll` (its own `BuffType` 233 has a column set since Phase 4's skill gaps): here under
    /// 211, which no column set names (test columns).
    const STAFF_SCROLL: i32 = 30_028_429;
    const UNKNOWN: i32 = 211;
    let scroll = row(STAFF_SCROLL, UNKNOWN, 600, |r| {
        r.defense = 300;
        r.maximum_health = 2000;
        r.attack = 150;
        r.strength = 30;
        r.movement_speed_percent = 150;
    });
    assert_eq!(columns(BuffType(UNKNOWN)), None);
    assert_eq!(columns(BuffType(999)), None);
    let u = unit();
    let victim = Victim {
        who: me(),
        unit: &u,
        fields: None,
    };
    let now = Instant::now();
    let b = plan::victim(
        &source(STAFF_SCROLL, false),
        &scroll,
        &victim,
        Duration::from_secs(600),
        now,
        &mut stream(),
    )
    .unwrap();
    assert!(b.applied.is_empty(), "{:?}", b.applied);
    assert_eq!(b.ends_at - now, Duration::from_secs(600));
    // Vacuum guard: the same columns under a known type do apply.
    let known = row(skills::SHELTER, 2, 900, |r| r.defense = 300);
    let b = plan::victim(
        &source(skills::SHELTER, false),
        &known,
        &victim,
        Duration::from_secs(900),
        now,
        &mut stream(),
    )
    .unwrap();
    assert_eq!(b.applied.defence, 300);
    assert!(columns(BuffType(UNKNOWN)).is_none() && !b.applied.is_empty());
}

/// Study S23: the movement slot is one pure function of the set and its last speed change: an
/// assignment puts the assigned entry's `Speed`, a reset makes it neutral, whatever else runs.
#[test]
fn speed_fold_is_a_pure_function_of_the_set_and_the_last_change() {
    let now = Instant::now();
    let mut set = BuffSet::default();
    set.apply(buff(1, BuffType::SPEED, false, 150, now, 10));
    set.apply(buff(2, BuffType::SLOW, true, 50, now, 5));
    assert_eq!(
        fold(&set, SpeedChange::Assigned(BuffType::SPEED)),
        SpeedSlot::Percent(150)
    );
    assert_eq!(
        fold(&set, SpeedChange::Assigned(BuffType::SLOW)),
        SpeedSlot::Percent(50)
    );
    assert_eq!(fold(&set, SpeedChange::Reset), SpeedSlot::Neutral);
    // The same inputs, the same answer (no hidden state), and the set's own slot is the fold of its
    // last change.
    assert_eq!(
        fold(&set, SpeedChange::Assigned(BuffType::SLOW)),
        SpeedSlot::Percent(50)
    );
    assert_eq!(set.speed(), fold(&set, set.last_speed()));
    // An assignment of an entry that is gone, or of a `Speed` beyond u16, is neutral.
    assert_eq!(
        fold(&BuffSet::default(), SpeedChange::Assigned(BuffType::SPEED)),
        SpeedSlot::Neutral
    );
    let mut absurd = BuffSet::default();
    absurd.apply(buff(3, BuffType::SPEED, false, 70_000, now, 10));
    assert_eq!(absurd.speed(), SpeedSlot::Neutral);
}

/// `gap1` G-P3-14 … 16 (verified client rule): a speed entry and a slow entry are two entries with
/// their own ends, and one movement value: the last applied one.
#[test]
fn speed_and_slow_are_two_entries_and_one_movement_value() {
    let now = Instant::now();
    let mut set = BuffSet::default();
    set.apply(buff(1, BuffType::SPEED, false, 150, now, 10));
    assert_eq!(set.speed(), SpeedSlot::Percent(150));
    // A slow on a sped-up unit is allowed (the reverse is refused).
    assert!(matches!(
        set.apply(buff(2, BuffType::SLOW, true, 50, now, 5)),
        BuffChange::Applied { .. }
    ));
    assert_eq!(set.len(), 2, "two entries, each with its own end");
    assert_ne!(
        set.get(BuffType::SPEED).unwrap().ends_at,
        set.get(BuffType::SLOW).unwrap().ends_at
    );
    assert_eq!(
        set.speed(),
        SpeedSlot::Percent(50),
        "one movement value: the last write"
    );
    // A speed buff while a slow runs is refused (`ME:3565-3569`).
    let mut slowed = BuffSet::default();
    slowed.apply(buff(2, BuffType::SLOW, true, 50, now, 5));
    assert!(matches!(
        slowed.apply(buff(1, BuffType::SPEED, false, 150, now, 10)),
        BuffChange::Refused { .. }
    ));
}

/// `gap1` G-P3-14 (verified): a removal resets the slot to neutral even while another speed effect
/// is active.
#[test]
fn remove_resets_the_slot_while_another_effect_is_active() {
    let now = Instant::now();
    let mut set = BuffSet::default();
    set.apply(buff(1, BuffType::SPEED, false, 150, now, 10));
    set.apply(buff(2, BuffType::SLOW, true, 50, now, 5));
    set.remove(BuffType::SPEED);
    assert!(set.get(BuffType::SLOW).is_some(), "the slow still runs");
    assert_eq!(set.speed(), SpeedSlot::Neutral, "reset all the same");
    // Expiry is a removal too.
    let mut set = BuffSet::default();
    set.apply(buff(2, BuffType::SLOW, true, 50, now, 5));
    set.apply(buff(1, BuffType::MEDITATE, true, 1, now, 30));
    let changes = set.expire(now + Duration::from_secs(5));
    assert_eq!(changes.len(), 1);
    assert_eq!(set.speed(), SpeedSlot::Neutral);
}

/// `blk3` R3-07 (verified decompile of `SetFrezePlayer`): the freeze ends clamp(duration, 1 s, 5 s)
/// after it starts, like the client's, from the keys `FreezeMinMs` and `FreezeMaxMs`.
#[test]
fn freeze_end_is_clamped_like_the_client() {
    let mechanics = &crate::common::content().mechanics;
    let clamp = FreezeClamp::of(mechanics);
    assert_eq!(
        (clamp.min, clamp.max),
        (Duration::from_secs(1), Duration::from_secs(5))
    );
    let now = Instant::now();
    for (row_ms, held_ms) in [
        (200, 1000),
        (1000, 1000),
        (3000, 3000),
        (5000, 5000),
        (60_000, 5000),
    ] {
        let f = clamp.freeze(MagicId(9), Duration::from_millis(row_ms), now);
        assert_eq!(f.until - now, Duration::from_millis(held_ms), "{row_ms} ms");
        assert_eq!(f.magic, MagicId(9));
    }
}

/// P9-575 (RE fcd31dc66): Toxic Dagger's `BuffType` 45 lowers the dagger defence by its one
/// `SpecialAmount` and leaves the bow defence at its neutral 100 (HDKO's bow part is not Rise's).
#[test]
fn the_dagger_defence_debuff_leaves_the_bow_defence_alone() {
    let toxic = row(1, 45, 10, |r| r.special_amount = 10);
    let mut inputs = CombatInputs::new(RecalcTerms::neutral(true, 85));
    let base = Unbuffed { max_health: 1000 };
    write(
        &amounts(set_of(BuffType::DAGGER_DEFENCE), &toxic, base),
        &mut inputs,
    );
    let mut fields = CombatFields::default();
    let before = fields.clone();
    ro_game::buff::fields::write_player_fields(&inputs.fields, &mut fields);
    assert_eq!(
        fields.dagger_r_amount,
        before.dagger_r_amount - 10,
        "vacuum guard: the dagger defence falls by the row's 10"
    );
    assert_eq!(fields.bow_r_amount, before.bow_r_amount);
}

/// Porting rule 7: an OPEN field whose meaning is only "a buff writes it" keeps its neutral value:
/// every known column set written leaves the unread inputs as they were.
#[test]
fn unread_open_fields_keep_their_neutral_value() {
    let full = row(1, 2, 10, |r| {
        r.defense = 100;
        r.maximum_health = 500;
        r.attack = 150;
        r.strength = 5;
        r.special_amount = 20;
        r.attack_speed_percent = 140;
        r.resistances.fire = 30;
    });
    let neutral = CombatInputs::new(RecalcTerms::neutral(true, 85));
    let mut inputs = neutral;
    let base = Unbuffed { max_health: 1000 };
    for kind in [
        BuffType::MAX_HEALTH,
        BuffType::DEFENCE,
        BuffType::ATTACK,
        BuffType::SPEED,
        BuffType::STATS,
        BuffType::RESISTANCES,
        BuffType::WEAPON_DAMAGE,
        BuffType::WEAPON_DEFENCE,
        BuffType::DAGGER_DEFENCE,
        BuffType::STUN,
        BuffType::UNDYING,
        BuffType::DEBUFF_IMMUNITY,
        BuffType::EXPERIENCE,
        BuffType::BATTLE_POINTS,
    ] {
        write(&amounts(set_of(kind), &full, base), &mut inputs);
    }
    let r = &inputs.recalc;
    let n = &neutral.recalc;
    assert_ne!(
        r.bonus_defence, n.bonus_defence,
        "vacuum guard: something was written"
    );
    assert_eq!(
        r.final_defence_percents, n.final_defence_percents,
        "OPEN(+0x154C/+0x14E0/+0x1554)"
    );
    assert_eq!(r.debuff, n.debuff, "OPEN(+0xAAE …)");
    assert_eq!(
        r.weapon_kind_reduction_percent, n.weapon_kind_reduction_percent,
        "OPEN(+0x14F4)"
    );
    assert_eq!(
        (r.hit_rate_amount, r.avoid_rate_amount),
        (n.hit_rate_amount, n.avoid_rate_amount)
    );
    assert_eq!(r.attack_amount_secondary, n.attack_amount_secondary);
    assert_eq!(r.bonus_attack, n.bonus_attack);
    // The damage bodies' OPEN inputs a buff does not name stay neutral too.
    let mut fields = CombatFields::default();
    let before = fields.clone();
    ro_game::buff::fields::write_monster_fields(&inputs.fields, &mut fields);
    assert_eq!(
        fields.absorb_count, before.absorb_count,
        "OPEN(+0x14D8): BuffType 248 is not built"
    );
    assert_eq!(
        fields.mana_burn_percent, before.mana_burn_percent,
        "OPEN(+0x14E4): BuffType 253"
    );
    assert_eq!(
        fields.basic_attack_block, before.basic_attack_block,
        "OPEN(+0x14D4)"
    );
    assert_eq!(
        fields.attack_speed_mult, before.attack_speed_mult,
        "m_fRAttackSpeedMult"
    );
    assert_eq!((fields.block_physical, fields.block_magic), (false, false));
    assert_eq!(fields.affect_damage_pct, before.affect_damage_pct);
    assert_eq!(
        fields.attack_amount, before.attack_amount,
        "m_bAttackAmount"
    );
    assert_eq!(fields.player_attack_amount, before.player_attack_amount);
}

/// P9-169 (`docs/phase-9/re-p9-168-169-type4-buff-fields.md`, build 3794): the type-4 handler
/// `FUN_14568b450` owns the field block `+0x14D4` (refusal), `+0x14D8` (absorb, `BuffType` 248),
/// `+0x14DC` (attack percent) and `+0x14E4` (mana burn, `BuffType` 253); the types 10 (magic
/// attack), 11 (experience) and 16 (gold) write their own gain fields, none of these four. Pinned:
/// rows of the three types with every column filled write something (their own input) and leave
/// the four fields as they were. Which offsets their own gain fields have is not resolved and is not
/// pinned here.
#[test]
fn magic_attack_experience_and_gold_buffs_write_none_of_the_0x14d4_to_0x14e4_fields() {
    let full = row(1, 10, 10, |r| {
        r.attack = 150;
        r.magic_attack = 120;
        r.defense_percent = 80;
        r.experience_percent = 20;
        r.special_amount = 20;
    });
    let base = Unbuffed { max_health: 1000 };
    let mut checked = 0_usize;
    for kind in [BuffType::MAGIC_ATTACK, BuffType::EXPERIENCE, BuffType::GOLD] {
        let a = amounts(set_of(kind), &full, base);
        assert_ne!(
            a,
            AppliedAmounts::default(),
            "vacuum guard: {kind:?} writes its own input"
        );
        assert_eq!(a.attack_percent, 0, "{kind:?}: no +0x14DC write");
        let neutral = CombatInputs::new(RecalcTerms::neutral(true, 85));
        let mut inputs = neutral;
        write(&a, &mut inputs);
        assert_eq!(
            inputs.recalc.final_attack_percent, neutral.recalc.final_attack_percent,
            "{kind:?}: +0x14DC"
        );
        assert_eq!(
            inputs.fields.attack_percent, neutral.fields.attack_percent,
            "{kind:?}: a monster's +0x14DC"
        );
        let mut fields = CombatFields::default();
        let before = fields.clone();
        ro_game::buff::fields::write_monster_fields(&inputs.fields, &mut fields);
        assert_eq!(
            fields.basic_attack_block, before.basic_attack_block,
            "{kind:?}: +0x14D4"
        );
        assert_eq!(
            fields.absorb_count, before.absorb_count,
            "{kind:?}: +0x14D8"
        );
        assert_eq!(
            fields.mana_burn_percent, before.mana_burn_percent,
            "{kind:?}: +0x14E4"
        );
        checked += 1;
    }
    assert_eq!(checked, 3, "vacuum guard: the three types");
}

/// The column sets of the observed buffs and HDKO's buff-or-debuff rule.
#[test]
fn the_column_sets_follow_the_observations_and_hdko() {
    let torture = row(skills::TORTURE, 2, 90, |r| r.defense_percent = 70);
    assert!(is_debuff(&torture), "ACPct 70: a debuff");
    let a = amounts(
        set_of(BuffType::DEFENCE),
        &torture,
        Unbuffed { max_health: 1 },
    );
    assert_eq!(
        (a.defence, a.defence_percent),
        (0, -30),
        "m_sACPercent 100 → 70"
    );
    let undying = row(skills::UNDYING, 176, 10, |r| r.defense_percent = 20);
    assert_eq!(
        amounts(
            set_of(BuffType::UNDYING),
            &undying,
            Unbuffed { max_health: 1 }
        )
        .defence_percent_secondary,
        20,
        "observed: +20 on m_sACPercentSecondary"
    );
    assert!(!is_debuff(
        &row(skills::SHELTER, 2, 900, |r| r.defense = 300)
    ));
    assert!(is_debuff(&row(skills::SLOW_40, 40, 5, |r| r
        .movement_speed_percent =
        50)));
    assert!(!is_debuff(
        &row(1, 6, 10, |r| r.movement_speed_percent = 150)
    ));
    assert!(
        is_debuff(&row(1, 6, 10, |r| r.movement_speed_percent = 60)),
        "a slow under type 6"
    );
    assert!(
        !is_debuff(&row(1, 211, 10, |_| {})),
        "a type without columns and off the harmful list helps its holder"
    );
    // Every kind without a column set, by what its texts say (build 2026-12-04).
    let harmful = [5, 20, 32, 181, 215, 217, 218, 252];
    for kind in 1..=253 {
        if columns(BuffType(kind)).is_none() {
            assert_eq!(
                is_debuff(&row(1, kind, 10, |_| {})),
                harmful.contains(&kind),
                "BuffType {kind}"
            );
        }
    }
}

/// The roll of F12 (`guessed (HDKO)`): only an offensive slow or stun on a player rolls, and only
/// with an operator rate; a monster never resists.
#[test]
fn only_an_offensive_slow_or_stun_on_a_player_with_a_rate_is_rolled() {
    let u = unit();
    let player = Victim {
        who: me(),
        unit: &u,
        fields: None,
    };
    let with_rate = |rate| Source {
        status_rate: Some(rate),
        ..source(1, true)
    };
    assert!(
        plan::lands(&source(1, true), BuffType::STUN, &player, &mut stream()),
        "no rate: lands"
    );
    assert!(
        !plan::lands(&with_rate(0), BuffType::STUN, &player, &mut stream()),
        "rate 0 never lands"
    );
    assert!(
        plan::lands(&with_rate(10_001), BuffType::SLOW, &player, &mut stream()),
        "above the roll"
    );
    let monster = Victim {
        who: UnitRef::Npc(ro_game::npc::NpcKey::default()),
        ..player
    };
    assert!(
        plan::lands(&with_rate(0), BuffType::STUN, &monster, &mut stream()),
        "monsters never resist"
    );
    assert!(
        plan::lands(&with_rate(0), BuffType::DEFENCE, &player, &mut stream()),
        "not a slow or stun"
    );
    let stun = row(skills::STUN_47, 47, 3, |_| {});
    assert_eq!(
        plan::victim(
            &with_rate(0),
            &stun,
            &player,
            Duration::from_secs(3),
            Instant::now(),
            &mut stream()
        ),
        Err(VictimRefusal::Resisted)
    );
}

/// K158: a final save keeps the item buffs only (never a skill buff, a debuff or a stun, nor an
/// ended one) and the buffs still waiting for their replay, each ending its time left after the
/// logout instant; the next entry reads the time left back from that instant, however long the
/// player was away (the offline clock pauses).
#[test]
fn a_save_keeps_the_item_buffs_and_the_pending_ones_with_their_time_left() {
    const SCROLL: i32 = 30_900_100;
    const PENDING: i32 = 30_900_101;
    const GATHER: i32 = 30_900_206;
    let now = Instant::now();
    let wall = Timestamp::from_second(1_800_000_000).unwrap();
    let mut set = BuffSet::default();
    set.apply(buff(SCROLL, BuffType::MAX_HEALTH, false, 100, now, 900));
    set.apply(buff(skills::BEAST, BuffType::STATS, false, 100, now, 700));
    set.apply(buff(SCROLL, BuffType::SPEED, false, 150, now, 0));
    set.apply(buff(SCROLL, BuffType::SLOW, true, 50, now, 5));
    set.apply(buff(SCROLL, BuffType::STUN, true, 100, now, 3));
    // A Rise-own type (206, a gathering scroll) is a self item buff (review N-1).
    let gather = row(GATHER, 206, 7200, |_| {});
    assert!(!ro_game::buff::is_debuff(&gather));
    set.apply(buff(GATHER, BuffType(206), false, 100, now, 7200));
    let pending = [ro_game::buff::Pending {
        magic: MagicId(PENDING),
        left: Duration::from_secs(120),
    }];
    let item = |magic: MagicId| [SCROLL, PENDING, GATHER].contains(&magic.0);
    let kept = ro_game::buff::saved::kept(&set, &pending, now, wall, item);
    assert_eq!(
        kept,
        [
            SavedBuff {
                magic: MagicId(SCROLL),
                expires_at: wall + jiff::SignedDuration::from_secs(900),
            },
            SavedBuff {
                magic: MagicId(GATHER),
                expires_at: wall + jiff::SignedDuration::from_secs(7200),
            },
            SavedBuff {
                magic: MagicId(PENDING),
                expires_at: wall + jiff::SignedDuration::from_secs(120),
            },
        ],
        "the item buff and the pending one; not the skill buff, the ended one, the slow or the stun"
    );
    // Vacuum guard: the skill buff is kept once its skill counts as an item buff.
    let all = ro_game::buff::saved::kept(&set, &[], now, wall, |_| true);
    assert!(all.iter().any(|s| s.magic == MagicId(skills::BEAST)));
    // The entry reads the time left from the logout instant, not from its own wall clock.
    assert_eq!(kept[0].remaining(wall), Some(Duration::from_secs(900)));
    assert_eq!(
        kept[0].remaining(wall + jiff::SignedDuration::from_secs(900)),
        None
    );
    let rows: Vec<_> = kept.iter().map(SavedBuff::row).collect();
    assert_eq!(SavedBuff::of(&rows[0]), kept[0]);
    let back = ro_game::buff::saved::pending(&rows, Some(wall));
    assert_eq!(
        back,
        [
            ro_game::buff::Pending {
                magic: MagicId(SCROLL),
                left: Duration::from_secs(900),
            },
            ro_game::buff::Pending {
                magic: MagicId(GATHER),
                left: Duration::from_secs(7200),
            },
            pending[0],
        ]
    );
    assert!(
        ro_game::buff::saved::pending(&rows, None).is_empty(),
        "no logout instant: nothing to read"
    );
}

/// K158, review N-1: an item buff is a skill that uses up an item outside the class pages and is not
/// cast at an enemy (`300 DEF`, a gathering scroll); a class skill that uses up an item (`Aarvad's
/// Myth`), a skill without an item and an item skill of an enemy moral (the item `Slow`) are not.
#[test]
fn an_item_buff_uses_up_an_item_outside_the_class_pages() {
    use ro_game::buff::saved::item_buff;
    use ro_protocol::enums::SkillMoral;
    let at = |item: i32, moral: SkillMoral| {
        crate::rows::base(1, 0, 0, 0, item, 0.0, 0.0, 25.0, moral, (4, 0), 100, 9)
    };
    assert!(!item_buff(&at(660_001_180, SkillMoral::MoralEnemy)), "Slow");
    assert!(
        !item_buff(&at(660_001_110, SkillMoral::MoralAreaEnemy)),
        "Massive Slow"
    );
    assert!(
        item_buff(&at(810_206_000, SkillMoral::MoralSelf)),
        "a gathering scroll"
    );
    let base = |page: i32, item: i32| {
        crate::rows::base(
            1,
            page,
            0,
            0,
            item,
            0.0,
            0.0,
            25.0,
            SkillMoral::MoralSelf,
            (4, 0),
            100,
            9,
        )
    };
    assert!(item_buff(&base(0, 800_017_000)), "300 DEF");
    assert!(!item_buff(&base(1120, 389_026_000)), "Aarvad's Myth");
    assert!(!item_buff(&base(1126, 0)), "Chosen");
    assert!(!item_buff(&base(0, 0)), "no item");
}

/// Review m-E: a stun or a freeze is never kept by a save, even of a skill the item rule names: each
/// of its own skill, so that the one-row-per-skill merge cannot hide it.
#[test]
fn a_save_never_keeps_a_stun_or_a_freeze() {
    const STUN_ITEM: i32 = 30_900_147;
    const FREEZE_ITEM: i32 = 30_900_122;
    const SPEED_ITEM: i32 = 30_900_106;
    let now = Instant::now();
    let wall = Timestamp::from_second(1_800_000_000).unwrap();
    let mut set = BuffSet::default();
    set.apply(buff(STUN_ITEM, BuffType::STUN, false, 100, now, 3));
    set.apply(buff(FREEZE_ITEM, BuffType::FREEZE, false, 100, now, 3));
    set.apply(buff(SPEED_ITEM, BuffType::SPEED, false, 150, now, 3));
    let kept = ro_game::buff::saved::kept(&set, &[], now, wall, |_| true);
    assert_eq!(
        kept,
        [SavedBuff {
            magic: MagicId(SPEED_ITEM),
            expires_at: wall + jiff::SignedDuration::from_secs(3),
        }],
        "the speed buff of the same length is kept (vacuum guard), the stun and the freeze are not"
    );
}
