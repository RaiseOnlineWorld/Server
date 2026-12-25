//! The HP change (`fsd` §7.1 – §7.4), a monster's hit on a player (`guessed (HDKO)` F7) and the
//! loot owner of mode 0 (D-4).

use std::time::Instant;

use ro_game::combat::DamageLedger;
use ro_game::combat::hit_roll::{HitBand, get_hit_rate};
use ro_game::combat::hp_change::{DamageKind, HpSource, apply_damage};
use ro_game::combat::monster_hit::monster_hit;
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_game::unit::{PlayerId, UnitRef};
use slotmap::KeyData;

use super::*;

const PLAYER_SOURCE: Option<HpSource> = Some(HpSource {
    is_player: true,
    is_self: false,
});

/// `ItemWoreOut`'s amount (`fsd` §8.1): Task 22's port, `trunc(sqrtss(damage × 0.05))`.
fn wear_of(damage: i32) -> i32 {
    ro_game::equipment::wear_amount(damage)
}

fn hit(t: &CombatFields, amount: i32, kind: DamageKind) -> ro_game::combat::HpChange {
    let mut s = FRandomStream::with_seed(0);
    apply_damage(t, amount, PLAYER_SOURCE, kind, &mut s, &settings()).unwrap()
}

fn monster_with_hp(hp: i32) -> CombatFields {
    let mut m = monster(0);
    m.hp = hp;
    m.max_hp = hp.max(1);
    m
}

#[test]
fn hp_change_clamps_an_npc_target_before_the_wear() {
    // A basic hit of 240 on a 20-HP Chicken: clamped to its HP, so the record shows −20 and the
    // weapon wears by 20 → 1 (captured: −1).
    let out = hit(&monster_with_hp(20), -240, DamageKind::Basic);
    assert_eq!((out.shown, out.hp_after, out.dies), (-20, 0, true));
    assert_eq!(out.dealt_wear, Some(20));
    assert_eq!(wear_of(20), 1);
    assert_eq!(out.ledger, Some(20));
    // A skill of 2662 on a 210-HP Manki: wear by 210 → 3 (captured: −3), not by the rolled damage.
    let out = hit(&monster_with_hp(210), -2662, DamageKind::Skill);
    assert_eq!(out.dealt_wear, Some(210));
    assert_eq!(wear_of(210), 3);
    assert!(wear_of(2662) > 3);
    // A monster never wears the victim's armour: only a player target does.
    assert_eq!(out.taken_wear, None);
}

#[test]
fn hp_change_caps_at_two_hundred_thousand() {
    let out = hit(&monster_with_hp(500_000), -300_000, DamageKind::Basic);
    assert_eq!((out.shown, out.hp_after), (-200_000, 300_000));
    let mut p = player(57, 511, 136);
    p.hp = 500_000;
    p.max_hp = 500_000;
    let out = hit(&p, -300_000, DamageKind::Basic);
    assert_eq!(out.hp_after, 300_000);
    assert_eq!(
        (out.dealt_wear, out.taken_wear),
        (Some(200_000), Some(200_000))
    );
}

#[test]
fn authority_zero_takes_no_hp_loss() {
    for authority in [0, 250] {
        let mut gm = player(57, 511, 136);
        gm.authority = authority;
        let out = hit(&gm, -300, DamageKind::Basic);
        assert_eq!(out.hp_after, gm.hp, "authority {authority}");
        // The wear comes first (step 3 precedes step 5).
        assert_eq!(out.taken_wear, Some(300));
        assert!(out.stamp);
    }
    // The body's −29832 still lands.
    let mut gm = player(57, 511, 136);
    gm.authority = 0;
    gm.hp = 40_000;
    gm.max_hp = 40_000;
    assert_eq!(
        hit(&gm, -29_832, DamageKind::Basic).hp_after,
        40_000 - 29_832
    );
}

#[test]
fn damage_ends_sitting() {
    let mut p = player(57, 511, 136);
    p.hp_inputs.res_hp_type = 1;
    let out = hit(&p, -10, DamageKind::Basic);
    assert!(out.stood_up);
    assert_eq!(out.hp_after, p.hp - 10);
    p.hp_inputs.res_hp_type = 0;
    assert!(!hit(&p, -10, DamageKind::Basic).stood_up);
}

