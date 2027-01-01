//! Runes: what each rune stone does, what it costs, how often it works, and the bonuses it can write
//! (Phase 5 Task 3; `docs/phase-4/re-sets-runes.md`, "Rune socket 0x40: what the client proves").
//!
//! **The stone decides what is done** ([`rune_stone`]): the request has no operation. What each stone does
//! is the text of its item, its chance the client's `getRuneSuccessRate` (`0x1455840A0`), the fee the
//! client's `getRuneCostByItemTable` (`0x1455836C0`, [`rune_fee`]). `success_rate_basis_points` of
//! `content.rune_stone` is 10,000 in every row and is not used.
//!
//! **The bonuses** are the rows of `content.rune_stone_type` ([`RuneTable`]), by the table of the item's
//! place and the stone:
//! - a **permanent** rune (508150101 to 508150104) rolls among the bonuses of its stone. The weights add up
//!   to 6,300 to 8,200: they are relative (K324, the user's decision), so a bonus is chosen by its weight
//!   over the sum of the weights of the bonuses the item may get, and a rune that takes always gets one.
//!   The bonuses of `content.rune_excluded_bonus` never come (patch 10.0.4) and are not in that sum;
//! - a **temporary** rune (508150113 to 508150118, an "Arcstone") carries its bonus in itself: its
//!   duration is `bonus type × 1000 + level` ([`timed_rune_key`]), as the monster pools hand it out, and
//!   with the quality of the stone in front that is the key of its row. What is rolled is the lifetime
//!   (weights 5,000, 3,000, 2,000);
//! - a **shoulder** rune (508161000, 508163000) rolls in the table of its own socket.
//!
//! A bonus of weight 0 is never written.
//!
//! **Every place has a table of timed runes** (`DT_*RuneValue_Expirated`, P9-139,
//! `docs/phase-9/re-r2-p9-139-expirated-runes.md`): the weapons, the shield and each armour piece. Only
//! the three weapon tables hold bonuses in the build; the armour tables are copies of
//! `DT_DefaultRuneValue_Expirated`, whose 5,280 records are empty. Which items get a temporary socket at
//! all is the client's rule ([`RuneBonusTable::has_temporary_socket`]). When a timed rune ends, its
//! socket is refreshed to the matching record of its place's table ([`RuneTable::has_record`]).

pub mod arcstone;

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::{EItemClassQuality, ERuinFlagType, ERuinLimitedSlotType, ERuinType};
use ro_util::{Gold, ItemId};

use crate::{ContentError, InvalidValue};

/// The quality of an item or a rune stone, the regenerated classes with their plain ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuneTier {
    /// Class 1.
    Common,
    /// Class 2.
    Rare,
    /// Classes 3 and 5.
    Epic,
    /// Classes 33 and 35.
    Unique,
    /// Classes 36 and 38.
    Legendary,
    /// Classes 39 and 41.
    Mythic,
}

impl RuneTier {
    /// The tier of the item class `quality` (`EItemClassQuality`); `None` for a class that takes no rune:
    /// the jewellery classes 34, 37 and 40, and every class the client's fee table does not have.
    pub fn of_quality(quality: i32) -> Option<Self> {
        use EItemClassQuality as Q;
        match Q::try_from(u8::try_from(quality).ok()?).ok()? {
            Q::CommonArmorWeapon => Some(Self::Common),
            Q::RareArmorWeapon => Some(Self::Rare),
            Q::EpicArmorWeapon | Q::EpicRegeneratedArmorWeapon => Some(Self::Epic),
            Q::UniqueArmorWeapon | Q::UniqueRegeneratedArmorWeapon => Some(Self::Unique),
            Q::LegendaryArmorWeapon | Q::LegendaryRegeneratedArmorWeapon => Some(Self::Legendary),
            Q::MythicArmorWeapon | Q::MythicRegeneratedArmorWeapon => Some(Self::Mythic),
            _ => None,
        }
    }

    /// The plain item class of the tier: the first part of a temporary rune's key.
    fn plain_class(self) -> i32 {
        use EItemClassQuality as Q;
        i32::from(u8::from(match self {
            Self::Common => Q::CommonArmorWeapon,
            Self::Rare => Q::RareArmorWeapon,
            Self::Epic => Q::EpicArmorWeapon,
            Self::Unique => Q::UniqueArmorWeapon,
            Self::Legendary => Q::LegendaryArmorWeapon,
            Self::Mythic => Q::MythicArmorWeapon,
        }))
    }
}

