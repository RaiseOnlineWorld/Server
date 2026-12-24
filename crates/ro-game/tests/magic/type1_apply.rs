//! What the damage core leaves to the stripped apply of a type-1 skill (Phase 4 Task 38c,
//! [`ro_game::magic::type1`]): the flat extra damage, the HP that comes back, the finisher; and the
//! warrior's passives, which lower what those hits do.

use std::time::Instant;

use ro_content::{MagicBase, MagicEffect, PerClass, PlayerClass};
use ro_game::combat::hit_roll::HitBand;
use ro_game::combat::stats::CombatFields;
use ro_game::combat::{DamageOutcome, get_damage};
use ro_game::magic::MagicSettings;
use ro_game::magic::type1::{hit, skill_rows};
use ro_game::magic::type3::magic_damage;
use ro_game::random_stream::{FRandomStream, UnitStreams};

use crate::class_skills::{HOLDER, strike};
use crate::harness::{CASTING, Cast, targeted};
use crate::ports::{combat, monster, player};
use crate::rows;

type Skill = (MagicBase, Vec<MagicEffect>);

/// `skill` with its type-1 row changed by `edit`.
fn edited(mut skill: Skill, edit: impl FnOnce(&mut ro_content::MagicType1)) -> Skill {
    let Some(MagicEffect::Melee(row)) = skill.1.first_mut() else {
        panic!("a type-1 skill");
    };
    edit(row);
    skill
}

/// The outcomes of `skill` from `a` on `t` for the seeds `0..n`.
fn outcomes(skill: Skill, a: &CombatFields, t: &CombatFields, n: u32) -> Vec<DamageOutcome> {
    let id = skill.0.magic_id;
    let content = crate::common::content_builder(crate::common::dorion())
        .magic_def(skill.0, skill.1)
        .build()
        .unwrap();
    let def = content.magic.get(id).unwrap();
    let rows = skill_rows(def, &content.magic);
    let settings = combat();
    (0..n)
        .map(|seed| {
            let mut streams = UnitStreams::seeded(seed);
            hit(a, t, &rows, &mut streams, &settings, Instant::now()).unwrap()
        })
        .collect()
}

/// `Sweep`: "100% of base attack damage + 20 additional damage". The flat part is whole against a
/// monster of any defence and against a player, whose class has its own column; a miss adds nothing.
// covers-skill: melee-hit
#[test]
fn the_additional_damage_is_flat() {
    let caster = player(106, 511, 0);
    let plain = || strike(HOLDER, 100);
    let flat = || {
        edited(strike(HOLDER, 100), |row| {
            row.additional_damage = 20;
            row.additional_damage_against = PerClass {
                warriors: 1,
                rogues: 2,
                mages: 3,
                priests: 4,
                kurians: 5,
            };
            row.additional_damage_against_attacker_priests = 6;
        })
    };
    let mut fighter = player(112, 0, 30);
    fighter.base.strength = 151;
    for (target, added) in [
        (monster(30), 20),
        (monster(3000), 20),
        (player(106, 0, 30), 1),
        (player(108, 0, 30), 2),
        (player(110, 0, 30), 3),
        (player(112, 0, 30), 4),
        (fighter, 6),
    ] {
        let without = outcomes(plain(), &caster, &target, 20);
        let with = outcomes(flat(), &caster, &target, 20);
        for (a, b) in without.iter().zip(&with) {
            assert!(a.damage > 0, "vacuum guard");
            assert_eq!(b.damage, a.damage + added, "class {}", target.class_id);
        }
    }
    // A hit that lands and deals nothing (an attacker without attack) gets no flat part either.
    let feeble = player(106, 0, 0);
    let landed_empty = |skill: Skill| {
        outcomes(skill, &feeble, &monster(3000), 20)
            .into_iter()
            .filter(|o| o.band.is_some_and(HitBand::lands) && o.refusal.is_none())
            .map(|o| o.damage)
            .collect::<Vec<_>>()
    };
    let empty = landed_empty(plain());
    assert!(
        !empty.is_empty() && empty.iter().all(|d| *d == 0),
        "vacuum guard: {empty:?}"
    );
    assert_eq!(landed_empty(flat()), empty, "no flat part on a hit of 0");
    let missing = edited(flat(), |row| row.hit_rate = 0);
    let results = outcomes(missing, &caster, &monster(30), 200);
    let misses = results.iter().filter(|o| o.band == Some(HitBand::Fail));
    assert!(misses.clone().count() > 150, "vacuum guard");
    assert!(misses.into_iter().all(|o| o.damage == 0));
}

