//! K318 group 1, the consumables and the economy: each food, potion and scroll is cast with the columns of
//! its row of build 2026-12-04 (`data/builds/2026-12-04/dump_ram_MAGIC_TYPE4.jsonl`) by a warrior of the
//! test content (whose class has its coefficients, so the recalc runs) holding a club, and the test reads
//! what the engine made of it: the recalc's attack, defence, maximum HP and MP, the fields the damage
//! bodies read, and the percents a profession's turn, catch or craft adds.
//!
//! The gains of a kill (`buff-11`, `buff-213`, `buff-16`, `buff-55`) are proven end to end by
//! `premium::boosts`; the amounts of every kind by [`crate::kinds`].

use ro_content::{MagicBase, MagicEffect, MagicType4};
use ro_game::buff::BuffType;
use ro_game::buff::profession::Raised;
use ro_game::combat::damage::{Terms, terms};
use ro_game::combat::monster_hit::monster_hit;
use ro_game::combat::stats::player_fields;
use ro_game::combat::{CombatFields, CombatSettings};
use ro_game::player::{Player, SkillShortcut};
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_game::unit::PlayerId;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{CraftSytemType, SkillMoral, UnitType};

use crate::harness::{CASTING, on_self};
use crate::skills::{row, skill};
use crate::world::World;

/// The character id of the eater.
const ME: i64 = 7;
/// A club of 88 damage (`ITEMBASE` 974190236), so that the attack is large enough for a percent to show.
const CLUB: i32 = 974_190_236;
/// The equipment index of the right hand (`fad` §1.4).
const RIGHT_HAND: u16 = 6;
/// The type byte of "every monster" in the bonus blocks (`combat::damage::ALL_MONSTER_BONUS`, 252).
const ALL_MONSTERS: u8 = 252;

/// The club of the eater.
fn club() -> ro_content::ItemDef {
    crate::item_rows::club(CLUB, 88, 0, 0)
}

/// A vest of 1000 defence (equipment slot 4), so that a defence taken away shows.
const VEST: i32 = 901;

/// The vest of the eater.
fn vest() -> ro_content::ItemDef {
    crate::item_rows::armour(VEST, 5, 1000)
}

/// A warrior of the test content with a club, every row of `rows` an instant self skill on its bar.
pub(super) struct Eater {
    pub(super) w: World,
    pub(super) p: PlayerId,
}

impl Eater {
    pub(super) fn new(rows: &[MagicType4]) -> Self {
        Self::with_skills(
            rows.iter()
                .map(|r| skill(*r, SkillMoral::MoralSelf))
                .collect(),
        )
    }

    /// The eater with `skills` on its bar.
    pub(super) fn with_skills(skills: Vec<(MagicBase, Vec<MagicEffect>)>) -> Self {
        let mut builder = crate::world::content(20_000)
            .item_def(club())
            .item_def(vest());
        let ids: Vec<i32> = skills.iter().map(|s| s.0.magic_id.0).collect();
        for (base, effects) in skills {
            builder = builder.magic_def(base, effects);
        }
        let mut w = World::new(builder, 1);
        let p = w.add_player(ME, 300.0);
        let content = std::sync::Arc::clone(&w.content);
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
        player
            .inventory
            .place(
                crate::item_rows::equip_at(RIGHT_HAND),
                crate::item_rows::instance(1, &club(), 9000),
                false,
            )
            .unwrap();
        player.refresh_stats(&content, 0).unwrap();
        Self { w, p }
    }

    pub(super) fn player(&self) -> &Player {
        &self.w.instance.player(self.p).unwrap().player
    }

    /// A self cast of `magic`, one tick; the entry of `kind` runs after it.
    pub(super) fn eat(&mut self, magic: i32, kind: i32) {
        self.w
            .send(ME, TcpMessage::SkillCast(on_self(CASTING, magic)));
        self.w.step();
        assert!(
            self.player().unit.buffs.get(BuffType(kind)).is_some(),
            "{magic}: the entry of kind {kind} runs"
        );
    }

