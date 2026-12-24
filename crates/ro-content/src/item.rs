//! Items (`content.item`, `content.item_base`; `docs/data/tables/item.md`).
//!
//! [`Item`] holds the columns character creation and the character list use; [`ItemDef`] adds the
//! columns the combat, equipment, shop and loot code needs. A column whose meaning is not resolved is
//! not loaded (R-PROTO-1): `selling_group`, `item_type` and `drop_rate` of `content.item` and the
//! base's `race` and `slot` stay in the database, and `effect1` is read for one use alone, to tell two
//! items of one name apart ([`crate::upgrade`]). The stat recalc (`fad`
//! §1.2, Phase 3 Task 22) resolved `hit_rate`, `evasion_rate`, the seven `…_defense` columns and the
//! three requirement columns `required_maximum_level`, `required_rank`, `required_title`. A column
//! whose unit is open (`duration`, `delay`, `range`) keeps its raw value, and no formula may use it
//! before the unit is resolved; the client's own bodies resolved two of them (Phase 3 Task 24):
//! `delay` is in hundredths of a second (the swing interval, `formulas-attack-defence.md` §6) and
//! `range` acts as metres in the client's reach gate (`formulas-skill-damage.md` §9). The eight
//! elemental and drain bytes ([`ElementalDamage`]) are what `GetMagicDamage` reads
//! (`formulas-skill-damage.md` §4). `effect2` is
//! loaded for the one use that is resolved, the gear score ([`ItemGear::score_bonus`]). The
//! maximum stack size is not a column of any table (item.md question 5, R3-01): it is not part of
//! [`ItemDef`] until the client constant is found.

use std::collections::BTreeMap;

use ro_util::{Gold, ItemId};

/// The value of `content.item.sell_price` that makes an NPC buy the item back at its full
/// `buy_price` (client `GetShopGold`, economy-client-evidence.md E-6; npc_shop_item.md 2c).
pub const SELL_AT_FULL_PRICE: i64 = 1;

/// `content.item.countable` of an item that stacks (item.md).
pub const COUNTABLE_STACK: i32 = 1;

/// `content.item.countable` of a currency or point pseudo item (item.md: Coin, EXP, Battle Point,
/// Action Point and eight more, the 12 rows 900000000 ..= 900013000). Such a row names a value of
/// the character in reward, requirement and drop lists (`awake_level_required_item` asks for
/// 50,000,000 of Coin, far above any stack); it is never held in a slot
/// ([`ItemDef::is_pseudo`]).
pub const COUNTABLE_PSEUDO: i32 = 2;

/// `required_maximum_level` of an item built from the character-list columns alone
/// ([`ItemDef::from_item`]): the highest level the client's level byte holds, so the usable test
/// sets no upper bound. Every loaded row has its own value (40..=100, item.md).
pub const NO_MAXIMUM_LEVEL: i32 = 255;

/// The size of an item base's number range: `item_base_id = item_id / 1000 * 1000` (item.md 4,
/// client function 0x1455DB440).
const BASE_RANGE: i32 = 1000;

/// The columns of `content.item` that character creation and the character list use (item.md).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The item id (table key).
    pub item_id: ItemId,
    /// Number of the `ITEMEXT_n` table the row came from.
    pub extension_number: i32,
    /// Item name with the upgrade level, e.g. "Basic Knife (+1)".
    pub name: String,
    /// Item kind (`EItemClass` where the value exists there; no enum bound, item.md).
    pub kind: i32,
    /// Equip position code; not `EquipmentType` (item.md section 4, observed).
    pub slot: i32,
    /// 0 = any race; 10..26 = `ClassRace` value + 10 (observed).
    pub race_code: i32,
    /// 0 = any class; other values are `ClassType`.
    pub class_code: i32,
    /// Minimum character level.
    pub required_level: i32,
    /// Carried weight, the scale of the 0x12 weight packet.
    pub weight: i32,
    /// Physical defense (Rise `Ac`).
    pub defense: i32,
    /// Strength bonus.
    pub strength_bonus: i32,
    /// Stamina bonus.
    pub stamina_bonus: i32,
    /// Dexterity bonus.
    pub dexterity_bonus: i32,
    /// Intelligence bonus.
    pub intelligence_bonus: i32,
    /// Charisma bonus.
    pub charisma_bonus: i32,
    /// Maximum HP bonus.
    pub maximum_health_bonus: i32,
    /// Maximum MP bonus.
    pub maximum_mana_bonus: i32,
    /// Maximum of `game.item_instance.duration`: durability, uses or hours, by item kind (unit
    /// unresolved, item.md).
    pub duration: i32,
    /// 0 = single item, 1 = stackable, 2 = currency or point pseudo item (item.md).
    pub countable: i32,
}