/// The three kinds of rune sockets. An item holds a kind as `RuinFlag`: 0, 1 (2 once its rune has ended)
/// and, on a shoulder, 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneSocketKind {
    /// Its rune stays.
    Permanent,
    /// Its rune ends.
    Temporary,
    /// One of the four sockets of a shoulder with reforgeable runes.
    Shoulder,
}

/// What a rune stone does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneStoneUse {
    /// Creates a socket on an item without one.
    Open(RuneSocketKind),
    /// Unlocks a locked socket.
    Unlock(RuneSocketKind),
    /// Removes the rune of a socket.
    Clear(RuneSocketKind),
    /// Writes a permanent rune of this quality.
    WritePermanent(RuneTier),
    /// Writes a temporary rune of this quality.
    WriteTemporary(RuneTier),
    /// Writes one rune of a shoulder.
    WriteShoulder,
    /// Replaces every rune a shoulder holds, whatever their number (official: F 30935, 2026-08-08).
    RenewShoulder,
}

/// A rune stone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneStone {
    /// The item.
    pub item: ItemId,
    /// What it does.
    pub usage: RuneStoneUse,
    /// How often it works, in percent.
    pub success_percent: i32,
}

/// The stone that writes one shoulder rune.
pub const SHOULDER_IMBUEMENT: ItemId = ItemId(508_161_000);
/// The stone that replaces the four runes of a shoulder.
pub const SHOULDER_RENEWAL: ItemId = ItemId(508_163_000);

const fn stone(item: i32, usage: RuneStoneUse, success_percent: i32) -> RuneStone {
    RuneStone {
        item: ItemId(item),
        usage,
        success_percent,
    }
}

/// Every rune stone of the build (module documentation).
pub const RUNE_STONES: [RuneStone; 20] = [
    stone(
        508_150_101,
        RuneStoneUse::WritePermanent(RuneTier::Common),
        60,
    ),
    stone(
        508_150_102,
        RuneStoneUse::WritePermanent(RuneTier::Rare),
        70,
    ),
    stone(
        508_150_103,
        RuneStoneUse::WritePermanent(RuneTier::Epic),
        80,
    ),
    stone(
        508_150_104,
        RuneStoneUse::WritePermanent(RuneTier::Unique),
        90,
    ),
    // Tome of Destruction, Tome of Desire, Tome of Genesis.
    stone(
        508_150_105,
        RuneStoneUse::Clear(RuneSocketKind::Permanent),
        100,
    ),
    stone(
        508_150_106,
        RuneStoneUse::Unlock(RuneSocketKind::Permanent),
        100,
    ),
    stone(
        508_150_107,
        RuneStoneUse::Open(RuneSocketKind::Permanent),
        100,
    ),
    // Arcstone Removal, Rune Slot Unlock Scroll.
    stone(
        508_150_111,
        RuneStoneUse::Clear(RuneSocketKind::Temporary),
        100,
    ),
    stone(
        508_150_112,
        RuneStoneUse::Unlock(RuneSocketKind::Temporary),
        100,
    ),
    stone(
        508_150_113,
        RuneStoneUse::WriteTemporary(RuneTier::Common),
        60,
    ),
    stone(
        508_150_114,
        RuneStoneUse::WriteTemporary(RuneTier::Rare),
        70,
    ),
    stone(
        508_150_115,
        RuneStoneUse::WriteTemporary(RuneTier::Epic),
        80,
    ),
    stone(
        508_150_116,
        RuneStoneUse::WriteTemporary(RuneTier::Unique),
        90,
    ),
    stone(
        508_150_117,
        RuneStoneUse::WriteTemporary(RuneTier::Legendary),
        90,
    ),
    stone(
        508_150_118,
        RuneStoneUse::WriteTemporary(RuneTier::Mythic),
        90,
    ),
    // Arcstone of Genesis.
    stone(
        508_150_119,
        RuneStoneUse::Open(RuneSocketKind::Temporary),
        100,
    ),
    // Shoulder Clear Scroll, Imbuement, Slot Unlock, Renewal.
    stone(
        508_160_000,
        RuneStoneUse::Clear(RuneSocketKind::Shoulder),
        100,
    ),
    stone(SHOULDER_IMBUEMENT.0, RuneStoneUse::WriteShoulder, 100),
    stone(
        508_162_000,
        RuneStoneUse::Unlock(RuneSocketKind::Shoulder),
        100,
    ),
    stone(SHOULDER_RENEWAL.0, RuneStoneUse::RenewShoulder, 100),
];

