//! The inputs of the parity tests (Phase 3 Task 34): the stored rows and the recorded profiles.
//!
//! - **Stored rows** (the brief: "read the stored rows"): the `content.npc_stat` rows of Task 35
//!   (migrations 0035 and 0036; K161: Mountain Harpie's money 1613, experience 4692, as `observed`;
//!   K267: its defence 377, poison resistance 147, observed by fit) and every
//!   `content.mechanic_setting` value come from a migrated test database through the production
//!   loader (`load_content`).
//! - **Client rows** the ports read and the test database does not import (the real snapshot is the
//!   `heavy` category's): the Paladin's class coefficients, the two weapons, the level maximum of
//!   level 82 and `Superior Impact`, transcribed from build 2026-12-04 as the port tests do
//!   (`recalc.rs`, `magic/rows.rs`); `Superior Impact` with its client `AddDamage` 50, which the
//!   shared test row leaves at 0 ([`superior_impact`]).
//! - **The attackers** are the two observation priests of `observation-offline.md` §1.1 and
//!   `official-session-mining.md` §1, built as a production `Player` (the recalc of Task 22, the
//!   fields of `combat::stats::player_fields`); each checks itself against its recorded 0x13/0x02
//!   (P-DMG check 1: attack and defence equal at every profile seen).

#![allow(dead_code, reason = "each parity test uses its part of the module")]

use std::time::Instant;

use ro_content::{
    ClassCoefficient, Content, ItemDef, MagicBase, MagicEffect, MagicId, NpcStat, PlayerClass,
    Race, load_content, test_support::ContentBuilder,
};
use ro_db::test_support::TestDb;
use ro_game::buff::BuffChange;
use ro_game::buff::plan::{self, Source, Victim};
use ro_game::combat::CombatSettings;
use ro_game::combat::stats::{CombatFields, player_fields};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::{Player, Stats};
use ro_game::random_stream::FRandomStream;
use ro_game::unit::{PlayerId, UnitRef};
use ro_util::{ClientBuild, Exp, ItemId, ItemSerial, NpcId};
use sqlx::AssertSqlSafe;

use crate::item_rows::{club, def};

/// The client build of the fixtures and the rows.
pub const BUILD: &str = "2026-12-04";
/// `Superior Impact`'s `AddDamage` and every `sAddFor…` of build 2026-12-04
/// (`dump_ram_MAGIC_TYPE1.jsonl` row 30156912): the flat part of a landed hit (K224, K267).
const SUPERIOR_IMPACT_ADD_DAMAGE: i32 = 50;
/// M1 of the tests (protocol addendum A-1, K161): Mountain Harpie, level 60.
pub const MOUNTAIN_HARPIE: NpcId = NpcId(70_002);
/// The target of the existing captures' ten P57 and one P82 basic-attack kills (offline §1.2).
pub const CHICKEN: NpcId = NpcId(55_006);
/// The target of the existing capture's one skill kill (offline §1.2, K12).
pub const MANKI: NpcId = NpcId(52_009);
/// `Earthshaker (+7)`: `Damage` 156, `Delay` 149, `PoisonDamage` 70, `Duration` 11500, kind 42
/// (offline §1.1; mining §1).
pub const EARTHSHAKER: i32 = 146_110_047;
/// `Paladin Club`: `Damage` 88, `Delay` 149, `PoisonDamage` 42, `MaxHpB` 100, `MaxMpB` 100,
/// `Duration` 12000, kind 42 (offline §1.1).
pub const PALADIN_CLUB: i32 = 974_190_236;
/// `LEVEL_UP[82]` of `content.level_exp` (mining §1, §9).
pub const MAX_EXP_82: i64 = 5_532_899_200;
/// The equipment slot of the right-hand weapon.
const WEAPON_SLOT: u16 = 6;
/// The equipment slot the transcribed rest of P82's gear is worn in (as `recalc.rs`).
const TORSO_SLOT: u16 = 4;
/// The ring slot of P57's ring.
const RING_SLOT: u16 = 9;
/// The slots of P57's armour pieces: cap, vest, gloves.
const P57_ARMOUR: [(u16, i32, i32, i32); 3] = [(1, 1, 7, 25), (4, 2, 5, 30), (12, 3, 8, 24)];