/// `content.item_base` row: the entry point of the client's item lookup (item_base.md). Only the key
/// and the ext table number are loaded; the concrete row decides every other value (item_base.md
/// decision 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemBase {
    /// `item_base_id` (Rise `Num`): a multiple of 1000 for every base the client can look up.
    pub item_base_id: ItemId,
    /// `extension_number` (Rise `Ext`): the `ITEMEXT_n` table that holds this base's items.
    pub extension_number: i32,
}

/// One `content.item` row with the columns whose meaning is resolved: [`Item`] plus what the
/// combat, equipment, shop and loot code reads.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemDef {
    /// The columns of the character list.
    pub item: Item,
    /// `buy_price`: coins an NPC charges per piece (verified; item.md).
    pub buy_price: Gold,
    /// `sell_price` = 1 ([`SELL_AT_FULL_PRICE`]): an NPC pays the full `buy_price` back. Every other
    /// value (0, 2) sells by the normal formula: the client's `GetShopGold` tests only for 1 when it
    /// sells (E-6, verified); 2 matters only for the repair cost (free repair), which is not loaded.
    pub sells_at_full_price: bool,
    /// `damage` (Rise `Damage`): attack power of a weapon.
    pub damage: i32,
    /// `delay` (Rise `Delay`): the weapon's swing delay in hundredths of a second (the client's
    /// `GetRAttackInterval`, `formulas-attack-defence.md` §6; item.md question 3).
    pub attack_delay: i32,
    /// `range` (Rise `Range`): the weapon's reach, added as metres by the client's
    /// `isInAttackRange` (`formulas-skill-damage.md` §9; item.md question 3).
    pub range: i32,
    /// `required_strength` (Rise `ReqStr`).
    pub required_strength: i32,
    /// `required_stamina` (Rise `ReqSta`).
    pub required_stamina: i32,
    /// `required_dexterity` (Rise `ReqDex`).
    pub required_dexterity: i32,
    /// `required_intelligence` (Rise `ReqIntel`).
    pub required_intelligence: i32,
    /// `required_charisma` (Rise `ReqCha`).
    pub required_charisma: i32,
    /// `fire_resistance` (Rise `FireR`).
    pub fire_resistance: i32,
    /// `cold_resistance` (Rise `ColdR`, ice).
    pub cold_resistance: i32,
    /// `lightning_resistance` (Rise `LightningR`).
    pub lightning_resistance: i32,
    /// `magic_resistance` (Rise `MagicR`).
    pub magic_resistance: i32,
    /// `poison_resistance` (Rise `PoisonR`).
    pub poison_resistance: i32,
    /// `curse_resistance` (Rise `CurseR`); the recalc adds it to the disease resistance
    /// (`m_sDiseaseR`, `fad` §1.2).
    pub curse_resistance: i32,
    /// `hit_rate` (Rise `Hitrate`): added to the item hit rate `m_sItemHitrate`, which starts at
    /// 100 (`fad` §1.2, §1.7).
    pub hit_rate: i32,
    /// `evasion_rate` (Rise `Evasionrate`): added to `m_sItemEvasionrate`, which starts at 100
    /// (`fad` §1.2, §1.7).
    pub evasion_rate: i32,
    /// The defence against each weapon kind (Rise `DaggerAc` … `JamadarAC`): row 0 of the weapon-kind
    /// block (`m_sDaggerR` … `m_sJamadarR`, `fad` §1.2).
    pub weapon_defense: WeaponDefense,
    /// `required_maximum_level` (Rise `ReqLevelMax`): the highest level that uses the item (the
    /// usable test `0x14579EDD0`, `fad` §1.2).
    pub required_maximum_level: i32,
    /// `required_rank` (Rise `ReqRank`): the lowest rank that uses the item (`fad` §1.2).
    pub required_rank: i32,
    /// `required_title` (Rise `ReqTitle`): the lowest title that uses the item (`fad` §1.2).
    pub required_title: i32,
    /// The eight elemental and drain bytes (Phase 3 Task 24).
    pub elemental: ElementalDamage,
    /// What the item's sets, its runes and the gear score read (Phase 4 Task 12).
    pub gear: ItemGear,
    /// `effect1` (Rise `Effect1`) of a mount, pet or emote item (`Kind` 222, 221, 223; [`summons`]):
    /// its summon skill, a `MAGIC_TYPE18` row of action 2 or 3 for every one of the 150 mount and pet
    /// rows of build 2026-12-04 (Phase 4 Task 13, `docs/data/tables/mount.md` decision 2), of action 4
    /// for the 100 emote rows of build 2026-12-17. 0 for every other item, whose `effect1` has no
    /// resolved meaning (item.md).
    pub effect_magic: i32,
}