/// The rune stone `item` is, if it is one.
pub fn rune_stone(item: ItemId) -> Option<RuneStone> {
    RUNE_STONES.iter().find(|stone| stone.item == item).copied()
}

/// The gold one use of `usage` on an item of `tier` costs, before the premium's discount
/// (`getRuneCostByItemTable`): opening a socket has its own price, everything else the other one.
pub fn rune_fee(tier: RuneTier, usage: RuneStoneUse) -> Gold {
    let (other, open) = match tier {
        RuneTier::Common => (1_000_000, 10_000_000),
        RuneTier::Rare => (2_000_000, 25_000_000),
        RuneTier::Epic => (5_000_000, 50_000_000),
        RuneTier::Unique => (7_000_000, 100_000_000),
        RuneTier::Legendary => (10_000_000, 200_000_000),
        RuneTier::Mythic => (12_000_000, 400_000_000),
    };
    Gold(if matches!(usage, RuneStoneUse::Open(_)) {
        open
    } else {
        other
    })
}

/// The upgrade step an item of the class `quality` needs for a temporary socket
/// (`getMaximumUseableRuneCount` `0x145582190`, mode 1); `None` for a class that never gets one.
pub fn temporary_socket_step(quality: i32) -> Option<i32> {
    match RuneTier::of_quality(quality)? {
        RuneTier::Common | RuneTier::Rare => None,
        RuneTier::Epic => Some(9),
        RuneTier::Unique | RuneTier::Legendary | RuneTier::Mythic => Some(8),
    }
}

/// The key of the row a temporary rune stone writes: `class × 1,000,000 + duration`, the duration of the
/// stone being `bonus type × 1000 + level` (508150115 with 3001 is the row 3003001, "HP BONUS, Epic,
/// +1"). `None` for a duration outside `1 ..= 999,999`.
pub fn timed_rune_key(tier: RuneTier, stone_duration: i32) -> Option<i32> {
    const CLASS_FACTOR: i32 = 1_000_000;
    if !(1..CLASS_FACTOR).contains(&stone_duration) {
        return None;
    }
    tier.plain_class()
        .checked_mul(CLASS_FACTOR)?
        .checked_add(stone_duration)
}

/// The DataTables a rune is rolled in, by the place of the item (read from the tables' names, `guessed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuneBonusTable {
    /// Boots.
    Boot,
    /// Gloves.
    Glove,
    /// Helmets.
    Helmet,
    /// Trousers.
    Pad,
    /// Body armour.
    Pauldron,
    /// One-handed weapons.
    OneHand,
    /// Two-handed weapons.
    TwoHand,
    /// Shields.
    Shield,
    /// Temporary runes of one-handed weapons.
    OneHandTimed,
    /// Temporary runes of two-handed weapons.
    TwoHandTimed,
    /// Temporary runes of shields.
    ShieldTimed,
    /// Temporary runes of boots.
    BootTimed,
    /// Temporary runes of gloves.
    GloveTimed,
    /// Temporary runes of helmets.
    HelmetTimed,
    /// Temporary runes of trousers.
    PadTimed,
    /// Temporary runes of body armour.
    PauldronTimed,
    /// The first socket of a shoulder.
    Shoulder1,
    /// The second one.
    Shoulder2,
    /// The third one.
    Shoulder3,
    /// The fourth one.
    Shoulder4,
}

impl RuneBonusTable {
    /// Every table.
    pub const ALL: [Self; 20] = [
        Self::Boot,
        Self::Glove,
        Self::Helmet,
        Self::Pad,
        Self::Pauldron,
        Self::OneHand,
        Self::TwoHand,
        Self::Shield,
        Self::OneHandTimed,
        Self::TwoHandTimed,
        Self::ShieldTimed,
        Self::BootTimed,
        Self::GloveTimed,
        Self::HelmetTimed,
        Self::PadTimed,
        Self::PauldronTimed,
        Self::Shoulder1,
        Self::Shoulder2,
        Self::Shoulder3,
        Self::Shoulder4,
    ];