/// The official `Superior Impact` hits of 2026-12-12 on a Mountain Harpie (`AddDamage` 50;
/// `official-session-mining.md` §2, §3, §5) at the displayed attacks, each with the percent `Torture`
/// leaves of the defence: attack, percent, least and largest hit.
const OFFICIAL: [(i32, i32, i32, i32); 5] = [
    (1332, 100, 1432, 1498),
    (1451, 100, 1545, 1596),
    (2176, 100, 2220, 2342),
    (1451, 70, 1857, 1931),
    (2176, 70, 2691, 2827),
];
/// Its plain hits at attack 1332.
const OFFICIAL_BASIC: (i32, i32) = (499, 508);

/// The least and the largest damage of a landed roll by the core's formula (`fsd` §6.2, `fad` §2.4),
/// for `Superior Impact` and a basic attack at `hit_b`.
fn ranges(hit_b: i32) -> [(i32, i32); 2] {
    let widest = |base: f64, share: f64, round: f64| {
        let most = (base * 0.2).trunc() * 0.3 + base * share + round;
        ((base * share + round) as i32, most as i32)
    };
    let impact = (2.9 * f64::from(hit_b)).trunc();
    [
        widest(impact, 1.0, 0.99),
        widest(f64::from(hit_b), 0.85, 0.0),
    ]
}

/// How many pairs of a defence and a poison damage of the weapon explain every official hit when
/// `flat` is added to a skill hit.
fn explanations(flat: i32) -> usize {
    let within = |(least, most): (i32, i32), add: i32, (low, high): (i32, i32)| {
        least + add <= low && high <= most + add
    };
    (200..600)
        .flat_map(|defence| (0..260).map(move |poison| (defence, poison)))
        .filter(|&(defence, poison)| {
            let hit_b = |attack: i32, percent: i32| attack * 200 / (defence * percent / 100 + 240);
            within(ranges(hit_b(1332, 100))[1], poison, OFFICIAL_BASIC)
                && OFFICIAL.iter().all(|&(attack, percent, low, high)| {
                    let impact = ranges(hit_b(attack, percent))[0];
                    within(impact, poison + flat, (low, high))
                })
        })
        .count()
}

/// Without a flat part no monster explains the official hits, with the row's 50 one does; the ranges
/// are those of the ported core.
#[test]
fn the_official_superior_impact_hits_need_the_flat_part() {
    assert_eq!(explanations(0), 0, "the control");
    assert!(explanations(50) > 0);

    const DEFENCE: i32 = 378;
    const POISON: i32 = 129;
    for (flat, fits) in [(50, true), (0, false)] {
        let impact = || edited(rows::superior_impact(), |row| row.additional_damage = flat);
        let all = OFFICIAL.iter().all(|&(attack, percent, low, high)| {
            let mut target = monster(DEFENCE);
            target.ac_percent = percent;
            let hits = outcomes(impact(), &player(112, attack, 0), &target, 4000);
            let least = hits.iter().map(|o| o.damage).min().unwrap() + POISON;
            let most = hits.iter().map(|o| o.damage).max().unwrap() + POISON;
            let expected = ranges(attack * 200 / (DEFENCE * percent / 100 + 240))[0];
            let add = POISON + flat;
            assert_eq!((least, most), (expected.0 + add, expected.1 + add));
            least <= low && high <= most
        });
        assert_eq!(all, fits, "flat part {flat}");
    }
    let settings = combat();
    let basic: Vec<i32> = (0..4000)
        .map(|seed| {
            let mut streams = UnitStreams::seeded(seed);
            let (a, t) = (player(112, 1332, 0), monster(DEFENCE));
            get_damage(&a, &t, None, &mut streams, &settings, Instant::now()).unwrap()
        })
        .filter(|o| o.band.is_some_and(HitBand::lands))
        .map(|o| o.damage + POISON)
        .collect();
    assert!(basic.len() > 3000, "vacuum guard: {}", basic.len());
    assert!(*basic.iter().min().unwrap() <= OFFICIAL_BASIC.0);
    assert!(*basic.iter().max().unwrap() >= OFFICIAL_BASIC.1);
}

