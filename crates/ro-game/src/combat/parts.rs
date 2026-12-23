//! The parts of [`super::stats::CombatFields`] (plan Phase 3 Task 24; `fad` §0.2, §0.3, §1.8, §3;
//! `fsd` §2, §4.3): the class category, the base stats, the weapon-kind block, the bonus arrays by
//! type, the external title bonuses and the worn equipment as the damage bodies read them.

use ro_content::ItemDef;

/// `PlayerClass % 100` → class category, the byte table at `0x149E9AE27` (`fad` §0.2, `fsd` §1):
/// `[0, 1, 2, 3, 4, 1, 1, 2, 2, 3, 3, 4, 4, 0, 0, 0]`, repeated for 16 … 31.
const CLASS_CATEGORY: [u8; 16] = [0, 1, 2, 3, 4, 1, 1, 2, 2, 3, 3, 4, 4, 0, 0, 0];
/// The table covers `classId % 100` below this; every playable class (101 … 112, 201 … 212) lies
/// inside.
const CLASS_CATEGORY_SPAN: u8 = 32;
/// `% 100` of the class byte.
const CLASS_TYPE_DIVISOR: u8 = 100;

/// Equipment slot of the right-hand weapon (`EquipmentType::WeaponRight`).
pub const SLOT_WEAPON_RIGHT: u16 = 6;
/// Equipment slot of the left-hand weapon (`EquipmentType::WeaponLeft`).
pub const SLOT_WEAPON_LEFT: u16 = 8;
/// Equipment slot `FootBangle` (`EquipmentType` 34): the third slot `GetMagicDamage` reads.
pub const SLOT_FOOT_BANGLE: u16 = 34;
/// Equipment slot `CospFairy` (`EquipmentType` 21): the fourth slot `GetMagicDamage` reads.
pub const SLOT_FAIRY: u16 = 21;

/// The class category of a class byte (`fad` §0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClassCategory {
    /// 0: no playable class.
    Other,
    /// 1: the warrior line.
    Warrior,
    /// 2: the rogue line.
    Rogue,
    /// 3: the mage line.
    Mage,
    /// 4: the priest line.
    Priest,
}

impl ClassCategory {
    /// The category of `class_id` (the `PlayerClass` byte).
    pub fn of(class_id: u8) -> Self {
        let class_type = class_id % CLASS_TYPE_DIVISOR;
        if class_type >= CLASS_CATEGORY_SPAN {
            return Self::Other;
        }
        let index = usize::from(class_type) % CLASS_CATEGORY.len();
        match CLASS_CATEGORY.get(index).copied().unwrap_or(0) {
            1 => Self::Warrior,
            2 => Self::Rogue,
            3 => Self::Mage,
            4 => Self::Priest,
            _ => Self::Other,
        }
    }

    /// The table value: 0 … 4.
    pub fn number(self) -> u8 {
        match self {
            Self::Other => 0,
            Self::Warrior => 1,
            Self::Rogue => 2,
            Self::Mage => 3,
            Self::Priest => 4,
        }
    }

    /// `baseClassIndex` (`0x1457C6940`): `cat − 1` for 1 … 4, `4` for 0.
    pub fn base_class_index(self) -> u8 {
        match self {
            Self::Other => 4,
            other => other.number().saturating_sub(1),
        }
    }
}

/// The five base stats (`m_bStrStats` … `m_bChaStats`, `+0x12CC`): the first number of each pair of
/// s2c 0x13/0x02.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BaseStats {
    /// `m_bStrStats`.
    pub strength: u8,
    /// `m_bStaStats`.
    pub stamina: u8,
    /// `m_bDexStats`.
    pub dexterity: u8,
    /// `m_bIntStats`.
    pub intelligence: u8,
    /// `m_bChaStats`.
    pub charisma: u8,
}

/// The seven weapon kinds of the 3 × 7 block (`fad` §3, `column(k)`), in field order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponColumn {
    /// `m_sDaggerR`: `Kind / 10` = 1.
    Dagger,
    /// `m_sSwordR`: 2.
    Sword,
    /// `m_sAxeR`: 3.
    Axe,
    /// `m_sMaceR`: 4 and 18.
    Mace,
    /// `m_sSpearR`: 5.
    Spear,
    /// `m_sBowR`: 7 and 8.
    Bow,
    /// `m_sJamadarR`: 14.
    Jamadar,
}