/// The columns of an item that the client's item sums (`0x1457BF640`) read for its sets and the gear
/// score (`docs/phase-4/re-sets-runes.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemGear {
    /// `item_class` (Rise `ItemClass`, `EItemClassQuality`): the quality; it selects the score of the
    /// item's runes and how the upgrade level is read.
    pub quality: i32,
    /// `set_number` (Rise `ItemSetID`, a byte): the item's set, 0 = none.
    pub set_number: u8,
    /// `set_extra_number` (Rise `ItemSetExtraID`, a byte): the item's extra set, 0 = none.
    pub set_extra_number: u8,
    /// `gear_score_warrior`, `gear_score_rogue`, `gear_score_mage`, `gear_score_priest` (Rise
    /// `GearScoreWarrior` …).
    pub scores: [i32; 4],
    /// `effect2` (Rise `Effect2`) as the item sums read it: a score added for every class while it is
    /// at most 9999 (a higher value is an item id of a costume row; a negative one lowers the score).
    pub score_bonus: i32,
}

/// The seven weapon-kind defence columns of an item (`content.item.*_defense`, Rise `DaggerAc`,
/// `SwordAc`, `MaceAc`, `AxeAc`, `SpearAc`, `BowAc`, `JamadarAC`; `fad` §1.2: row 0 of the weapon-kind
/// block, what `GetACDamage` subtracts by the attacker's weapon kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponDefense {
    /// `dagger_defense` (Rise `DaggerAc`).
    pub dagger: i32,
    /// `sword_defense` (Rise `SwordAc`).
    pub sword: i32,
    /// `mace_defense` (Rise `MaceAc`).
    pub mace: i32,
    /// `axe_defense` (Rise `AxeAc`).
    pub axe: i32,
    /// `spear_defense` (Rise `SpearAc`).
    pub spear: i32,
    /// `bow_defense` (Rise `BowAc`).
    pub bow: i32,
    /// `jamadar_defense` (Rise `JamadarAC`).
    pub jamadar: i32,
}

/// The elemental damage and drain columns of an item (`content.item.fire_damage` …
/// `mirror_damage`, Rise `FireDamage`, `IceDamage`, `LightningDamage`, `PoisonDamage`, `HPDrain`,
/// `MPDamage`, `MPDrain`, `MirrorDamage`: the `ITEMTABLE` bytes `+0x9C` … `+0xA3`). `GetMagicDamage`
/// reads them per worn slot as the bonus kinds 1 … 8 (`formulas-skill-damage.md` §4.3); that the
/// amount it reads equals the byte is the registered O-1 guess (§4.7, §12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElementalDamage {
    /// `fire_damage` (Rise `FireDamage`): kind 1.
    pub fire_damage: i32,
    /// `ice_damage` (Rise `IceDamage`): kind 2.
    pub ice_damage: i32,
    /// `lightning_damage` (Rise `LightningDamage`): kind 3.
    pub lightning_damage: i32,
    /// `poison_damage` (Rise `PoisonDamage`): kind 4.
    pub poison_damage: i32,
    /// `health_drain` (Rise `HPDrain`): kind 5, a percent of the hit leeched as HP.
    pub health_drain: i32,
    /// `mana_damage` (Rise `MPDamage`): kind 6, a percent of the hit burned from the target's MP.
    pub mana_damage: i32,
    /// `mana_drain` (Rise `MPDrain`): kind 7, a percent of the hit leeched as MP.
    pub mana_drain: i32,
    /// `mirror_damage` (Rise `MirrorDamage`): kind 8, a percent of the hit reflected.
    pub mirror_damage: i32,
}