    /// The four tables of a shoulder, by socket.
    pub const SHOULDER: [Self; 4] = [
        Self::Shoulder1,
        Self::Shoulder2,
        Self::Shoulder3,
        Self::Shoulder4,
    ];

    /// `content.rune_stone_type.rune_table`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Boot => "DT_ArmorBootRuneValue",
            Self::Glove => "DT_ArmorGloveRuneValue",
            Self::Helmet => "DT_ArmorHelmetRuneValue",
            Self::Pad => "DT_ArmorPadRuneValue",
            Self::Pauldron => "DT_ArmorPauldronRuneValue",
            Self::OneHand => "DT_WeaponOneHandRuneValue",
            Self::TwoHand => "DT_WeaponTwoHandRuneValue",
            Self::Shield => "DT_WeaponShieldRuneValue",
            Self::OneHandTimed => "DT_WeaponOneHandRuneValue_Expirated",
            Self::TwoHandTimed => "DT_WeaponTwoHandRuneValue_Expirated",
            Self::ShieldTimed => "DT_WeaponShieldRuneValue_Expirated",
            Self::BootTimed => "DT_ArmorBootRuneValue_Expirated",
            Self::GloveTimed => "DT_ArmorGloveRuneValue_Expirated",
            Self::HelmetTimed => "DT_ArmorHelmetRuneValue_Expirated",
            Self::PadTimed => "DT_ArmorPadRuneValue_Expirated",
            Self::PauldronTimed => "DT_ArmorPauldronRuneValue_Expirated",
            Self::Shoulder1 => "DT_ReforgableRune_Slot1",
            Self::Shoulder2 => "DT_ReforgableRune_Slot2",
            Self::Shoulder3 => "DT_ReforgableRune_Slot3",
            Self::Shoulder4 => "DT_ReforgableRune_Slot4",
        }
    }

    /// The table `name`; `None` for one no item uses: the default tables (weights of 0, or no bonus at
    /// all), jewellery (K216 (1), K324), the gathering tools and the shoulder table without a socket.
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|table| table.name() == name)
    }

    /// The table of the temporary runes of the same items (`_Expirated`, one for every place, P9-139);
    /// `None` for a table of temporary runes itself and for the shoulder's tables.
    pub fn timed(self) -> Option<Self> {
        match self {
            Self::OneHand => Some(Self::OneHandTimed),
            Self::TwoHand => Some(Self::TwoHandTimed),
            Self::Shield => Some(Self::ShieldTimed),
            Self::Boot => Some(Self::BootTimed),
            Self::Glove => Some(Self::GloveTimed),
            Self::Helmet => Some(Self::HelmetTimed),
            Self::Pad => Some(Self::PadTimed),
            Self::Pauldron => Some(Self::PauldronTimed),
            _ => None,
        }
    }

    /// Whether the items of this permanent table get a temporary socket: weapons and shields, not the
    /// four armour kinds (`getMaximumUseableRuneCount`, `docs/phase-4/re-sets-runes.md`). Their own
    /// tables of timed runes exist all the same ([`Self::timed`]).
    pub fn has_temporary_socket(self) -> bool {
        matches!(self, Self::OneHand | Self::TwoHand | Self::Shield)
    }

    /// Whether the table holds permanent runes: the bonuses taken out of the pools count here only.
    fn is_permanent(self) -> bool {
        matches!(
            self,
            Self::Boot
                | Self::Glove
                | Self::Helmet
                | Self::Pad
                | Self::Pauldron
                | Self::OneHand
                | Self::TwoHand
                | Self::Shield
        )
    }
}

/// One `content.rune_stone_type` row: a bonus a stone can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneBonusRow {
    /// `rune_type`.
    pub kind: ERuinType,
    /// `minimum_value`: the lowest value.
    pub minimum: i32,
    /// `maximum_value`: the highest value.
    pub maximum: i32,
    /// `drop_rate`: its weight among the rows of the stone.
    pub weight: i32,
    /// `rune_flag`.
    pub flag: ERuinFlagType,
    /// `limited_slot`: the equipment slot the bonus counts in.
    pub limited: ERuinLimitedSlotType,
    /// `expiration_time` in minutes: 43,200, 86,400 and 129,600 are 30, 60 and 90 days (`guessed`, E-8);
    /// 0 for a rune that stays.
    pub lifetime_minutes: i32,
}

