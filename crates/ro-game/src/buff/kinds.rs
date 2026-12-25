//! The table of the buff kinds (Phase 4 Task 38c): which column of a type-4 row goes, in which form, into
//! which input. What reads it, and where its numbers come from: [`super::columns`].

use ro_content::MagicType4;

use super::{AppliedAmounts, BuffType};

/// The neutral value of a type-4 percent column (`magic_type_4.md` 2: 100 = unchanged; 0 stands in rows
/// whose kind does not use the column).
pub(super) const PERCENT_NEUTRAL: i32 = 100;

/// A column of `content.magic_type_4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Column {
    /// `AttackSpeed`: with the professions' speed kinds their speed (`magic_type_4.md` 4.1 decision 3).
    AttackSpeed,
    Speed,
    Defence,
    DefencePercent,
    Attack,
    MagicAttack,
    MaxHealth,
    MaxHealthPercent,
    MaxMana,
    Strength,
    Stamina,
    Dexterity,
    Intelligence,
    Charisma,
    Fire,
    Cold,
    Lightning,
    Magic,
    Disease,
    Poison,
    Special,
    Experience,
    /// `HitRate`: with kind 196 the fishing success.
    HitRate,
    /// No column: the kind alone is the effect.
    Kind,
}

impl Column {
    pub(super) fn of(self, row: &MagicType4) -> i32 {
        match self {
            Self::AttackSpeed => row.attack_speed_percent,
            Self::Speed => row.movement_speed_percent,
            Self::Defence => row.defense,
            Self::DefencePercent => row.defense_percent,
            Self::Attack => row.attack,
            Self::MagicAttack => row.magic_attack,
            Self::MaxHealth => row.maximum_health,
            Self::MaxHealthPercent => row.maximum_health_percent,
            Self::MaxMana => row.maximum_mana,
            Self::Strength => row.strength,
            Self::Stamina => row.stamina,
            Self::Dexterity => row.dexterity,
            Self::Intelligence => row.intelligence,
            Self::Charisma => row.charisma,
            Self::Fire => row.resistances.fire,
            Self::Cold => row.resistances.cold,
            Self::Lightning => row.resistances.lightning,
            Self::Magic => row.resistances.magic,
            Self::Disease => row.resistances.disease,
            Self::Poison => row.resistances.poison,
            Self::Special => row.special_amount,
            Self::Experience => row.experience_percent,
            Self::HitRate => row.hit_rate,
            Self::Kind => 1,
        }
    }
}

/// How a column's number becomes the amount of an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// The number itself.
    Flat,
    /// The number taken away.
    Less,
    /// A percent with the neutral value 100 (120 = +20).
    Percent,
    /// The same percent of the unbuffed maximum HP, an absolute amount fixed at the apply.
    PercentOfHealth,
}

impl Form {
    /// The number `value` of a column as its distance from neutral.
    pub(super) fn signed(self, value: i32) -> i32 {
        match self {
            Self::Flat => value,
            Self::Less => value.saturating_neg(),
            Self::Percent | Self::PercentOfHealth if value == 0 => 0,
            Self::Percent | Self::PercentOfHealth => value.saturating_sub(PERCENT_NEUTRAL),
        }
    }
}

/// The input an amount goes into: a field of [`AppliedAmounts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Input {
    Strength,
    Stamina,
    Dexterity,
    Intelligence,
    Charisma,
    MaxHealth,
    MaxMana,
    Defence,
    DefencePercent,
    DefencePercentSecondary,
    AttackPercent,
    CappedAttackPercent,
    AttackGainCap,
    MagicPower,
    WeaponDamage,
    ArmourDefence,
    ArmourDefencePercent,
    WeaponKindPercent,
    WeaponDefenceReduction,
    AttackAgainstMonsters,
    DefenceAgainstMonsters,
    BlockMagic,
    Experience,
    Gold,
    BattlePoints,
    /// The percent a profession's food or scroll adds; its kind says to what ([`super::profession`]).
    Profession,
    /// By element: fire, cold, lightning, magic, disease, poison.
    Resistance(usize),
    /// By element, as above.
    ResistancePercent(usize),
    /// By weapon, in the order of `WeaponColumn`: dagger, sword, axe, mace, spear, bow, jamadar.
    WeaponDefence(usize),
    /// The defence against a staff, which the weapon-kind block has no column for (`guessed`).
    StaffDefence,
    /// Another system reads the entry itself: the movement slot ([`super::speed::fold`]), the freeze slot
    /// ([`super::speed::Frozen`]), [`super::entry`] or the debuff rules. It writes no amount.
    Entry,
}