/// A recorded profile (0x13/0x02) of an observation priest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recorded {
    /// Level.
    pub level: i32,
    /// Base STR, STA, DEX, INT, CHA.
    pub stats: [i32; 5],
    /// `total_atack_power`.
    pub attack: i32,
    /// `total_defanse`.
    pub defence: i32,
    /// Maximum HP and MP.
    pub max_hp: i32,
    /// Maximum MP.
    pub max_mp: i32,
}

/// P82 of every 0x13/0x02 of the session of 2026-12-12 without a buff (mining §1: six logins,
/// frames 1009 … 210985) and of D6B and S3 (offline §1.1).
pub const P82: Recorded = Recorded {
    level: 82,
    stats: [255, 152, 55, 75, 50],
    attack: 1332,
    defence: 341,
    max_hp: 4154,
    max_mp: 3336,
};

/// P82 under `Shelter` (mining §5: the 0x13/0x02 of its casts on 2026-12-12, defence 341 → 641; the
/// tested group of P-HIT, Task 35 §4).
pub const P82_SHELTER: Recorded = Recorded {
    defence: 641,
    ..P82
};

/// `Shelter` (`MAGIC_TYPE4` of build 2026-12-04, `dump_ram_MAGIC_TYPE4.jsonl` row 30157003):
/// `BuffType` 2, `AC` 300, `ACPct` 100, 900 s, `Speed` 100; the test row (`magic/rows.rs`) holds the
/// same columns the defence set reads.
const SHELTER: i32 = 30_157_003;
/// `Shelter`'s `BuffType`.
const SHELTER_BUFF_TYPE: i32 = 2;
/// `Shelter`'s `AC`.
const SHELTER_AC: i32 = 300;
/// `Shelter`'s duration, seconds.
const SHELTER_SECONDS: u32 = 900;
/// The neutral `Speed` of a type-4 row.
const NEUTRAL_SPEED: i32 = 100;

/// P57 of D6B-L1 (offline §1.1: attack 511, defence 136 with cap, vest and gloves).
pub const P57: Recorded = Recorded {
    level: 57,
    stats: [228, 60, 55, 75, 50],
    attack: 511,
    defence: 136,
    max_hp: 766,
    max_mp: 1914,
};

/// Class 112 (`Paladin`) of `content.class_coefficient` (`fad` §1.9; `recalc.rs`).
fn paladin() -> ClassCoefficient {
    ClassCoefficient {
        class_code: 112,
        short_sword: 0.0,
        sword: 0.00025,
        axe: 0.0,
        club: 0.00025,
        spear: 0.0,
        pole: 0.0001,
        staff: 0.00015,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: 0.0015,
        intelligence_mana_factor: 0.0015,
        stamina_mana_factor: 0.0,
        defense_factor: 1.0,
        hit_rate: 0.015,
        evasion_rate: 0.015,
    }
}

/// `Earthshaker (+7)` (offline §1.1).
fn earthshaker() -> ItemDef {
    let mut d = club(EARTHSHAKER, 156, 0, 0);
    d.attack_delay = 149;
    d.item.duration = 11_500;
    d.elemental.poison_damage = 70;
    d
}

/// `Paladin Club` (offline §1.1).
fn paladin_club() -> ItemDef {
    let mut d = club(PALADIN_CLUB, 88, 100, 100);
    d.attack_delay = 149;
    d.item.duration = 12_000;
    d.elemental.poison_damage = 42;
    d
}

/// The rest of P82's gear as one row, as `recalc.rs`: AC 207, STR 45, STA 56, INT 8, HP 290,
/// MP 302 (the 0x13/0x02 item bonuses and ability pairs, offline §1.1).
fn p82_rest() -> ItemDef {
    def(7, |d| {
        d.item.slot = 5;
        d.item.defense = 207;
        d.item.strength_bonus = 45;
        d.item.stamina_bonus = 56;
        d.item.intelligence_bonus = 8;
        d.item.maximum_health_bonus = 290;
        d.item.maximum_mana_bonus = 302;
    })
}