#[test]
fn zero_damage_changes_nothing_and_adds_no_list_entry() {
    let m = monster_with_hp(100);
    let out = hit(&m, 0, DamageKind::Basic);
    assert_eq!((out.hp_after, out.ledger, out.notify), (100, None, false));
    assert_eq!(out.dealt_wear, None);
    let p = player(57, 511, 136);
    let out = hit(&p, 0, DamageKind::Basic);
    assert_eq!(
        (out.hp_after, out.taken_wear, out.stamp),
        (p.hp, None, false)
    );
    // The ledger takes no zero either.
    let mut ledger = DamageLedger::default();
    ledger.record(UnitRef::Player(player_id(1)), 0, Instant::now());
    assert!(ledger.is_empty());
}

#[test]
fn over_time_tick_credits_its_owner_without_wear() {
    let out = hit(&monster_with_hp(100), -30, DamageKind::OverTime);
    assert_eq!(out.dealt_wear, None, "no weapon wear for a tick");
    assert_eq!(out.ledger, Some(30), "the tick adds to its owner's entry");
    assert_eq!(out.hp_after, 70);
}

// covers-skill: passive-damage-taken
#[test]
fn class_passive_reduces_a_priest_hit_by_its_points() {
    // fsd §7.4 step 8c: class 112 (% 100 = 12) at level 70 or more with 10 … LevelCap points: 85 %.
    // The counter (+0x30E4 = GetSkillPoint(8), G-P3-73) comes from the master tree's points
    // (`seam::master_points_reduce_a_hit_taken_to_85_percent`).
    let mut p = player(82, 1332, 341);
    p.hp = 4000;
    p.max_hp = 4000;
    assert_eq!(hit(&p, -790, DamageKind::Basic).hp_after, 4000 - 790);
    p.hp_inputs.defence_passive_points = 10;
    assert_eq!(hit(&p, -790, DamageKind::Basic).hp_after, 4000 - 671);
    p.hp_inputs.defence_passive_points = 5;
    assert_eq!(hit(&p, -790, DamageKind::Basic).hp_after, 4000 - 711);
}

/// Review m-11 (`fsd` §7.2 – §7.4): the fixed override tests `source != self`, which no source
/// passes; the `+0xAF8 == source` arm leaves 101 HP of a lethal hit; an NPC's HP notice goes to a
/// player source only; the combat-state touch needs a damaging amount on a living target.
#[test]
fn hp_change_follows_the_bodys_source_tests() {
    let mut s = FRandomStream::with_seed(0);
    let settings = settings();
    let mut p = player(57, 511, 136);
    p.hp_inputs.fixed_override = -7;
    // No source: the override applies; the target itself: it does not.
    let none = apply_damage(&p, -100, None, DamageKind::Skill, &mut s, &settings).unwrap();
    assert_eq!(none.hp_after, p.hp - 7);
    let itself = Some(HpSource {
        is_player: true,
        is_self: true,
    });
    let own = apply_damage(&p, -100, itself, DamageKind::Skill, &mut s, &settings).unwrap();
    assert_eq!(own.hp_after, p.hp - 100);
    // A lethal hit where +0xAF8 names the source leaves 101 HP; without a source it does not.
    let mut kept = player(57, 511, 136);
    kept.hp_inputs.keeps_alive_against_source = true;
    let out = hit(&kept, -10_000, DamageKind::Basic);
    assert_eq!((out.hp_after, out.dies), (101, false));
    let out = apply_damage(&kept, -10_000, None, DamageKind::Basic, &mut s, &settings).unwrap();
    assert_eq!((out.hp_after, out.dies), (0, true));
    // A monster struck by a monster: the HP changes, no notice; by a player: the notice.
    let npc_source = Some(HpSource {
        is_player: false,
        is_self: false,
    });
    let m = monster_with_hp(100);
    let out = apply_damage(&m, -30, npc_source, DamageKind::Basic, &mut s, &settings).unwrap();
    assert_eq!((out.hp_after, out.notify, out.touched), (70, false, true));
    assert!(hit(&m, -30, DamageKind::Basic).notify);
    // Healing and a corpse touch nothing.
    assert!(!hit(&m, 30, DamageKind::Basic).touched);
    assert!(!hit(&monster_with_hp(0), -30, DamageKind::Basic).touched);
}