impl Input {
    pub(super) fn slot(self, a: &mut AppliedAmounts) -> Option<&mut i32> {
        match self {
            Self::Strength => Some(&mut a.stats.strength),
            Self::Stamina => Some(&mut a.stats.stamina),
            Self::Dexterity => Some(&mut a.stats.dexterity),
            Self::Intelligence => Some(&mut a.stats.intelligence),
            Self::Charisma => Some(&mut a.stats.charisma),
            Self::MaxHealth => Some(&mut a.max_health),
            Self::MaxMana => Some(&mut a.max_mana),
            Self::Defence => Some(&mut a.defence),
            Self::DefencePercent => Some(&mut a.defence_percent),
            Self::DefencePercentSecondary => Some(&mut a.defence_percent_secondary),
            Self::AttackPercent => Some(&mut a.attack_percent),
            Self::CappedAttackPercent => Some(&mut a.capped_attack_percent),
            Self::AttackGainCap => Some(&mut a.attack_gain_cap),
            Self::MagicPower => Some(&mut a.magic_power),
            Self::WeaponDamage => Some(&mut a.weapon_damage),
            Self::ArmourDefence => Some(&mut a.armour_defence),
            Self::ArmourDefencePercent => Some(&mut a.armour_defence_percent),
            Self::WeaponKindPercent => Some(&mut a.weapon_kind_percent),
            Self::WeaponDefenceReduction => Some(&mut a.weapon_defence_reduction),
            Self::AttackAgainstMonsters => Some(&mut a.attack_against_monsters),
            Self::DefenceAgainstMonsters => Some(&mut a.defence_against_monsters),
            Self::BlockMagic => Some(&mut a.block_magic),
            Self::Experience => Some(&mut a.experience_percent),
            Self::Gold => Some(&mut a.gold_percent),
            Self::BattlePoints => Some(&mut a.battle_points),
            Self::Profession => Some(&mut a.profession_percent),
            Self::Resistance(index) => a.resistances.get_mut(index),
            Self::ResistancePercent(index) => a.resistance_percent.get_mut(index),
            Self::WeaponDefence(index) => a.weapon_defence.get_mut(index),
            Self::StaffDefence => Some(&mut a.staff_defence),
            Self::Entry => None,
        }
    }
}

/// One column of a kind: how its number goes into which input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Feed(pub(super) Column, pub(super) Form, pub(super) Input);

/// What makes an entry a debuff (`guessed (HDKO)`, `ME:152-416`). A debuff of an active kind refreshes it,
/// a buff of an active kind is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Nature {
    /// Always a buff.
    Buff,
    /// Always a debuff.
    Debuff,
    /// The first feed that is not neutral decides: below neutral is a debuff.
    Sign,
}

/// One row of the table.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Kind {
    pub(super) kind: BuffType,
    pub(super) nature: Nature,
    pub(super) feeds: &'static [Feed],
}

/// The feeds of a kind whose entry another system reads.
const ENTRY: &[Feed] = &[Feed(Column::Kind, Form::Flat, Input::Entry)];

/// A profession's experience kind: `ExpPct` is 100 + the bonus (115 = +15 %; the number of 20 of 20 rows is
/// the one of their texts, build 2026-12-04).
const PROFESSION_EXPERIENCE: &[Feed] =
    &[Feed(Column::Experience, Form::Percent, Input::Profession)];