    /// A cast of `magic` at the monster, one tick.
    pub(super) fn hit_monster(&mut self, magic: i32) {
        let monster = self.w.monster_actor();
        self.w.send(
            ME,
            TcpMessage::SkillCast(crate::harness::targeted(CASTING, magic, monster)),
        );
        self.w.step();
    }

    /// The fields the damage bodies read of the eater now.
    pub(super) fn fields(&self) -> CombatFields {
        player_fields(self.player(), &self.w.content.items)
    }

    /// Puts on the vest of 1000 defence and runs the recalc.
    pub(super) fn wear_vest(&mut self) {
        let content = std::sync::Arc::clone(&self.w.content);
        let player = self.w.instance.player_mut(self.p).unwrap();
        player
            .inventory
            .place(
                crate::item_rows::equip_at(4),
                crate::item_rows::instance(2, &vest(), 9000),
                false,
            )
            .unwrap();
        player.refresh_stats(&content, 0).unwrap();
    }

    /// The entry of `row` (whose skill the content holds) on the eater through the plan of a landing and the
    /// apply phase, as a caster's offensive skill lands it.
    pub(super) fn land(&mut self, row: &MagicType4) {
        let to = ro_game::unit::UnitRef::Player(self.p);
        let now = self.w.clock_now();
        let unit = self.w.unit(to).clone();
        let victim = ro_game::buff::plan::Victim {
            who: to,
            unit: &unit,
            fields: None,
        };
        let source = ro_game::buff::plan::Source {
            caster: ro_game::unit::UnitRef::Npc(self.w.npc),
            magic: row.magic_id,
            offensive: true,
            status_rate: None,
        };
        let mut stream = unit.streams.a;
        let buff = ro_game::buff::plan::victim(
            &source,
            row,
            &victim,
            ro_game::buff::plan::duration_of(row),
            now,
            &mut stream,
        )
        .unwrap();
        self.w
            .apply(vec![ro_game::effect::Effect::ApplyBuff { to, buff }]);
    }

    /// The percent the running foods add to `raised` of `profession`.
    fn profession(&self, profession: CraftSytemType, raised: Raised) -> i32 {
        self.player()
            .profession_buff_percent(profession, raised, &self.w.content)
    }
}

/// A monster's side of a hit (`buffs::kinds`): 5000 HP, defence 100.
fn monster() -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitMonster,
        hp: 5000,
        max_hp: 5000,
        total_ac: 100,
        ..CombatFields::default()
    }
}

/// The attack term of `a` against [`monster`].
fn attack_on_a_monster(a: &CombatFields) -> i32 {
    match terms(a, &monster()).unwrap() {
        Terms::Computed { ap, .. } => ap,
        Terms::Fixed(damage) => panic!("a fixed damage {damage}"),
    }
}

/// `Magic Boost` (30154765, `MagicAttack` 110): "Increases magic attack power by 10%"; `Higher Magic`
/// (30154810, 120) by 20. The magic power the magic damage reads rises by the number of the text (its
/// effect on a hit: `kinds::magic_attack_enters_the_magic_damage`).
// covers-skill: buff-10
#[test]
fn magic_attack_buffs_raise_the_casters_magic_power() {
    for (magic, column, raised) in [(30_154_765, 110, 10), (30_154_810, 120, 20)] {
        let boost = row(magic, 10, 30, |r| r.magic_attack = column);
        let mut e = Eater::new(&[boost]);
        let before = e.fields().magic_power;
        e.eat(magic, 10);
        assert_eq!(e.fields().magic_power, before + raised, "{magic}");
    }
}

/// `Attack Potion` (30029205, `Attack` 110, 600 s): "Increases Physical Attack by 10%": the recalc's attack
/// is 110 % of the unbuffed one (`fad` §1.5, as `Aarvad's Myth`'s 150 in `flow`).
// covers-skill: buff-33
#[test]
fn the_attack_potion_raises_the_attack_by_its_percent() {
    let potion = row(30_029_205, 33, 600, |r| r.attack = 110);
    let mut e = Eater::new(&[potion]);
    let before = e.player().derived.total_hit;
    assert!(before >= 10, "vacuum guard: {before}");
    e.eat(30_029_205, 33);
    assert_eq!(e.player().derived.total_hit, before * 110 / 100);
}