/// Whether an item of `Kind` `kind` makes an entry of the "Pets & Mounts" window: a mount, a pet or
/// an emote (`udp.animal.mount_item_kind`, `udp.animal.pet_item_kind`, `udp.animal.other_item_kind`):
/// the kinds whose `effect1` is loaded. The emotes were missing (play test 2026-12-23: every emote's
/// registration was refused as "no mount or pet"); all 100 `Kind` 223 rows of build 2026-12-17 name a
/// `MAGIC_TYPE18` row of action 4 in `Effect1`.
pub fn summons(kind: i32) -> bool {
    [
        ro_protocol::facts::UDP_ANIMAL_MOUNT_ITEM_KIND,
        ro_protocol::facts::UDP_ANIMAL_PET_ITEM_KIND,
        ro_protocol::facts::UDP_ANIMAL_OTHER_ITEM_KIND,
    ]
    .contains(&i64::from(kind))
}

impl ItemDef {
    /// An item with the character-list columns of `item` and every other column zero or false, but
    /// `required_maximum_level`, which is [`NO_MAXIMUM_LEVEL`] (no upper level bound).
    pub fn from_item(item: Item) -> Self {
        Self {
            item,
            buy_price: Gold(0),
            sells_at_full_price: false,
            damage: 0,
            attack_delay: 0,
            range: 0,
            required_strength: 0,
            required_stamina: 0,
            required_dexterity: 0,
            required_intelligence: 0,
            required_charisma: 0,
            fire_resistance: 0,
            cold_resistance: 0,
            lightning_resistance: 0,
            magic_resistance: 0,
            poison_resistance: 0,
            curse_resistance: 0,
            hit_rate: 0,
            evasion_rate: 0,
            weapon_defense: WeaponDefense::default(),
            required_maximum_level: NO_MAXIMUM_LEVEL,
            required_rank: 0,
            required_title: 0,
            elemental: ElementalDamage::default(),
            gear: ItemGear::default(),
            effect_magic: 0,
        }
    }
}

impl ItemDef {
    /// Most pieces one slot holds: the client's global stack limit for an item that is countable,
    /// `None` for a single item. The client clamps a merge to `Min(old + new, 9999)` and gates it
    /// by `Countable`; the item table has no per-item maximum (R3-01, catalog fact
    /// `inventory.stack_maximum`, verified).
    pub fn max_stack(&self) -> Option<u32> {
        if self.item.countable == 0 {
            return None;
        }
        u32::try_from(ro_protocol::facts::INVENTORY_STACK_MAXIMUM).ok()
    }
}

impl ItemDef {
    /// Whether pieces of the item share a slot (`countable` = 1).
    pub fn is_stack(&self) -> bool {
        self.item.countable == COUNTABLE_STACK
    }

    /// Whether the row is a currency or point pseudo item (`countable` = 2): a carrier of gold,
    /// experience or points in content lists, never an item in a slot. Decided in Phase 3 Task 15
    /// from the item rows and `awake_level_required_item`; that the official server never puts one
    /// into a slot is registered as guessed (`docs/phase-3/guessed-values.md`).
    pub fn is_pseudo(&self) -> bool {
        self.item.countable == COUNTABLE_PSEUDO
    }

    /// Whether a use of the item comes off its `Duration`, the uses one piece holds (a scroll of 30, a
    /// potion pack of 1000), and not off its pieces: `Kind` 255 (`udp.item.uses_kind`, the official
    /// consume `0x1457AF1B0`). A bag or a premium coupon has the same kind and holds hours; no use names
    /// them.
    pub fn counts_uses(&self) -> bool {
        i64::from(self.item.kind) == ro_protocol::facts::UDP_ITEM_USES_KIND && !self.is_stack()
    }

    /// Most pieces one slot holds of an item that is held in slots: [`Self::max_stack`] for a
    /// stack, `None` for a single item and for a pseudo item.
    pub fn stack_limit(&self) -> Option<u32> {
        if self.is_stack() {
            self.max_stack()
        } else {
            None
        }
    }
}

impl From<Item> for ItemDef {
    fn from(item: Item) -> Self {
        Self::from_item(item)
    }
}

/// Items by id, and the bases the client's lookup goes through.
#[derive(Debug, Default)]
pub struct ItemTable {
    items: BTreeMap<ItemId, ItemDef>,
    bases: BTreeMap<ItemId, ItemBase>,
}