/// `Savage`: "If the target has 20% Hp or lower, deals critical damage": `ComboDamage` 20, `ComboType`
/// 150.
#[test]
fn a_finisher_is_stronger_on_low_health() {
    let savage = || {
        edited(strike(HOLDER, 370), |row| {
            row.attack_type = 11;
            row.combo_damage = 20;
            row.combo_type = 150;
        })
    };
    let caster = player(108, 511, 0);
    let mut target = monster(30);
    target.max_hp = 10_000;
    let at = |hp: i32| {
        let mut t = target.clone();
        t.hp = hp;
        outcomes(savage(), &caster, &t, 1)[0].damage
    };
    assert!(at(2001) > 0, "vacuum guard");
    assert_eq!(at(10_000), at(2001));
    assert_eq!(at(2000), at(2001) * 150 / 100);
    // `Blinding Thrust` holds the same two values with `Type` 0: no finisher.
    let thrust = edited(savage(), |row| row.attack_type = 1);
    let mut low = target.clone();
    low.hp = 1;
    assert_eq!(outcomes(thrust, &caster, &low, 1)[0].damage, at(2001));
}

/// `Ripper`: "Gains HP as 40% of damage dealt" (`Type` 10, `ComboDamage` 40); `Leeching Strike` is 12.
// covers-skill: drain
#[test]
fn a_share_of_the_damage_comes_back_as_health() {
    for (attack_type, returned) in [(10, 40), (12, 40), (1, 0), (11, 0)] {
        let ripper = edited(strike(HOLDER, 200), |row| {
            row.attack_type = attack_type;
            row.additional_damage = 100;
            row.combo_damage = 40;
        });
        let mut c = Cast::new(vec![ripper], 1_000_000);
        c.player_mut().unit.max_health = 1_000_000;
        c.player_mut().unit.health = 1000;
        let monster = c.w.monster_actor();
        c.send(targeted(CASTING, HOLDER, monster));
        let dealt = 1_000_000 - c.monster_hp();
        assert!(dealt > 1000, "vacuum guard: {dealt}");
        assert_eq!(
            c.unit().health,
            1000 + dealt * returned / 100,
            "Type {attack_type}"
        );
    }
}