/// `Defense Potion` (30029211, `AC` 50, 600 s): "Increases Physical Defense by 50": 50 more defence; and it
/// is a kind of its own (33), so it runs beside a defence scroll of kind 2 (`300 DEF`, `AC` 300).
// covers-skill: buff-33
#[test]
fn the_defence_potion_adds_its_defence_beside_a_defence_scroll() {
    let potion = row(30_029_211, 33, 600, |r| r.defense = 50);
    let scroll = row(30_028_186, 2, 3600, |r| r.defense = 300);
    let mut e = Eater::new(&[potion, scroll]);
    let before = e.player().derived.total_ac;
    e.eat(30_029_211, 33);
    assert_eq!(e.player().derived.total_ac, before + 50);
    e.eat(30_028_186, 2);
    assert_eq!(e.player().derived.total_ac, before + 350, "both run");
}

/// `Carp` (30029260, `MaxHP` 100, 600 s): "Increases max HP by 100".
// covers-skill: buff-165
#[test]
fn carp_raises_the_maximum_hp_by_100() {
    let carp = row(30_029_260, 165, 600, |r| r.maximum_health = 100);
    let mut e = Eater::new(&[carp]);
    let before = e.player().derived.max_health;
    e.eat(30_029_260, 165);
    assert_eq!(e.player().derived.max_health, before + 100);
}

/// `Skipjack` (30029261, `MaxMP` 250, 600 s): "Increases max MP by 250".
// covers-skill: buff-214
#[test]
fn skipjack_raises_the_maximum_mp_by_250() {
    let skipjack = row(30_029_261, 214, 600, |r| r.maximum_mana = 250);
    let mut e = Eater::new(&[skipjack]);
    let before = e.player().derived.max_mana;
    e.eat(30_029_261, 214);
    assert_eq!(e.player().derived.max_mana, before + 250);
}

/// `Delicious Meat and Vegetable Stir Fry` (30029190, `SpecialAmount` 15, 3600 s): "Increases Attack
/// against monsters by 15%": the byte of every monster in the attack bonus block, and the attack term
/// against a monster at 115 % (the client's term, `fad` §2.2), the same against a player.
// covers-skill: buff-223
#[test]
fn the_attack_food_raises_the_attack_against_monsters_alone() {
    let food = row(30_029_190, 223, 3600, |r| r.special_amount = 15);
    let mut e = Eater::new(&[food]);
    let probe = |e: &Eater| {
        let mut fields = e.fields();
        fields.total_hit = 1000;
        fields
    };
    let plain = probe(&e);
    e.eat(30_029_190, 223);
    let fed = probe(&e);
    assert_eq!(fed.attack_bonus_by_type.get(ALL_MONSTERS), 15);
    assert_eq!(
        attack_on_a_monster(&fed),
        attack_on_a_monster(&plain) * 115 / 100
    );
}

/// `Delicious Green Salad` (30029191, `SpecialAmount` 15, 3600 s): "Increases Defense against monsters by
/// 15%": a monster's hit (HDKO's F7, `guessed (HDKO)`) reads 115 % of the defence (the form of the client's
/// term against a player, guessed for a monster's hit, `combat::monster_hit`).
// covers-skill: buff-224
#[test]
fn the_defence_food_lowers_a_monsters_hit() {
    let food = row(30_029_191, 224, 3600, |r| r.special_amount = 15);
    let mut e = Eater::new(&[food]);
    let guess = CombatSettings::from_mechanics(&e.w.content.mechanics).monster_hit;
    let swing = CombatFields {
        unit_type: UnitType::UnitMonster,
        total_hit: 300,
        hit_rate: 104.6,
        ..CombatFields::default()
    };
    let hit = |target: &CombatFields| {
        let mut streams = UnitStreams {
            a: FRandomStream::with_seed(1000),
            b: FRandomStream::with_seed(0),
        };
        monster_hit(&swing, target, &mut streams, &guess).unwrap().0
    };
    let target = |e: &Eater, ac: i32| {
        let mut fields = e.fields();
        fields.total_ac = ac;
        fields
    };
    let plain = hit(&target(&e, 100));
    let as_if_115 = hit(&target(&e, 115));
    e.eat(30_029_191, 224);
    let fed = target(&e, 100);
    assert_eq!(fed.defence_bonus_by_type.get(ALL_MONSTERS), 15);
    assert_eq!(hit(&fed), as_if_115);
    assert!(
        as_if_115 < plain,
        "vacuum guard: {as_if_115} against {plain}"
    );
}