impl ItemTable {
    pub(crate) fn new(items: Vec<ItemDef>, bases: Vec<ItemBase>) -> Self {
        Self {
            items: items.into_iter().map(|i| (i.item.item_id, i)).collect(),
            bases: bases.into_iter().map(|b| (b.item_base_id, b)).collect(),
        }
    }

    /// The `content.item` row of this full item number, if there is one. Every table that names an
    /// item has a foreign key to this row, so this is the existence check (item.md 3).
    pub fn get(&self, item_id: ItemId) -> Option<&ItemDef> {
        self.items.get(&item_id)
    }

    /// The character-list columns of the item with this id, if it exists.
    pub fn item(&self, item_id: ItemId) -> Option<&Item> {
        self.items.get(&item_id).map(|def| &def.item)
    }

    /// The base row of a full item number: `item_id / 1000 * 1000` (item.md 4).
    pub fn base(&self, item_id: ItemId) -> Option<&ItemBase> {
        self.bases.get(&ItemId(base_number(item_id)))
    }

    /// `true` if the client's lookup finds this number: its base exists, and the base names the ext
    /// table that holds the item's row (item.md 4, E-2). The 42 rows for which this is `false` stay
    /// in the table; the server must not create an instance of them (item.md decision 6).
    pub fn is_reachable(&self, item_id: ItemId) -> bool {
        match (self.items.get(&item_id), self.base(item_id)) {
            (Some(item), Some(base)) => item.item.extension_number == base.extension_number,
            _ => false,
        }
    }

    /// Every item, by its number.
    pub fn iter(&self) -> impl Iterator<Item = &ItemDef> {
        self.items.values()
    }

    /// Number of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `true` if no item is loaded.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of item bases.
    pub fn base_count(&self) -> usize {
        self.bases.len()
    }
}

/// `item_id / 1000 * 1000`.
fn base_number(item_id: ItemId) -> i32 {
    item_id.0 / BASE_RANGE * BASE_RANGE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The emote items (`Kind` 223) have their `effect1` loaded like the mounts and pets, so their
    /// registration finds its summon skill (play test 2026-12-23); other kinds do not.
    #[test]
    fn mounts_pets_and_emotes_have_their_summon_loaded() {
        for (kind, loaded) in [
            (222, true),
            (221, true),
            (223, true),
            (97, false),
            (0, false),
        ] {
            assert_eq!(summons(kind), loaded, "kind {kind}");
        }
    }

    fn item(item_id: i32, extension_number: i32) -> ItemDef {
        ItemDef::from_item(Item {
            item_id: ItemId(item_id),
            extension_number,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 0,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 0,
            countable: 0,
        })
    }

    fn base(item_base_id: i32, extension_number: i32) -> ItemBase {
        ItemBase {
            item_base_id: ItemId(item_base_id),
            extension_number,
        }
    }

    #[test]
    fn only_a_countable_item_has_a_stack_maximum_and_it_is_the_catalog_fact() {
        let mut single = item(1, 0);
        single.item.countable = 0;
        assert_eq!(single.max_stack(), None);
        for countable in [1, 2] {
            let mut stack = item(2, 0);
            stack.item.countable = countable;
            assert_eq!(stack.max_stack(), Some(9999), "countable {countable}");
        }
        assert_eq!(ro_protocol::facts::INVENTORY_STACK_MAXIMUM, 9999);
    }

    #[test]
    fn a_number_is_reachable_only_through_a_base_that_names_its_ext_table() {
        let table = ItemTable::new(
            vec![
                item(110_010_041, 0),
                item(136_160_041, 4),
                item(120_110_001, 0),
                item(389_020_000, 22),
            ],
            vec![
                base(110_010_000, 0),
                base(136_160_000, 8),
                base(389_020_000, 22),
            ],
        );
        assert!(table.is_reachable(ItemId(110_010_041)));
        // The base names ext table 8, the row is in table 4.
        assert!(!table.is_reachable(ItemId(136_160_041)));
        // No base at all.
        assert!(!table.is_reachable(ItemId(120_110_001)));
        // The base number is also a full number (index 0).
        assert!(table.is_reachable(ItemId(389_020_000)));
        // No row.
        assert!(!table.is_reachable(ItemId(110_010_042)));
        assert_eq!(
            table.base(ItemId(110_010_041)).map(|b| b.item_base_id),
            Some(ItemId(110_010_000))
        );
        assert!(table.get(ItemId(136_160_041)).is_some());
    }
}