impl WeaponColumn {
    /// The column of a weapon kind `Kind / 10`; `None` for a shield (6), 10, a staff (11) and the
    /// rest (`fad` §3).
    pub fn of_kind_group(group: u8) -> Option<Self> {
        match group {
            1 => Some(Self::Dagger),
            2 => Some(Self::Sword),
            3 => Some(Self::Axe),
            4 | 18 => Some(Self::Mace),
            5 => Some(Self::Spear),
            7 | 8 => Some(Self::Bow),
            14 => Some(Self::Jamadar),
            _ => None,
        }
    }

    /// The index in a row of the block.
    pub fn index(self) -> usize {
        match self {
            Self::Dagger => 0,
            Self::Sword => 1,
            Self::Axe => 2,
            Self::Mace => 3,
            Self::Spear => 4,
            Self::Bow => 5,
            Self::Jamadar => 6,
        }
    }
}

/// The 3 × 7 weapon-kind block (`+0x1330`): row 0 the items (`m_sDaggerR` …), row 1 the skills
/// (`m_sSkillDaggerR` …), row 2 the secondary skills (`m_sSecondarySkillDaggerR` …).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponDefence {
    /// The three rows, each in [`WeaponColumn`] order.
    pub rows: [[i32; 7]; 3],
}

impl WeaponDefence {
    /// The value of `row` (0 … 2) in `column`; 0 outside the block.
    pub fn get(&self, row: usize, column: WeaponColumn) -> i32 {
        self.rows
            .get(row)
            .and_then(|r| r.get(column.index()))
            .copied()
            .unwrap_or(0)
    }
}

/// A 255-byte bonus array indexed by a type `t` (`fad` §0.3 second table): the attack bonus percent
/// by target type at `+0x29B2 + t` and the defence bonus percent by attacker type at `+0x2AB1 + t`.
/// Written by the recalc from the worn runes and set rows ([`crate::player::stats::GearBonuses`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeBonus(pub [u8; 256]);

impl Default for TypeBonus {
    fn default() -> Self {
        Self([0; 256])
    }
}

impl TypeBonus {
    /// Adds `value` to the byte of type `t`, as the client does: the byte wraps.
    pub(crate) fn add(&mut self, t: u8, value: u8) {
        self.set(t, self.get(t).wrapping_add(value));
    }

    /// Writes the byte of type `t`.
    pub(crate) fn set(&mut self, t: u8, value: u8) {
        if let Some(byte) = self.0.get_mut(usize::from(t)) {
            *byte = value;
        }
    }

    /// The byte of type `t`.
    pub fn get(&self, t: u8) -> u8 {
        self.0.get(usize::from(t)).copied().unwrap_or(0)
    }
}

/// One `ExtraBonusInfo` of the external title bonuses (`fad` §1.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtraBonus {
    /// `Value`.
    pub value: i32,
    /// `IsPercent`.
    pub is_percent: bool,
}

/// The external title bonuses that `ext(kind, value)` sums (`fad` §1.8, `0x1457C84D0`): one entry
/// per source and `EExternalBonusTypes` kind. Phase 3 has no title, king, ranking or nation bonus
/// (Phase 7), so every unit's list is empty and `ext` is 0.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExternalBonuses {
    /// `(kind, bonus)` of every source.
    pub entries: Vec<(u8, ExtraBonus)>,
}

impl ExternalBonuses {
    /// `ext(kind, value)`: the percent entries add `idiv(Value × value, 100)`, the flat ones the
    /// magnitude of `Value`.
    pub fn ext(&self, kind: u8, value: i32) -> i32 {
        self.entries
            .iter()
            .filter(|(k, _)| *k == kind)
            .fold(0_i32, |sum, (_, bonus)| {
                let add = if bonus.is_percent {
                    super::arith::percent_of(bonus.value, value)
                } else {
                    bonus.value.saturating_abs()
                };
                sum.saturating_add(add)
            })
    }
}