/// The weapon defence scrolls of build 2026-12-04: magic, kind, the weapon (in the order of the client's
/// weapon-kind block: dagger, sword, axe, mace, spear, bow, jamadar), the number of the text.
const WEAPON_SCROLLS: [(i32, i32, usize, i32); 7] = [
    (30_028_434, 226, 0, 5),
    (30_028_432, 227, 1, 5),
    (30_028_431, 228, 2, 5),
    (30_028_430, 229, 3, 5),
    (30_028_433, 230, 4, 5),
    (30_028_428, 231, 5, 5),
    (30_028_427, 232, 6, 5),
];

/// "Increases dagger (sword, axe, club, spear, bow, claw) defense by 5 for 20 min.": the scroll's 5 in the
/// skill row of the weapon-kind block the damage bodies read, for its weapon alone.
// covers-skill: buff-226 buff-227 buff-228 buff-229 buff-230 buff-231 buff-232
#[test]
fn a_weapon_defence_scroll_raises_the_defence_against_its_weapon_alone() {
    for (magic, kind, weapon, by) in WEAPON_SCROLLS {
        let scroll = row(magic, kind, 1200, |r| {
            r.special_amount = by;
            r.maximum_health_percent = 0;
        });
        let mut e = Eater::new(&[scroll]);
        let before = e.fields().weapon_defence.rows;
        e.eat(magic, kind);
        let mut expected = before;
        expected[1][weapon] += by;
        assert_eq!(e.fields().weapon_defence.rows, expected, "{magic}");
        assert_ne!(expected, before, "{magic}: vacuum guard");
    }
}

/// `Staff Defense Scrol` (30028429, `MagicAttack` 5, `SpecialAmount` 0): "Increases staff defense by 5":
/// the staff defence (no column of the weapon-kind block holds a staff: a server input, guessed).
// covers-skill: buff-233
#[test]
fn the_staff_defence_scroll_raises_the_staff_defence() {
    let scroll = row(30_028_429, 233, 1200, |r| {
        r.magic_attack = 5;
        r.maximum_health_percent = 0;
    });
    let mut e = Eater::new(&[scroll]);
    let before = e.fields();
    e.eat(30_028_429, 233);
    let after = e.fields();
    assert_eq!(after.staff_defence, before.staff_defence + 5);
    assert_eq!(after.weapon_defence.rows, before.weapon_defence.rows);
}

/// `Weapon Defense Scroll ` (30028426, `MagicAttack` 5, `SpecialAmount` 5): "Increases all weapon defenses
/// by 5", the staff among them; `Pide` (30028425) by 2.
// covers-skill: buff-234
#[test]
fn the_scroll_of_every_weapon_raises_every_weapon_defence() {
    for (magic, by) in [(30_028_426, 5), (30_028_425, 2)] {
        let scroll = row(magic, 234, 1200, |r| {
            r.magic_attack = by;
            r.special_amount = by;
            r.maximum_health_percent = 0;
        });
        let mut e = Eater::new(&[scroll]);
        let before = e.fields();
        e.eat(magic, 234);
        let after = e.fields();
        let mut expected = before.weapon_defence.rows;
        for defence in &mut expected[1] {
            *defence += by;
        }
        assert_eq!(after.weapon_defence.rows, expected, "{magic}");
        assert_eq!(after.staff_defence, before.staff_defence + by, "{magic}");
    }
}

/// The columns a test row sets.
type Edit = fn(&mut MagicType4);