/// The bonuses every stone can write (module documentation).
#[derive(Debug, Clone, Default)]
pub struct RuneTable {
    pools: BTreeMap<(RuneBonusTable, i32), Vec<RuneBonusRow>>,
}

impl RuneTable {
    /// The table of `rows` (table, `rune_stone_id`, bonus) without the bonuses `excluded` from the
    /// permanent runes.
    ///
    /// # Errors
    /// [`ContentError::InvalidValue`] for a highest value below the lowest one, a negative weight or
    /// lifetime, and weights whose sum passes an `i32`.
    pub fn new(
        rows: impl IntoIterator<Item = (RuneBonusTable, i32, RuneBonusRow)>,
        excluded: &[ERuinType],
    ) -> Result<Self, ContentError> {
        let invalid = |column, value: i32| ContentError::InvalidValue {
            table: "rune_stone_type",
            column,
            value: InvalidValue::Number(i64::from(value)),
        };
        let mut pools: BTreeMap<_, Vec<RuneBonusRow>> = BTreeMap::new();
        for (table, stone, row) in rows {
            if row.maximum < row.minimum {
                return Err(invalid("maximum_value", row.maximum));
            }
            if row.weight < 0 {
                return Err(invalid("drop_rate", row.weight));
            }
            if row.lifetime_minutes < 0 {
                return Err(invalid("expiration_time", row.lifetime_minutes));
            }
            if row.weight == 0 || (table.is_permanent() && excluded.contains(&row.kind)) {
                continue;
            }
            let pool = pools.entry((table, stone)).or_default();
            pool.push(row);
            if weight_sum(pool).is_none() {
                return Err(invalid("drop_rate", row.weight));
            }
        }
        Ok(Self { pools })
    }

    /// The bonuses the stone `stone` can write in `table`; empty when it has none there. `stone` is an
    /// item number, or the [`timed_rune_key`] of a temporary rune.
    pub fn pool(&self, table: RuneBonusTable, stone: i32) -> &[RuneBonusRow] {
        self.pools
            .get(&(table, stone))
            .map_or(&[], |pool| pool.as_slice())
    }

    /// Whether some table holds bonuses of the stone `stone` (an item number, or the [`timed_rune_key`] of a
    /// temporary rune): the next level of an Arcstone exists ([`arcstone`]).
    pub fn has_stone(&self, stone: i32) -> bool {
        self.pools.keys().any(|(_, key)| *key == stone)
    }

    /// Whether `table` holds a record whose bonus is `kind` with `value` in its range: the record an
    /// ended timed rune of that place is refreshed to (P9-139). A socket does not keep the number of the
    /// stone that wrote it, so any record of the table with that bonus and value counts.
    pub fn has_record(&self, table: RuneBonusTable, kind: ERuinType, value: i32) -> bool {
        self.pools
            .range((table, i32::MIN)..=(table, i32::MAX))
            .flat_map(|(_, pool)| pool.iter())
            .any(|row| row.kind == kind && (row.minimum..=row.maximum).contains(&value))
    }

    /// How many bonuses can be written.
    pub fn len(&self) -> usize {
        self.pools.values().map(Vec::len).sum()
    }

    /// `true` if no bonus is loaded.
    pub fn is_empty(&self) -> bool {
        self.pools.is_empty()
    }

    /// The bonus types that can come in `table`.
    pub fn kinds_of(&self, table: RuneBonusTable) -> BTreeSet<u8> {
        self.pools
            .iter()
            .filter(|((of, _), _)| *of == table)
            .flat_map(|(_, pool)| pool.iter().map(|row| u8::from(row.kind)))
            .collect()
    }
}

/// The sum of the weights of `pool`; `None` past an `i32`.
pub fn weight_sum(pool: &[RuneBonusRow]) -> Option<i32> {
    pool.iter()
        .try_fold(0i32, |sum, row| sum.checked_add(row.weight))
}