/// P57's ring (STR 16, DEX 5, INT 4) and armour (cap 25, vest 30, gloves 24), as `recalc.rs`.
fn p57_gear() -> Vec<ItemDef> {
    let mut out = vec![def(330_150_025, |d| {
        d.item.slot = 12;
        d.item.strength_bonus = 16;
        d.item.dexterity_bonus = 5;
        d.item.intelligence_bonus = 4;
    })];
    for (_, id, slot_code, ac) in P57_ARMOUR {
        out.push(def(id, |d| {
            d.item.slot = slot_code;
            d.item.defense = ac;
        }));
    }
    out
}

/// `Superior Impact` as the client holds it: the shared row of `magic/rows.rs` (whose port tests
/// set the flat part themselves) with the client's `AddDamage` 50 against a monster and `sAddFor…`
/// 50 against every class. Without it the port's landed range of the tested P-DMG group lies 50
/// below the recorded hits (K224: no monster explains them without the flat part; K267's stored
/// Mountain Harpie row is the fit with it).
fn superior_impact() -> (MagicBase, Vec<MagicEffect>) {
    let (base, mut rows) = crate::rows::superior_impact();
    for row in &mut rows {
        if let MagicEffect::Melee(melee) = row {
            melee.additional_damage = SUPERIOR_IMPACT_ADD_DAMAGE;
            melee.additional_damage_against = crate::rows::all(SUPERIOR_IMPACT_ADD_DAMAGE);
            melee.additional_damage_against_attacker_priests = SUPERIOR_IMPACT_ADD_DAMAGE;
        }
    }
    (base, rows)
}

/// The content of the tests: the client rows above in a built table, with the stored `npc_stat`
/// rows and mechanic settings of a migrated test database (`RO_TEST_DB_URL`; missing: red, never
/// skipped, R-TEST-2).
pub async fn content() -> Content {
    let db = TestDb::pooled().await;
    sqlx::raw_sql(AssertSqlSafe(format!(
        "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
        ro_content::test_support::NO_IMPORTED_NAMES
    )))
    .execute(db.pool())
    .await
    .unwrap();
    let stored = load_content(db.pool()).await.unwrap();
    let (base, rows) = superior_impact();
    let mut builder = ContentBuilder::new(ClientBuild::new(BUILD).unwrap())
        .class_coefficient(paladin())
        .item_def(earthshaker())
        .item_def(paladin_club())
        .item_def(p82_rest())
        .bonus_limit(40, 60)
        .bonus_limit(55, 50)
        .bonus_limit(56, 300)
        .level(P82.level, Exp(MAX_EXP_82))
        .magic_def(base, rows);
    for item in p57_gear() {
        builder = builder.item_def(item);
    }
    let mut content = builder.build().unwrap();
    content.npc_stats = stored.npc_stats;
    content.mechanics = stored.mechanics;
    // The stored drop tables and caps (P-DROP: M2's table with Task 36's chances).
    content.drops = stored.drops;
    content.drop_limits = stored.drop_limits;
    content
}

/// The combat settings of the stored mechanic rows.
pub fn settings(content: &Content) -> CombatSettings {
    CombatSettings::from_mechanics(&content.mechanics)
}

/// The stored row of `npc` (Task 35).
pub fn stored_row(content: &Content, npc: NpcId) -> &NpcStat {
    content
        .npc_stats
        .get(npc)
        .unwrap_or_else(|| panic!("no stored npc_stat row of {npc:?} (Task 35, content 0035)"))
}

/// A monster's fields from its stored row at full HP and MP (`InitMonsterInfo`).
pub fn monster(content: &Content, npc: NpcId) -> CombatFields {
    let row = stored_row(content, npc);
    let value = |v: Option<ro_content::Stat<i32>>| v.map_or(0, |s| s.value);
    let (hp, mp) = (value(row.maximum_health), value(row.maximum_mana));
    CombatFields::monster(row, hp, hp, mp, mp)
}