/// `Fortify` and its kind: "Increases physical defense by 10%. If shield is equipped buff doubles."
/// 32 points of the Defense tree also hold `Magic Wall` (30 to the resistances, 60 with a shield). No
/// other class reads the points.
// covers-skill: passive-stats
#[test]
fn the_defense_points_of_a_warrior_raise_its_defence() {
    const SHIELD: i32 = 170_110_000;
    let shield = || {
        crate::item_rows::def(SHIELD, |d| {
            d.item.kind = 60;
            d.item.slot = 2;
            d.item.defense = 400;
        })
    };
    let mut c = Cast::with_content(Vec::new(), 20_000, |b| b.item_def(shield()));
    let content = std::sync::Arc::clone(&c.w.content);
    let player = c.player_mut();
    let mut with_points = |class, points, shielded: bool| {
        player.class = class;
        // No stat adds a defence or a resistance of its own (above 100, `fad` §1.6).
        player.stats = ro_game::player::Stats {
            strength: 60,
            stamina: 60,
            dexterity: 60,
            intelligence: 60,
            charisma: 60,
        };
        player.skill_points = [0; 11];
        player.skill_points[6] = points;
        let at = crate::item_rows::equip_at(8);
        let worn = player.inventory.get(at).is_some();
        if shielded && !worn {
            let item = crate::item_rows::instance(7_000_001, &shield(), 12_000);
            player.inventory.place(at, item, false).unwrap();
        }
        player.refresh_stats(&content, 0).unwrap();
        (player.derived.total_ac, player.derived.resistance_bonus)
    };
    let warlord = PlayerClass::Warlord;
    let mage = with_points(PlayerClass::Archmage, 0, false);
    assert_eq!(with_points(PlayerClass::Archmage, 80, false), mage);
    let (bare, none) = with_points(warlord, 0, false);
    assert!(bare >= 50, "vacuum guard: {bare}");
    assert_eq!(none, 0);
    assert_eq!(with_points(warlord, 5, false), (bare, 0), "Guard needs 6");
    for (points, percent, resistance) in [(6, 5, 0), (32, 10, 30), (80, 30, 50)] {
        assert_eq!(
            with_points(warlord, points, false),
            (bare + bare * percent / 100, resistance),
            "{points} points"
        );
    }
    let (shielded, none) = with_points(warlord, 0, true);
    assert!(shielded > bare, "vacuum guard: the shield counts");
    assert_eq!(none, 0);
    for (points, percent, resistance) in [(6, 10, 0), (32, 20, 60), (80, 60, 100)] {
        assert_eq!(
            with_points(warlord, points, true),
            (shielded + shielded * percent / 100, resistance),
            "{points} points and a shield"
        );
    }
}

/// The bonus to all resistances counts in the magic damage as the resistance itself; an element no
/// resistance answers reads neither.
#[test]
fn the_resistance_bonus_lowers_magic_damage() {
    let settings = MagicSettings::from_mechanics(&crate::common::content().mechanics);
    let mut caster = player(110, 500, 0);
    caster.base.charisma = 100;
    let damage = |resistance: i32, bonus: u8, element: i32| {
        let mut t = monster(0);
        t.resistances = [resistance; 6];
        t.resistance_bonus = bonus;
        let mut stream = FRandomStream::with_seed(1);
        magic_damage(
            &caster,
            &t,
            -5000,
            element,
            &mut stream,
            &settings.magic_damage,
        )
        .unwrap()
    };
    assert!(damage(100, 0, 1) < 0, "vacuum guard");
    assert_eq!(damage(100, 60, 1), damage(160, 0, 1));
    assert!(damage(100, 60, 1) > damage(100, 0, 1), "less damage");
    assert_eq!(damage(100, 60, 0), damage(0, 0, 0));
}

/// A real type-1 skill row (`dump_ram_MAGIC` and `dump_ram_MAGIC_TYPE1` of builds 2026-12-04 and
/// 2026-12-17): `id` on `page` with `points`, `mana`, `cooldown_s`, `ItemGroup` `item_group`; its row's
/// `Type`, `Hit` (every class the same), `AddDamage` (every class the same), `ComboDamage`, `ComboType`.
fn real_strike(
    id: i32,
    page: i32,
    points: i32,
    mana: i32,
    cooldown_s: f32,
    item_group: i32,
    (attack_type, hit, add, combo_damage, combo_type): (u8, i32, i32, i32, i32),
) -> Skill {
    let base = rows::base(
        id,
        page,
        points,
        mana,
        0,
        0.0,
        cooldown_s,
        0.0,
        ro_protocol::enums::SkillMoral::MoralEnemy,
        (1, 0),
        100,
        item_group,
    );
    edited(
        (
            base,
            vec![rows::melee(id, attack_type, 100, hit, rows::all(hit))],
        ),
        |row| {
            row.additional_damage = add;
            row.additional_damage_against = rows::all(add);
            row.additional_damage_against_attacker_priests = add;
            row.combo_damage = combo_damage;
            row.combo_type = combo_type;
        },
    )
}