/// The row the draw `drawn` of `1 ..= weight_sum` falls on; `None` outside that range.
pub fn row_of_draw(pool: &[RuneBonusRow], drawn: i32) -> Option<&RuneBonusRow> {
    let mut left = drawn.checked_sub(1).filter(|left| *left >= 0)?;
    for row in pool {
        if left < row.weight {
            return Some(row);
        }
        left = left.checked_sub(row.weight)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: ERuinType, weight: i32) -> RuneBonusRow {
        RuneBonusRow {
            kind,
            minimum: 1,
            maximum: 3,
            weight,
            flag: ERuinFlagType::None,
            limited: ERuinLimitedSlotType::None,
            lifetime_minutes: 0,
        }
    }

    /// The text of each item (`content.item`, 508150101 to 508163000) and `getRuneSuccessRate`.
    #[test]
    fn every_stone_has_its_effect() {
        use RuneSocketKind::{Permanent, Shoulder, Temporary};
        use RuneStoneUse as Use;
        let expected = [
            (508_150_101, Use::WritePermanent(RuneTier::Common), 60),
            (508_150_102, Use::WritePermanent(RuneTier::Rare), 70),
            (508_150_103, Use::WritePermanent(RuneTier::Epic), 80),
            (508_150_104, Use::WritePermanent(RuneTier::Unique), 90),
            (508_150_105, Use::Clear(Permanent), 100),
            (508_150_106, Use::Unlock(Permanent), 100),
            (508_150_107, Use::Open(Permanent), 100),
            (508_150_111, Use::Clear(Temporary), 100),
            (508_150_112, Use::Unlock(Temporary), 100),
            (508_150_113, Use::WriteTemporary(RuneTier::Common), 60),
            (508_150_114, Use::WriteTemporary(RuneTier::Rare), 70),
            (508_150_115, Use::WriteTemporary(RuneTier::Epic), 80),
            (508_150_116, Use::WriteTemporary(RuneTier::Unique), 90),
            (508_150_117, Use::WriteTemporary(RuneTier::Legendary), 90),
            (508_150_118, Use::WriteTemporary(RuneTier::Mythic), 90),
            (508_150_119, Use::Open(Temporary), 100),
            (508_160_000, Use::Clear(Shoulder), 100),
            (508_161_000, Use::WriteShoulder, 100),
            (508_162_000, Use::Unlock(Shoulder), 100),
            (508_163_000, Use::RenewShoulder, 100),
        ];
        for (item, usage, percent) in expected {
            let found = rune_stone(ItemId(item)).unwrap();
            assert_eq!(
                (found.usage, found.success_percent),
                (usage, percent),
                "{item}"
            );
        }
        assert_eq!(RUNE_STONES.len(), expected.len(), "vacuum guard");
        // The client's rate table names 508150108 and 508150109, which are no items of the build.
        for other in [
            508_150_100,
            508_150_108,
            508_150_109,
            508_150_110,
            508_150_120,
            0,
        ] {
            assert_eq!(rune_stone(ItemId(other)), None, "{other}");
        }
    }

    /// The twelve cells of `getRuneCostByItemTable`, each for both classes of its tier.
    #[test]
    fn the_fee_follows_class_and_stone() {
        let open = RuneStoneUse::Open(RuneSocketKind::Permanent);
        let mut cells = 0;
        for (classes, other_fee, open_fee) in [
            (&[1][..], 1_000_000, 10_000_000),
            (&[2][..], 2_000_000, 25_000_000),
            (&[3, 5][..], 5_000_000, 50_000_000),
            (&[33, 35][..], 7_000_000, 100_000_000),
            (&[36, 38][..], 10_000_000, 200_000_000),
            (&[39, 41][..], 12_000_000, 400_000_000),
        ] {
            for class in classes {
                let tier = RuneTier::of_quality(*class).unwrap();
                assert_eq!(rune_fee(tier, open), Gold(open_fee), "{class}");
                for stone in RUNE_STONES {
                    let opens = matches!(stone.usage, RuneStoneUse::Open(_));
                    let fee = if opens { open_fee } else { other_fee };
                    assert_eq!(rune_fee(tier, stone.usage), Gold(fee), "{class} {stone:?}");
                }
            }
            cells += 2;
        }
        assert_eq!(cells, 12);
        for class in [-1, 0, 4, 34, 37, 40, 42, 100, 256] {
            assert_eq!(RuneTier::of_quality(class), None, "{class} has no fee");
        }
    }

    #[test]
    fn a_temporary_socket_needs_its_step() {
        for (class, step) in [
            (1, None),
            (2, None),
            (3, Some(9)),
            (5, Some(9)),
            (33, Some(8)),
            (35, Some(8)),
            (36, Some(8)),
            (38, Some(8)),
            (39, Some(8)),
            (41, Some(8)),
            (34, None),
            (42, None),
        ] {
            assert_eq!(temporary_socket_step(class), step, "{class}");
        }
    }

    /// 508150115 with the duration 3001 and 508150116 with 42001, as the monster pools give them.
    #[test]
    fn an_arcstone_names_its_row_by_its_duration() {
        assert_eq!(timed_rune_key(RuneTier::Epic, 3_001), Some(3_003_001));
        assert_eq!(timed_rune_key(RuneTier::Unique, 42_001), Some(33_042_001));
        assert_eq!(timed_rune_key(RuneTier::Mythic, 999_999), Some(39_999_999));
        for outside in [i32::MIN, -1, 0, 1_000_000, i32::MAX] {
            assert_eq!(timed_rune_key(RuneTier::Epic, outside), None, "{outside}");
        }
    }

    /// The weights of a stone need not add up to a round number: every weight is a share of the sum, the
    /// first draw belongs to the first row and the last draw to the last one.
    #[test]
    fn weights_below_ten_thousand_are_relative() {
        let pool = [
            row(ERuinType::Acbonus, 800),
            row(ERuinType::Hpbonus, 900),
            row(ERuinType::Strstat, 700),
        ];
        let sum = weight_sum(&pool).unwrap();
        assert_eq!(sum, 2_400);
        let mut hits = [0; 3];
        for drawn in 1..=sum {
            let found = row_of_draw(&pool, drawn).unwrap();
            hits[pool.iter().position(|r| r == found).unwrap()] += 1;
        }
        assert_eq!(hits, [800, 900, 700]);
        assert_eq!(row_of_draw(&pool, 800).unwrap().kind, ERuinType::Acbonus);
        assert_eq!(row_of_draw(&pool, 801).unwrap().kind, ERuinType::Hpbonus);
        for outside in [i32::MIN, 0, sum + 1] {
            assert_eq!(row_of_draw(&pool, outside), None);
        }
        assert_eq!(row_of_draw(&[], 1), None);
    }

    #[test]
    fn removed_bonuses_never_come() {
        let excluded = [ERuinType::Maxweightbonus, ERuinType::Mpbonus];
        let rows = |table| {
            [
                ERuinType::Maxweightbonus,
                ERuinType::Mpbonus,
                ERuinType::Mpstat,
            ]
            .map(|kind| (table, 508_150_103, row(kind, 750)))
        };
        let tables = [
            RuneBonusTable::Helmet,
            RuneBonusTable::Shoulder1,
            RuneBonusTable::OneHandTimed,
        ];
        let table = RuneTable::new(tables.into_iter().flat_map(rows), &excluded).unwrap();
        let kinds = |of| -> Vec<ERuinType> {
            let pool = table.pool(of, 508_150_103);
            pool.iter().map(|row| row.kind).collect()
        };
        assert_eq!(kinds(RuneBonusTable::Helmet), [ERuinType::Mpstat]);
        // The other pools are newer than the patch and are used as they are.
        assert_eq!(kinds(RuneBonusTable::Shoulder1).len(), 3);
        assert_eq!(kinds(RuneBonusTable::OneHandTimed).len(), 3);
        assert_eq!(table.len(), 7);
        assert!(table.pool(RuneBonusTable::Helmet, 508_150_102).is_empty());
    }

    #[test]
    fn a_bonus_without_a_weight_is_left_out_and_a_bad_row_is_refused() {
        let good = row(ERuinType::Hpbonus, 5);
        let load = |row| RuneTable::new([(RuneBonusTable::Boot, 1, row)], &[]);
        assert_eq!(load(good).unwrap().len(), 1);
        assert!(load(RuneBonusRow { weight: 0, ..good }).unwrap().is_empty());
        for bad in [
            RuneBonusRow { maximum: 0, ..good },
            RuneBonusRow { weight: -1, ..good },
            RuneBonusRow {
                lifetime_minutes: -1,
                ..good
            },
        ] {
            assert!(load(bad).is_err(), "{bad:?}");
        }
        let heavy = RuneBonusRow {
            weight: i32::MAX,
            ..good
        };
        let twice = [heavy, good].map(|row| (RuneBonusTable::Boot, 1, row));
        assert!(RuneTable::new(twice, &[]).is_err(), "the sum passes an i32");
    }

    /// P9-139: every place has its table of timed runes; only weapons and shields get a temporary socket.
    #[test]
    fn every_place_has_its_timed_table() {
        use RuneBonusTable as T;
        let expected = [
            (T::Boot, Some(T::BootTimed), false),
            (T::Glove, Some(T::GloveTimed), false),
            (T::Helmet, Some(T::HelmetTimed), false),
            (T::Pad, Some(T::PadTimed), false),
            (T::Pauldron, Some(T::PauldronTimed), false),
            (T::OneHand, Some(T::OneHandTimed), true),
            (T::TwoHand, Some(T::TwoHandTimed), true),
            (T::Shield, Some(T::ShieldTimed), true),
        ];
        for (table, timed, socket) in expected {
            assert_eq!(
                (table.timed(), table.has_temporary_socket()),
                (timed, socket),
                "{table:?}"
            );
            let timed = timed.unwrap();
            assert_eq!((timed.timed(), timed.has_temporary_socket()), (None, false));
            assert!(timed.name().ends_with("_Expirated"), "{timed:?}");
            assert_eq!(timed.name(), format!("{}_Expirated", table.name()));
        }
        let with_timed = T::ALL.iter().filter(|t| t.timed().is_some()).count();
        assert_eq!(with_timed, expected.len(), "vacuum guard");
        for shoulder in T::SHOULDER {
            assert_eq!(shoulder.timed(), None);
        }
    }

    /// The record of an ended timed rune: its bonus type, its value within the range, in its own table.
    #[test]
    fn a_record_is_found_by_bonus_and_value_in_its_table() {
        let timed = |kind, value| RuneBonusRow {
            minimum: value,
            maximum: value + 1,
            flag: ERuinFlagType::Expirated,
            lifetime_minutes: 43_200,
            ..row(kind, 5_000)
        };
        let rows = [
            (
                RuneBonusTable::OneHandTimed,
                3_003_001,
                timed(ERuinType::Hpbonus, 20),
            ),
            (
                RuneBonusTable::OneHandTimed,
                3_003_002,
                timed(ERuinType::Hpbonus, 40),
            ),
            (
                RuneBonusTable::ShieldTimed,
                3_009_001,
                timed(ERuinType::Mpbonus, 7),
            ),
        ];
        let table = RuneTable::new(rows, &[]).unwrap();
        let has = |of, kind, value| table.has_record(of, kind, value);
        assert!(has(RuneBonusTable::OneHandTimed, ERuinType::Hpbonus, 20));
        assert!(has(RuneBonusTable::OneHandTimed, ERuinType::Hpbonus, 21));
        assert!(has(RuneBonusTable::OneHandTimed, ERuinType::Hpbonus, 40));
        assert!(has(RuneBonusTable::ShieldTimed, ERuinType::Mpbonus, 8));
        for (of, kind, value) in [
            (RuneBonusTable::OneHandTimed, ERuinType::Hpbonus, 19),
            (RuneBonusTable::OneHandTimed, ERuinType::Hpbonus, 22),
            (RuneBonusTable::OneHandTimed, ERuinType::Mpbonus, 7),
            (RuneBonusTable::TwoHandTimed, ERuinType::Hpbonus, 20),
            (RuneBonusTable::BootTimed, ERuinType::Hpbonus, 20),
            (RuneBonusTable::OneHand, ERuinType::Hpbonus, 20),
        ] {
            assert!(!has(of, kind, value), "{of:?} {kind:?} {value}");
        }
    }

    #[test]
    fn every_table_is_found_by_its_name_and_the_unused_ones_are_not() {
        for table in RuneBonusTable::ALL {
            assert_eq!(RuneBonusTable::of_name(table.name()), Some(table));
        }
        for unused in [
            "DT_DefaultRuneValue",
            "DT_DefaultRuneValue_Expirated",
            "DT_JewelryRingRuneValue",
            "DT_ReforgableRune",
            "DT_Tools_Gathering",
            "",
        ] {
            assert_eq!(RuneBonusTable::of_name(unused), None, "{unused}");
        }
    }
}