/// A profession's speed kind: `AttackSpeed` is 100 + the bonus (120 = +20 %; 23 of 26 rows beside their
/// texts). The three `Gathering Speed Scroll`s name the number itself and take the percent of their texts
/// instead (K269 (1), `super::profession::TEXT_WINS`; register section "The foods and scrolls of the
/// professions").
const PROFESSION_SPEED: &[Feed] = &[Feed(Column::AttackSpeed, Form::Percent, Input::Profession)];

/// The fishing success kind: `HitRate` is 100 + the bonus (`Swordfish` 150, "by 50%"; `Mystic Leviathan`
/// holds 150 too and names 100 %).
const PROFESSION_SUCCESS: &[Feed] = &[Feed(Column::HitRate, Form::Percent, Input::Profession)];

/// One row of a profession's kind: always the player's own buff.
const fn profession(kind: BuffType, feeds: &'static [Feed]) -> Kind {
    Kind {
        kind,
        nature: Nature::Buff,
        feeds,
    }
}

/// The table (module documentation). A kind without a row, and one without a feed, changes nothing.
pub(super) static KINDS: &[Kind] = {
    use Column as C;
    use Form::{Flat, Less, Percent, PercentOfHealth};
    use Input as I;
    use Nature::{Buff, Debuff, Sign};
    &[
        // `ME:633-667`; the flat form observed.
        Kind {
            kind: BuffType::MAX_HEALTH,
            nature: Sign,
            feeds: &[
                Feed(C::MaxHealth, Flat, I::MaxHealth),
                Feed(C::MaxHealthPercent, PercentOfHealth, I::MaxHealth),
            ],
        },
        // `ME:669-672`; flat observed on a player, the percent on a monster.
        Kind {
            kind: BuffType::DEFENCE,
            nature: Sign,
            feeds: &[
                Feed(C::Defence, Flat, I::Defence),
                Feed(C::DefencePercent, Percent, I::DefencePercent),
            ],
        },
        // Observed on the displayed attack.
        Kind {
            kind: BuffType::ATTACK,
            nature: Sign,
            feeds: &[Feed(C::Attack, Percent, I::AttackPercent)],
        },
        Kind {
            kind: BuffType::SPEED,
            nature: Sign,
            feeds: &[Feed(C::Speed, Percent, I::Entry)],
        },
        Kind {
            kind: BuffType::SLOW,
            nature: Debuff,
            feeds: &[Feed(C::Speed, Percent, I::Entry)],
        },
        Kind {
            kind: BuffType::MEDITATE,
            nature: Debuff,
            feeds: &[Feed(C::Speed, Percent, I::Entry)],
        },
        // Observed for STR. The hidden rows of `Marauder` and `Ripper` hold `MaxHPPct` 105 and no stat (every
        // other row of the kind 100): the percent of the unbuffed maximum HP, as for `BuffType` 1 (guessed).
        Kind {
            kind: BuffType::STATS,
            nature: Sign,
            feeds: &[
                Feed(C::Strength, Flat, I::Strength),
                Feed(C::Stamina, Flat, I::Stamina),
                Feed(C::Dexterity, Flat, I::Dexterity),
                Feed(C::Intelligence, Flat, I::Intelligence),
                Feed(C::Charisma, Flat, I::Charisma),
                Feed(C::MaxHealthPercent, PercentOfHealth, I::MaxHealth),
            ],
        },
        // `ME:743-751`.
        Kind {
            kind: BuffType::RESISTANCES,
            nature: Buff,
            feeds: &[
                Feed(C::Fire, Flat, I::Resistance(0)),
                Feed(C::Cold, Flat, I::Resistance(1)),
                Feed(C::Lightning, Flat, I::Resistance(2)),
                Feed(C::Magic, Flat, I::Resistance(3)),
                Feed(C::Disease, Flat, I::Resistance(4)),
                Feed(C::Poison, Flat, I::Resistance(5)),
            ],
        },
        // The descriptions name the number; `Manaflux` also "reduces defense by 20%" (`ACPct` 80).
        Kind {
            kind: BuffType::MAGIC_ATTACK,
            nature: Sign,
            feeds: &[
                Feed(C::MagicAttack, Percent, I::MagicPower),
                Feed(C::DefencePercent, Percent, I::DefencePercent),
            ],
        },
        // `ExpPct` holds the bonus itself (7 of 7 descriptions).
        Kind {
            kind: BuffType::EXPERIENCE,
            nature: Buff,
            feeds: &[Feed(C::Experience, Flat, I::Experience)],
        },
        // `ME:1222-1228`.
        Kind {
            kind: BuffType::WEAPON_DAMAGE,
            nature: Sign,
            feeds: &[Feed(C::Attack, Flat, I::WeaponDamage)],
        },
        // `ME:1230-1237`.
        Kind {
            kind: BuffType::WEAPON_DEFENCE,
            nature: Sign,
            feeds: &[
                Feed(C::Defence, Flat, I::ArmourDefence),
                Feed(C::DefencePercent, Percent, I::ArmourDefencePercent),
            ],
        },
        // `ExpPct` holds the bonus itself (5, 10, 10; 3 of 3 descriptions).
        Kind {
            kind: BuffType::GOLD,
            nature: Buff,
            feeds: &[Feed(C::Experience, Flat, I::Gold)],
        },
        // `Frenzy`: "increases physical attack power by 25% (Max 400AP) but decreases physical defense by 400".
        Kind {
            kind: BuffType::FRENZY,
            nature: Sign,
            feeds: &[
                Feed(C::Attack, Percent, I::CappedAttackPercent),
                Feed(C::Special, Flat, I::AttackGainCap),
                Feed(C::Defence, Flat, I::Defence),
            ],
        },
        Kind {
            kind: BuffType::FREEZE,
            nature: Debuff,
            feeds: &[Feed(C::Kind, Flat, I::Entry)],
        },
        Kind {
            kind: BuffType::STUN,
            nature: Debuff,
            feeds: &[Feed(C::Kind, Flat, I::Entry)],
        },
        // The debuffs of `crate::magic::debuff`: a landing reads the entry.
        Kind {
            kind: BuffType::DEBUFF_IMMUNITY,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::DEBUFF_REFLECTION,
            nature: Buff,
            feeds: ENTRY,
        },
        // Read where the holder acts (`crate::magic::gates::debuffed`, `Instance::land_buff`).
        Kind {
            kind: BuffType::BLIND,
            nature: Debuff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::SILENCE,
            nature: Debuff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::NO_TELEPORT,
            nature: Debuff,
            feeds: ENTRY,
        },
        // `Confuse`: "Shuffles the target's skillbar for 2s". The shuffle is the client's own on the s2c 0x23
        // of the kind (RE SK-4, `docs/phase-4/re-sk-native-impls.md`); the server lands the entry for the
        // row's time and nothing more reads it (K318, guessed).
        Kind {
            kind: BuffType::CONFUSE,
            nature: Debuff,
            feeds: ENTRY,
        },
        // Their effects read the entry's row (`super::entry`).
        Kind {
            kind: BuffType::INSTANT_CAST,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::REFLECT_HIT,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::MANA_REGENERATION,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::IMMORTAL,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::LESS_RECOVERY,
            nature: Debuff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::MANA_FIRST,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::CRITICAL,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::HEALING_HITS,
            nature: Buff,
            feeds: ENTRY,
        },
        Kind {
            kind: BuffType::MANA_BURN_HIT,
            nature: Buff,
            feeds: ENTRY,
        },
        // `Warlord's Instinct`: the attack of the seconds after a kill.
        Kind {
            kind: BuffType::ATTACK_AFTER_KILL,
            nature: Sign,
            feeds: &[Feed(C::Attack, Percent, I::AttackPercent)],
        },
        // `Last Bastion` lowers its own attack and is a buff all the same.
        Kind {
            kind: BuffType::ABSORB_HIT,
            nature: Buff,
            feeds: &[Feed(C::Attack, Percent, I::AttackPercent)],
        },
        // The attack and defence potions: a kind of their own, so they run beside the scrolls (2, 4).
        Kind {
            kind: BuffType::POTION,
            nature: Sign,
            feeds: &[
                Feed(C::Attack, Percent, I::AttackPercent),
                Feed(C::Defence, Flat, I::Defence),
            ],
        },
        // `ME:1133-1140`.
        Kind {
            kind: BuffType::DAGGER_DEFENCE,
            nature: Debuff,
            feeds: &[Feed(C::Special, Less, I::WeaponKindPercent)],
        },
        Kind {
            kind: BuffType::BATTLE_POINTS,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::BattlePoints)],
        },
        // `Carp`.
        Kind {
            kind: BuffType::FOOD_MAX_HEALTH,
            nature: Sign,
            feeds: &[
                Feed(C::MaxHealth, Flat, I::MaxHealth),
                Feed(C::MaxHealthPercent, PercentOfHealth, I::MaxHealth),
            ],
        },
        // Observed: `Undying` +20.
        Kind {
            kind: BuffType::UNDYING,
            nature: Sign,
            feeds: &[Feed(C::DefencePercent, Flat, I::DefencePercentSecondary)],
        },
        // `Magic Weakness`: "by 30%", the columns hold 70.
        Kind {
            kind: BuffType::RESISTANCES_DOWN,
            nature: Debuff,
            feeds: &[
                Feed(C::Fire, Percent, I::ResistancePercent(0)),
                Feed(C::Cold, Percent, I::ResistancePercent(1)),
                Feed(C::Lightning, Percent, I::ResistancePercent(2)),
            ],
        },
        // Runs beside the scroll of 11; `ExpPct` holds the bonus itself (4 of 4 descriptions).
        Kind {
            kind: BuffType::FOOD_EXPERIENCE,
            nature: Buff,
            feeds: &[Feed(C::Experience, Flat, I::Experience)],
        },
        // `Skipjack`; the client recomputes the maximum MP for this kind (`docs/phase-3/task-28-buffs.md`).
        Kind {
            kind: BuffType::FOOD_MAX_MANA,
            nature: Sign,
            feeds: &[Feed(C::MaxMana, Flat, I::MaxMana)],
        },
        // "Protects from magical effects".
        Kind {
            kind: BuffType::MAGIC_BARRIER,
            nature: Buff,
            feeds: &[Feed(C::Kind, Flat, I::BlockMagic)],
        },
        // `Rampage`: attack +15 %, defence -20 % (`ACPct` 80), resistances -25 % (the columns hold 25, unlike
        // 181). The critical damage it takes (`SpecialAmount` 125) has no critical hit to scale.
        Kind {
            kind: BuffType::RAMPAGE,
            nature: Sign,
            feeds: &[
                Feed(C::Attack, Percent, I::AttackPercent),
                Feed(C::DefencePercent, Percent, I::DefencePercent),
                Feed(C::Fire, Less, I::ResistancePercent(0)),
                Feed(C::Cold, Less, I::ResistancePercent(1)),
                Feed(C::Lightning, Less, I::ResistancePercent(2)),
            ],
        },
        // `SpecialAmount` is the percent (4 of 4 descriptions), as for 224.
        Kind {
            kind: BuffType::ATTACK_AGAINST_MONSTERS,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::AttackAgainstMonsters)],
        },
        Kind {
            kind: BuffType::DEFENCE_AGAINST_MONSTERS,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::DefenceAgainstMonsters)],
        },
        // The weapon defence scrolls. The staff one (233) holds its number in `MagicAttack` ("by 5": `MagicAttack`
        // 5, `SpecialAmount` 0), and 234 holds its staff part there too (`MagicAttack` = `SpecialAmount`, 2 and
        // 5). The client's weapon-kind block has no staff column, so the staff defence is a server input of its
        // own ([`crate::combat::mitigation::staff_defence_damage`], guessed).
        Kind {
            kind: BuffType::DAGGER_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(0))],
        },
        Kind {
            kind: BuffType::SWORD_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(1))],
        },
        Kind {
            kind: BuffType::AXE_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(2))],
        },
        Kind {
            kind: BuffType::CLUB_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(3))],
        },
        Kind {
            kind: BuffType::SPEAR_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(4))],
        },
        Kind {
            kind: BuffType::BOW_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(5))],
        },
        Kind {
            kind: BuffType::CLAW_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefence(6))],
        },
        Kind {
            kind: BuffType::STAFF_DEFENCE_SCROLL,
            nature: Buff,
            feeds: &[Feed(C::MagicAttack, Flat, I::StaffDefence)],
        },
        Kind {
            kind: BuffType::ALL_WEAPON_DEFENCES,
            nature: Buff,
            feeds: &[
                Feed(C::MagicAttack, Flat, I::StaffDefence),
                Feed(C::Special, Flat, I::WeaponDefence(0)),
                Feed(C::Special, Flat, I::WeaponDefence(1)),
                Feed(C::Special, Flat, I::WeaponDefence(2)),
                Feed(C::Special, Flat, I::WeaponDefence(3)),
                Feed(C::Special, Flat, I::WeaponDefence(4)),
                Feed(C::Special, Flat, I::WeaponDefence(5)),
                Feed(C::Special, Flat, I::WeaponDefence(6)),
            ],
        },
        // `De Buff Reduce %20` and `%10`: a debuff landing on the holder lasts `SpecialAmount` (80, 90) percent
        // of its time (`super::entry::debuff_time_percent`; K318, guessed from the names and the column).
        Kind {
            kind: BuffType::SHORTER_DEBUFFS,
            nature: Buff,
            feeds: ENTRY,
        },
        // 242 and 243 are procs of accessories, which do not fire yet; 244 also the magic attack foods.
        Kind {
            kind: BuffType::PROC_MAX_HEALTH,
            nature: Buff,
            feeds: &[Feed(C::MaxHealth, Flat, I::MaxHealth)],
        },
        Kind {
            kind: BuffType::PROC_DEFENCE,
            nature: Buff,
            feeds: &[Feed(C::DefencePercent, Percent, I::DefencePercent)],
        },
        Kind {
            kind: BuffType::PROC_ATTACK,
            nature: Buff,
            feeds: &[
                Feed(C::Attack, Percent, I::AttackPercent),
                Feed(C::MagicAttack, Percent, I::MagicPower),
            ],
        },
        // `Fragility`: "decreases the Weapon-Defenses by 50%", `SpecialAmount` 50.
        Kind {
            kind: BuffType::WEAPON_DEFENCE_DOWN,
            nature: Debuff,
            feeds: &[Feed(C::Special, Flat, I::WeaponDefenceReduction)],
        },
        // The foods and scrolls of the professions (Phase 5, after Task 15b): read where a turn, a catch or a
        // craft adds its percents (`super::profession`).
        profession(BuffType::WOODCUTTING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::WOODCUTTING_SPEED, PROFESSION_SPEED),
        profession(BuffType::QUARRYING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::QUARRYING_SPEED, PROFESSION_SPEED),
        profession(BuffType::MINING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::MINING_SPEED, PROFESSION_SPEED),
        profession(BuffType::ARCHAEOLOGY_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::ARCHAEOLOGY_SPEED, PROFESSION_SPEED),
        profession(BuffType::FISHING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::FISHING_SPEED, PROFESSION_SPEED),
        profession(BuffType::FISHING_SUCCESS, PROFESSION_SUCCESS),
        profession(BuffType::HARVESTING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::HARVESTING_SPEED, PROFESSION_SPEED),
        profession(BuffType::SKINNING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::SKINNING_SPEED, PROFESSION_SPEED),
        profession(BuffType::HERBALISM_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::HERBALISM_SPEED, PROFESSION_SPEED),
        profession(BuffType::GATHERING_SPEED, PROFESSION_SPEED),
        profession(BuffType::CRAFTING_EXPERIENCE, PROFESSION_EXPERIENCE),
        profession(BuffType::CRAFTING_SPEED, PROFESSION_SPEED),
    ]
};