/// A dagger (`Kind` 11): what a skill of `ItemGroup` 1 needs in hand (gate 7 of the cast chain).
const DAGGER: i32 = 110_010_041;

fn dagger() -> ro_content::ItemDef {
    crate::item_rows::def(DAGGER, |d| {
        d.item.kind = 11;
        d.item.slot = 1;
    })
}

/// The caster of `skill` as the class of its page, with 1,000,000 of HP missing all but 1000, against a
/// monster of `monster_max` HP that holds `monster_hp` and does not regenerate. A skill of `ItemGroup` 1
/// gets a dagger in the right hand.
fn real_caster(skill: Skill, monster_max: i32, monster_hp: i32) -> Cast {
    let class = PlayerClass::try_from(u8::try_from(skill.0.skill_page_id / 10).unwrap()).unwrap();
    let needs_dagger = skill.0.item_group.0 == 1;
    let mut c = Cast::with_content(vec![skill], monster_max, |b| b.item_def(dagger()));
    if needs_dagger {
        let worn = crate::item_rows::instance(7_000_006, &dagger(), 12_000);
        c.player_mut()
            .inventory
            .place(crate::item_rows::equip_at(6), worn, false)
            .unwrap();
    }
    c.player_mut().class = class;
    c.player_mut().unit.max_health = 1_000_000;
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.max_mana = 10_000;
    c.player_mut().unit.mana = 10_000;
    let npc = c.w.npc;
    let unit = &mut c.w.instance.npc_mut(npc).unwrap().unit;
    unit.health = monster_hp;
    unit.next_regen_at = None;
    c
}

/// Audit of play row 15 (item 5): the real `Ripper` rows through the client's cast. The master page's row
/// (30159087, page 1065) holds `ComboDamage` 40, the Warrior page's (30149783, page 1055) holds 5, though
/// both texts say 40 (`docs/data/tables/magic_type_1.md` §5 q3, open): the row wins (K290 (4)), so the
/// second gives back 5 % of the damage dealt.
// covers-skill: drain
#[test]
fn the_real_ripper_rows_give_back_their_own_combo_damage() {
    for (skill, returned) in [
        (
            real_strike(30_159_087, 1065, 48, 160, 20.0, 0, (10, 200, 100, 40, 0)),
            40,
        ),
        (
            real_strike(30_149_783, 1055, 48, 160, 20.0, 0, (10, 175, 100, 5, 0)),
            5,
        ),
    ] {
        let id = skill.0.magic_id.0;
        let mut c = real_caster(skill, 1_000_000, 1_000_000);
        let monster = c.w.monster_actor();
        c.send(targeted(CASTING, id, monster));
        let dealt = 1_000_000 - c.monster_hp();
        assert!(dealt > 100, "vacuum guard {id}: {dealt}");
        assert_eq!(c.unit().health, 1000 + dealt * returned / 100, "{id}");
    }
}

/// Audit of play row 15 (item 5): the real `Savage` (30161072, page 1086: `Type` 11, `Hit` 600,
/// `ComboDamage` 20, `ComboType` 150) through the client's cast at a monster whose HP the instance holds:
/// at 20 % of its maximum it takes 150 % of the same roll, at 20 % + 1 HP the plain damage. "Critical" as
/// × 1.5 (`ComboType` 150) is `guessed` (`magic_type_1.md`).
#[test]
fn the_real_savage_is_stronger_at_a_fifth_of_the_monsters_health() {
    let savage = || real_strike(30_161_072, 1086, 56, 105, 11.2, 1, (11, 600, 0, 20, 150));
    let dealt = |monster_hp: i32| {
        let mut c = real_caster(savage(), 1_000_000, monster_hp);
        let monster = c.w.monster_actor();
        c.send(targeted(CASTING, 30_161_072, monster));
        monster_hp - c.monster_hp()
    };
    let plain = dealt(200_001);
    assert!(plain > 0, "vacuum guard");
    assert_eq!(dealt(1_000_000), plain, "the same roll above the border");
    assert_eq!(dealt(200_000), plain * 150 / 100);
}