/// Review m-6: the apply replays a compute's draws on the attacker's streams as they are, so a draw
/// an earlier effect of the pass took is kept.
#[test]
fn replayed_draws_keep_a_draw_taken_in_between() {
    let before = UnitStreams::seeded(77);
    let mut after = before;
    after.a.step();
    after.a.step();
    after.b.step();
    // Untouched since the compute: the compute's result.
    let mut now = before;
    now.replay(before, after);
    assert_eq!(now, after);
    // One draw on A in between: A is three steps on, B one.
    let mut now = before;
    now.a.step();
    now.replay(before, after);
    let mut expected = after;
    expected.a.step();
    assert_eq!(now, expected);
}

#[test]
fn monster_hit_on_a_player_uses_the_registered_guess() {
    // HDKO F7: hitB = 300 × 200 / (100 + 240) = 176; rate = hit / evasion (no + 1.0); stream B for
    // the roll (n 2113 at rate 2.0: band 2), stream A for RandRange(0, 176) (seed 1000 → 162);
    // trunc(0.85 × 176 + 0.3 × 162) = 198.
    let mut m = monster(0);
    m.total_hit = 300;
    m.hit_rate = 104.6;
    let mut t = player(82, 1332, 100);
    t.evasion_rate = P57_RATE;
    let mut s = UnitStreams {
        a: FRandomStream::with_seed(1000),
        b: FRandomStream::with_seed(0),
    };
    let guess = settings().monster_hit;
    assert_eq!(
        monster_hit(&m, &t, &mut s, &guess).unwrap(),
        (198, HitBand::Success)
    );
    // 10 % defence against monsters: hitB = 300 × 200 / (110 + 240) = 171; seed 1000 draws again.
    let mut s = UnitStreams {
        a: FRandomStream::with_seed(1000),
        b: FRandomStream::with_seed(0),
    };
    let mut same = s.a;
    let roll = same.rand_range(0, 171);
    let food = ro_game::buff::fields::FieldInputs {
        defence_against_monsters: 10,
        ..Default::default()
    };
    let mut guarded = t.clone();
    ro_game::buff::fields::write_player_fields(&food, &mut guarded);
    assert_eq!(
        monster_hit(&m, &guarded, &mut s, &guess).unwrap().0,
        ro_game::combat::arith::truncate_f64(0.85 * 171.0 + 0.3 * f64::from(roll))
    );
    // A great success deals 150 %.
    let mut s = UnitStreams {
        a: FRandomStream::with_seed(1000),
        b: FRandomStream::with_seed(0),
    };
    m.hit_rate = P57_RATE * 6.0;
    let (damage, band) = monster_hit(&m, &t, &mut s, &guess).unwrap();
    assert_eq!(band, HitBand::GreatSuccess);
    assert_eq!(damage, 198 * 150 / 100);
    // A defence that makes hitB 0 lands nothing.
    t.total_ac = 1_000_000;
    let mut s = UnitStreams::seeded(3);
    assert_eq!(monster_hit(&m, &t, &mut s, &guess).unwrap().0, 0);
}