/// The content row of a worn item as the bodies read it (`ITEMTABLE` of `ItemArrayTableEquipment`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WornRow {
    /// `Num`: the item number (0 = a zeroed row).
    pub num: i32,
    /// `Kind` (u8 at `+0x34`).
    pub kind: u8,
    /// `Damage`.
    pub damage: i32,
    /// `Delay`, hundredths of a second (`fad` §6).
    pub delay: i32,
    /// `Range`, metres in the client's gate (`fsd` §9).
    pub range: i32,
    /// `Duration`: the maximum durability.
    pub duration: i32,
    /// The nine bonus amounts of the slot (`+0x2DE8 + slot × 0x12`, `fsd` §4.3), kind `k` = 1 … 8:
    /// fire, ice, lightning, poison, HP drain, mana damage, mana drain, mirror: the item's
    /// column of that kind (the writer `0x1457BF640` stores the byte; O-1 closed, Phase 4 Task 12).
    /// Index 0 holds nothing.
    pub bonus: [i16; 9],
}

impl WornRow {
    /// The row of `def`.
    pub fn of(def: &ItemDef) -> Self {
        let byte = |v: i32| i16::try_from(v).unwrap_or(0);
        let e = &def.elemental;
        Self {
            num: def.item.item_id.0,
            kind: u8::try_from(def.item.kind).unwrap_or(0),
            damage: def.damage,
            delay: def.attack_delay,
            range: def.range,
            duration: def.item.duration,
            bonus: [
                0,
                byte(e.fire_damage),
                byte(e.ice_damage),
                byte(e.lightning_damage),
                byte(e.poison_damage),
                byte(e.health_drain),
                byte(e.mana_damage),
                byte(e.mana_drain),
                byte(e.mirror_damage),
            ],
        }
    }

    /// `Kind / 10` (u8 division).
    pub fn kind_group(&self) -> u8 {
        self.kind / 10
    }

    /// Whether the row is a shield (`Kind / 10 == 6`, `EItemClass` 60).
    pub fn is_shield(&self) -> bool {
        self.kind_group() == SHIELD_GROUP
    }
}

/// `Kind / 10` of a shield.
const SHIELD_GROUP: u8 = 6;

/// The drain chances of one equipment slot (`EquipmentSlotDataExArray`, `InventorySlotDataEx`
/// `+0x00`, `+0x04`, `+0x08`): out of 10000. The recalc sets 10000 for every slot
/// and the worn item's own set row overwrites them (`0x1457BF640`, `0x14577A550`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrainChances {
    /// `HPLeechSuccessRate`.
    pub hp_leech: i32,
    /// `MPLeechSuccessRate`.
    pub mp_leech: i32,
    /// `MPBurnSuccessRate`.
    pub mp_burn: i32,
}

/// One equipment slot as the bodies read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WornItem {
    /// `EquipmentArray[slot].ItemNum` (0 = empty).
    pub item_num: i32,
    /// `EquipmentArray[slot].Duration`: the durability left.
    pub duration: i32,
    /// `ItemArrayTableEquipment[slot]`: the content row (a zeroed row for an empty slot).
    pub row: WornRow,
    /// `EquipmentSlotDataExArray[slot]`.
    pub drains: DrainChances,
}

impl WornItem {
    /// An item of `def` with `duration` left.
    pub fn of(def: &ItemDef, duration: i32) -> Self {
        Self {
            item_num: def.item.item_id.0,
            duration,
            row: WornRow::of(def),
            drains: DrainChances::default(),
        }
    }

    /// Whether the slot holds an item with durability left (`ItemNum != 0 and Duration != 0`).
    pub fn is_usable(&self) -> bool {
        self.item_num != 0 && self.duration != 0
    }
}

/// The four equipment slots the damage bodies read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Equipment {
    /// Slot 6, `WeaponRight`.
    pub right: WornItem,
    /// Slot 8, `WeaponLeft`.
    pub left: WornItem,
    /// Slot 34, `FootBangle`.
    pub foot_bangle: WornItem,
    /// Slot 21, `CospFairy`.
    pub fairy: WornItem,
}

impl Equipment {
    /// The slots in `GetMagicDamage`'s order: 6, 8, 34, 21 (`fsd` §4.3).
    pub fn magic_order(&self) -> [&WornItem; 4] {
        [&self.right, &self.left, &self.foot_bangle, &self.fairy]
    }
}