/// A priest of `recorded`'s level and stats wearing `worn` (slot, item, durability), after the
/// production recalc.
fn priest(content: &Content, recorded: Recorded, worn: &[(u16, i32, i32)]) -> Player {
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.class = PlayerClass::Paladin;
    player.race = Race::OrcPriestMale;
    player.level = recorded.level;
    let [strength, stamina, dexterity, intelligence, charisma] = recorded.stats;
    player.stats = Stats {
        strength,
        stamina,
        dexterity,
        intelligence,
        charisma,
    };
    for (n, (slot, item, durability)) in worn.iter().enumerate() {
        let at = SlotRef::new(Container::Equipment, *slot).unwrap();
        let serial = ItemSerial(100 + i64::try_from(n).unwrap());
        player
            .inventory
            .place(
                at,
                ItemInstance::plain(serial, ItemId(*item), 1, *durability),
                false,
            )
            .unwrap();
    }
    player.unit.health = recorded.max_hp;
    player.unit.mana = recorded.max_mp;
    player.unit.max_health = recorded.max_hp;
    player.unit.max_mana = recorded.max_mp;
    player.refresh_stats(content, 0).unwrap();
    player
}

/// P82 with `Earthshaker (+7)` (durability 10534, its first hit of 2026-12-12): the recalc must
/// give the recorded attack, defence and maxima.
pub fn p82(content: &Content) -> (Player, CombatFields) {
    let player = priest(
        content,
        P82,
        &[(WEAPON_SLOT, EARTHSHAKER, 10_534), (TORSO_SLOT, 7, 9000)],
    );
    let fields = player_fields(&player, &content.items);
    check(&player, &fields, P82);
    (player, fields)
}

/// P82 with `Shelter` cast on itself through the production buff path: the buff of the type-4 row
/// on the victim (`buff::plan::victim`: its column set and amounts), landed in the player's buff
/// set as the instance lands it (`BuffSet::apply`), then the recalc, which reads the set's terms
/// (`Player::refresh_stats`). The recalc must give the recorded defence 641 (§8.4).
pub fn p82_shelter(content: &Content) -> (Player, CombatFields) {
    let mut player = priest(
        content,
        P82,
        &[(WEAPON_SLOT, EARTHSHAKER, 10_534), (TORSO_SLOT, 7, 9000)],
    );
    let MagicEffect::Buff(mut row) =
        crate::rows::buff(SHELTER, SHELTER_BUFF_TYPE, NEUTRAL_SPEED, SHELTER_SECONDS)
    else {
        panic!("a type-4 row");
    };
    row.defense = SHELTER_AC;
    let me = UnitRef::Player(PlayerId::default());
    let source = Source {
        caster: me,
        magic: MagicId(SHELTER),
        offensive: false,
        status_rate: None,
    };
    let fields = player_fields(&player, &content.items);
    let buff = plan::victim(
        &source,
        &row,
        &Victim {
            who: me,
            unit: &player.unit,
            fields: Some(&fields),
        },
        plan::duration_of(&row),
        Instant::now(),
        &mut FRandomStream::with_seed(1),
    )
    .expect("Shelter lands on its caster");
    assert!(
        matches!(player.unit.buffs.apply(buff), BuffChange::Applied { .. }),
        "Shelter enters the buff set"
    );
    player.refresh_stats(content, 0).unwrap();
    let fields = player_fields(&player, &content.items);
    check(&player, &fields, P82_SHELTER);
    (player, fields)
}

/// P57 with `Paladin Club`, its ring and the three armour pieces of D6B-L1.
pub fn p57(content: &Content) -> (Player, CombatFields) {
    let mut worn = vec![
        (WEAPON_SLOT, PALADIN_CLUB, 11_996),
        (RING_SLOT, 330_150_025, 1),
    ];
    worn.extend(P57_ARMOUR.iter().map(|(slot, id, _, _)| (*slot, *id, 5855)));
    let player = priest(content, P57, &worn);
    let fields = player_fields(&player, &content.items);
    check(&player, &fields, P57);
    (player, fields)
}

/// Check 1's profile part: our attack, defence and maxima equal the recorded 0x13/0x02.
fn check(player: &Player, fields: &CombatFields, recorded: Recorded) {
    assert_eq!(
        (
            fields.total_hit,
            fields.total_ac,
            player.unit.max_health,
            player.unit.max_mana
        ),
        (
            recorded.attack,
            recorded.defence,
            recorded.max_hp,
            recorded.max_mp
        ),
        "the recalc gives the recorded 0x13/0x02 of level {}",
        recorded.level
    );
}