/// Observed (about 950 swings of 16 monsters at one Rogue, at most 1 without a hit): a monster never misses.
/// The roll stays, so the great successes keep the table's share; its fail deals a normal hit.
#[test]
fn a_monster_with_the_worst_hit_rate_hits_every_time() {
    const SWINGS: u32 = 20_000;
    let guess = settings().monster_hit;
    let mut m = monster(0);
    m.total_hit = 300;
    m.hit_rate = 1.0;
    let mut t = player(82, 1332, 100);
    t.evasion_rate = 1000.0;
    let (mut great, mut failed) = (0_u32, 0_u32);
    for seed in 0..SWINGS {
        let mut s = UnitStreams::seeded(seed);
        let mut same = s;
        let rolled = get_hit_rate(m.unit_type, &mut same, m.hit_rate / t.evasion_rate);
        let (damage, band) = monster_hit(&m, &t, &mut s, &guess).unwrap();
        // hitB 176: trunc(0.85 x 176) to trunc(1.15 x 176), a great success x 1.5.
        let range = if rolled == HitBand::GreatSuccess {
            223..=303
        } else {
            149..=202
        };
        assert!(range.contains(&damage), "seed {seed}: {damage} {rolled:?}");
        if rolled == HitBand::Fail {
            failed += 1;
            assert_eq!(band, HitBand::Normal);
        } else {
            assert_eq!(band, rolled);
        }
        great += u32::from(band == HitBand::GreatSuccess);
    }
    // The last row: 2 % great successes, 50 % fails (vacuum guard).
    assert!(
        (SWINGS / 100..=SWINGS * 3 / 100).contains(&great),
        "{great}"
    );
    assert!(failed > SWINGS * 2 / 5, "{failed}");
}

fn player_id(n: u64) -> PlayerId {
    PlayerId::from(KeyData::from_ffi(n << 32 | 1))
}

#[test]
fn loot_owner_is_the_largest_damage_sum() {
    let at = Instant::now();
    let (a, b, c) = (player_id(1), player_id(2), player_id(3));
    let mut ledger = DamageLedger::default();
    ledger.record(UnitRef::Player(a), 100, at);
    ledger.record(UnitRef::Player(b), 250, at);
    ledger.record(UnitRef::Player(c), 120, at);
    ledger.record(UnitRef::Player(a), 100, at);
    assert_eq!(ledger.loot_owner_mode0(), Some(b));
    // A monster's entry is never the owner.
    let mut only_npc = DamageLedger::default();
    only_npc.record(UnitRef::Npc(ro_game::npc::NpcKey::default()), 900, at);
    assert_eq!(only_npc.loot_owner_mode0(), None);
}

#[test]
fn tie_in_the_damage_list_goes_to_the_later_entry() {
    let at = Instant::now();
    let (a, b) = (player_id(1), player_id(2));
    let mut ledger = DamageLedger::default();
    ledger.record(UnitRef::Player(a), 200, at);
    ledger.record(UnitRef::Player(b), 150, at);
    ledger.record(UnitRef::Player(b), 50, at);
    // 200 = 200: `>=` over the list in first-hit order, so the later entry (b) wins.
    assert_eq!(ledger.loot_owner_mode0(), Some(b));
    let order: Vec<UnitRef> = ledger.attackers().collect();
    assert_eq!(order, [UnitRef::Player(a), UnitRef::Player(b)]);
}

/// Final review A M-6 (R-RUST-3): the HP change's own arithmetic is checked. Inputs far outside the
/// client's ranges (a mirror amount that turns the split into more than an `i32`, a maximum HP of
/// `i32::MIN`) end as the body's `Overflow`, never as a panic of the tick.
#[test]
fn hp_change_overflow_is_an_error_not_a_panic() {
    let mut s = FRandomStream::with_seed(0);
    let mut mirrored = player(57, 511, 136);
    mirrored.hp_inputs.mirror_damage = true;
    mirrored.hp_inputs.party_id = 1;
    mirrored.hp_inputs.mirror_amount = -1_073_741;
    assert_eq!(
        apply_damage(
            &mirrored,
            -300_000,
            PLAYER_SOURCE,
            DamageKind::Basic,
            &mut s,
            &settings()
        ),
        Err(ro_game::combat::arith::CombatError::Overflow)
    );
    // A heal whose maximum is `i32::MIN`: the shown change, HP after minus before, leaves `i32`.
    let mut bottom = player(57, 511, 136);
    bottom.max_hp = i32::MIN;
    assert_eq!(
        apply_damage(
            &bottom,
            10,
            PLAYER_SOURCE,
            DamageKind::Basic,
            &mut s,
            &settings()
        ),
        Err(ro_game::combat::arith::CombatError::Overflow)
    );
    // Vacuum guard: the same body with in-range inputs computes.
    assert!(
        apply_damage(
            &player(57, 511, 136),
            -100,
            PLAYER_SOURCE,
            DamageKind::Basic,
            &mut s,
            &settings()
        )
        .is_ok()
    );
}