/// One food or scroll of each profession kind with the column of its row (build 2026-12-04, as
/// `kinds::PROFESSION_ROWS`): magic, kind, its column (`ExpPct`, `AttackSpeed` or `HitRate`), the
/// profession and what it raises, and the percent of its text.
const PROFESSION_FOODS: [(i32, i32, Edit, CraftSytemType, Raised, i32); 20] = [
    // Fish Soup, Carrot Soup.
    (
        30_029_304,
        182,
        |r| r.experience_percent = 115,
        CraftSytemType::WoodCutter,
        Raised::Experience,
        15,
    ),
    (
        30_029_248,
        183,
        |r| r.attack_speed_percent = 120,
        CraftSytemType::WoodCutter,
        Raised::Speed,
        20,
    ),
    // Bacon Wrapped Asparagus, Omelette: quarrying is the profession of the hammers (`FarmCraft`).
    (
        30_029_287,
        185,
        |r| r.experience_percent = 115,
        CraftSytemType::FarmCraft,
        Raised::Experience,
        15,
    ),
    (
        30_029_252,
        186,
        |r| r.attack_speed_percent = 120,
        CraftSytemType::FarmCraft,
        Raised::Speed,
        20,
    ),
    // Filet Mignon, Tomato Soup.
    (
        30_029_280,
        188,
        |r| r.experience_percent = 115,
        CraftSytemType::MineCraft,
        Raised::Experience,
        15,
    ),
    (
        30_029_249,
        189,
        |r| r.attack_speed_percent = 120,
        CraftSytemType::MineCraft,
        Raised::Speed,
        20,
    ),
    // Cream of Asparagus Soup, Delicious Salmon Steak.
    (
        30_029_281,
        191,
        |r| r.experience_percent = 115,
        CraftSytemType::Archaeology,
        Raised::Experience,
        15,
    ),
    (
        30_030_849,
        192,
        |r| r.attack_speed_percent = 140,
        CraftSytemType::Archaeology,
        Raised::Speed,
        40,
    ),
    // Puffer, Blue Marlin, Swordfish.
    (
        30_029_255,
        194,
        |r| r.experience_percent = 150,
        CraftSytemType::FishCraft,
        Raised::Experience,
        50,
    ),
    (
        30_029_254,
        195,
        |r| {
            r.attack_speed_percent = 150;
            r.experience_percent = 100;
        },
        CraftSytemType::FishCraft,
        Raised::Speed,
        50,
    ),
    (
        30_029_253,
        196,
        |r| {
            r.hit_rate = 150;
            r.experience_percent = 100;
        },
        CraftSytemType::FishCraft,
        Raised::Success,
        50,
    ),
    // Delicious Corn Soup, Baked Bonito.
    (
        30_030_848,
        197,
        |r| r.experience_percent = 125,
        CraftSytemType::Harvesting,
        Raised::Experience,
        25,
    ),
    (
        30_029_309,
        198,
        |r| r.attack_speed_percent = 120,
        CraftSytemType::Harvesting,
        Raised::Speed,
        20,
    ),
    // Roast Chicken, Asparagus with Poached Egg.
    (
        30_029_299,
        200,
        |r| r.experience_percent = 115,
        CraftSytemType::Skinning,
        Raised::Experience,
        15,
    ),
    (
        30_029_311,
        201,
        |r| r.attack_speed_percent = 120,
        CraftSytemType::Skinning,
        Raised::Speed,
        20,
    ),
    // Cream of Mushroom Soup, Grilled Perch.
    (
        30_029_306,
        203,
        |r| r.experience_percent = 115,
        CraftSytemType::Herbalism,
        Raised::Experience,
        15,
    ),
    (
        30_029_310,
        204,
        |r| r.attack_speed_percent = 120,
        CraftSytemType::Herbalism,
        Raised::Speed,
        20,
    ),
    // Zucchini with Sauce: the speed of every gathering profession.
    (
        30_029_285,
        206,
        |r| r.attack_speed_percent = 130,
        CraftSytemType::MineCraft,
        Raised::Speed,
        30,
    ),
    // Stuffed Eggplant, Crafting Speed Potion: every crafting profession.
    (
        30_029_200,
        209,
        |r| r.experience_percent = 115,
        CraftSytemType::Cooking,
        Raised::Experience,
        15,
    ),
    (
        30_029_274,
        225,
        |r| r.attack_speed_percent = 110,
        CraftSytemType::Cooking,
        Raised::Speed,
        10,
    ),
];

/// Every profession food adds the percent of its text to what it raises of its profession, the sum a turn
/// (`gathering::rules::turn_s`, `turn_experience`), a catch (`craft::fishing`) or a craft
/// (`craft::bonus`) reads, and to nothing else of that profession. Where a turn adds it is `guessed`
/// (`buff::profession`: the client's bodies read no buff).
// covers-skill: buff-182 buff-183 buff-185 buff-186 buff-188 buff-189 buff-191 buff-192 buff-194 buff-195
// covers-skill: buff-196 buff-197 buff-198 buff-200 buff-201 buff-203 buff-204 buff-206 buff-209 buff-225
#[test]
fn a_profession_food_adds_its_percent_to_what_it_raises() {
    for (magic, kind, edit, profession, raised, percent) in PROFESSION_FOODS {
        let food = row(magic, kind, 600, edit);
        let mut e = Eater::new(&[food]);
        let every = [Raised::Speed, Raised::Experience, Raised::Success];
        for other in every {
            assert_eq!(e.profession(profession, other), 0, "{magic}: before");
        }
        e.eat(magic, kind);
        for other in every {
            let expected = if other == raised { percent } else { 0 };
            assert_eq!(e.profession(profession, other), expected, "{magic}");
        }
    }
}

/// The gathering speed of `Zucchini with Sauce` (206, 30 %) reaches every gathering profession and leaves
/// fishing alone (`buff::profession`, read from the text "gathering speed", `guessed`); a profession's own
/// speed food (`Tomato Soup`, 189, 20 %) runs beside it and adds up.
// covers-skill: buff-206 buff-189
#[test]
fn the_gathering_speed_food_raises_every_gathering_profession_beside_its_own_food() {
    let zucchini = row(30_029_285, 206, 600, |r| r.attack_speed_percent = 130);
    let tomato = row(30_029_249, 189, 600, |r| r.attack_speed_percent = 120);
    let mut e = Eater::new(&[zucchini, tomato]);
    e.eat(30_029_285, 206);
    for profession in [
        CraftSytemType::WoodCutter,
        CraftSytemType::FarmCraft,
        CraftSytemType::MineCraft,
        CraftSytemType::Archaeology,
        CraftSytemType::Harvesting,
        CraftSytemType::Skinning,
        CraftSytemType::Herbalism,
    ] {
        assert_eq!(
            e.profession(profession, Raised::Speed),
            30,
            "{profession:?}"
        );
    }
    assert_eq!(e.profession(CraftSytemType::FishCraft, Raised::Speed), 0);
    assert_eq!(e.profession(CraftSytemType::Cooking, Raised::Speed), 0);
    e.eat(30_029_249, 189);
    assert_eq!(e.profession(CraftSytemType::MineCraft, Raised::Speed), 50);
    assert_eq!(e.profession(CraftSytemType::WoodCutter, Raised::Speed), 30);
}

/// The crafting speed potions (225): `Small Crafting Speed Potion` (30029273, `AttackSpeed` 105) and
/// `Crafting Speed Potion` (30029274, 110) set the client's process speed byte `m_CraftingProcessSpeedBonus`
/// to 105 and 110 (RE, K269: `Client_CraftingProcessSpeedChange`, neutral 100).
// covers-skill: buff-225
#[test]
fn a_crafting_speed_potion_sets_the_process_speed_of_its_text() {
    for (magic, column) in [(30_029_273, 105), (30_029_274, 110)] {
        let potion = row(magic, 225, 600, |r| r.attack_speed_percent = column);
        let mut e = Eater::new(&[potion]);
        assert_eq!(
            e.player().crafting_process_speed(&e.w.content),
            100,
            "{magic}: before"
        );
        e.eat(magic, 225);
        assert_eq!(
            e.player().crafting_process_speed(&e.w.content),
            u8::try_from(column).unwrap(),
            "{magic}"
        );
    }
}
