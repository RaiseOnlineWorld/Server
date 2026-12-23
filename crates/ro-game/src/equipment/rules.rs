//! The equip rules (K103, D-3; plan Phase 3 Task 22; the E2E-A fix round, 2026-12-15): which
//! equipment slot an item takes, whether the character may wear it, and which item of the other hand
//! an equip takes off.
//!
//! **The slot** (`docs/phase-3/task-e2e-a-shop-inventory-equip.md` Q3, Q4 and its live read: the
//! client's `EquipmentArray` holds 40 `InventorySlotInfo`, the index is the `EquipmentType` and the
//! entry's `SlotNumber`) comes from one of three client paths, in this order ([`kind_of`]):
//!
//! - **A crafting or gathering tool** (`MMOUtility.IsCraftingEquipment` `0x145542AD0`, ported by
//!   [`is_crafting_equipment`]: the item's craft-type byte is 150..=157, read as
//!   `content.item.kind`, `EItemClass::ITEM_CLASS_GATHERINGTOOL_*`; the 979 items of these kinds are
//!   exactly the 979 `GATHERING_TOOLS` rows) goes where [`TOOL_PLACES`] sends its kind. Seven kinds have
//!   one of the `CRAFTITEM_*` slots 24..=30 each, whatever their slot code (113..=119): proven by the 71
//!   tools worn in the official captures (`docs/phase-4/re-fishing-rod-equip-slot.md` §1). The client
//!   names no slot (`None`), the server chooses it. A fishing rod follows its slot code (3, two-handed,
//!   for all 132 rods) into the right hand: the client's resolver gives that slot and the official
//!   fishing request looks for the rod in the slots 8 and 6 only, but no capture shows a worn rod
//!   (`guessed`). A tool that an older rule put into another slot is taken off as any worn item.
//!   `getCraftingEquipmentReqCharacterLevel` was not read: the usable test below is the only level gate.
//! - **An arrow** (`EItemClass::ITEM_CLASS_ARROW`, kind 120) goes to `ArrowSlot` (108), never to a
//!   hand (Q3). 108 is none of the 40 slots of `EquipmentArray`, so such an equip moves nothing:
//!   the arrows stay in the inventory, where the arrow skills take them (`guessed`: the official
//!   answer to an arrow equip is not captured).
//! - **Every other item:** `content.item.slot` (Rise `ITEMTABLE.Slot`) through the client's
//!   `ItemEquipmentType` (`FUN_145746060` `0x145746060`, decompiled:
//!   `.superpowers/sdd/phase-1/peer-re-items.md`, Q4): codes 0..=14 give a slot or a logical slot (a
//!   weapon of either hand, a two-handed weapon, an earring, a ring) that the equip resolves to a
//!   concrete slot ([`SlotKind`]); codes 113..=119 (0x71..=0x77) give the right hand (weapons, not
//!   tools: the tools that carry these codes took the craft path above). The costume codes go
//!   through a separate client mapper that was not read; the codes observed one to one in other
//!   players' worn items (`docs/data/tables/item.md` §4) are mapped ([`costume_kind`]). The codes of
//!   items that are not worn ([`NOT_WORN_SLOT_CODES`]: 15, 16, and 17, which the bags share with the
//!   consumables) are the right-click of a use (K287 (1)): never worn, never a violation. Every other
//!   code is refused with a violation (D-3, R-PROTO-1): 121..=125 (badges, bangles and the gorget,
//!   observed as a group only) and the codes never seen worn.
//!
//! `items.permissive_equip` (K102, a development fallback, off in both committed configurations
//! since the E2E-A fix round) accepts any item into any requested slot of the equipment,
//! range-checked and logged.
//!
//! **The requirements** are the client's usable test (`0x14579EDD0`, `fad` §1.2): the level range,
//! rank, title, class category, the five base stats, race and no shield while gathering, in this
//! order ([`stats::usable_refusal`]). The order the inventory UI gate tests them in was not read
//! (R3-02); the body's order is the one ported.
//!
//! **Two-handed weapons** (codes 3 and 4, `WeaponRightTwo` / `WeaponLeftTwo`) reserve the other
//! hand. The client applies the server's records and empties no hand itself (Q3), so the equip
//! takes the other hand's item off ([`displaced`]): a two-handed weapon takes off what the other
//! hand holds, and an item for one hand takes off a two-handed weapon worn in the other. The item
//! goes to the lowest free inventory slot in the equip's own transaction, announced with the
//! unequip record ([`crate::equipment::equip_request`]); without a free slot the whole equip is
//! refused.
//!
//! **The answer.** There is no equip result code on the wire (R3-02): a refusal is answered with
//! nothing, as the official server left two of the six equip requests of the official session
//! 2026-12-12 unanswered (stream 1, frames 16490 and 16582; `docs/phase-3/guessed-values.md`).

use ro_content::{ItemDef, ItemTable};
use ro_protocol::enums::{EItemClass, EquipmentType};

use crate::item::{Container, Inventory, SlotRef};
use crate::player::Player;
use crate::player::stats::{self, Requirement};

/// What an item's client path gives: a concrete slot or a logical one the equip resolves
/// ([`kind_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKind {
    /// One equipment slot.
    Slot(EquipmentType),
    /// 100 `Weapon`: a one-handed weapon for either hand, 6 or 8 (code 0).
    Weapon,
    /// 103 `WeaponRightTwo`: a two-handed weapon in the right hand, 6 (code 3).
    RightTwoHanded,
    /// 102 `WeaponLeftTwo`: a two-handed weapon in the left hand, 8 (code 4).
    LeftTwoHanded,
    /// 107 `SlotEarring`: 0 or 2 (code 10).
    Earring,
    /// 106 `SlotRing`: 9 or 11 (code 12).
    Ring,
    /// A costume glove (code 100, observed): `COSP_GLOVE` (16) or `COSP_GLOVE2` (17).
    CostumeGlove,
    /// An arrow: `ArrowSlot` (108), none of the 40 equipment slots.
    Arrow,
}

impl SlotKind {
    /// The concrete slots the kind fits, the first preferred when the client names none.
    pub fn slots(self) -> &'static [EquipmentType] {
        match self {
            Self::Slot(slot) => match slot {
                EquipmentType::WeaponRight => &[EquipmentType::WeaponRight],
                EquipmentType::WeaponLeft => &[EquipmentType::WeaponLeft],
                EquipmentType::Torso => &[EquipmentType::Torso],
                EquipmentType::Legs => &[EquipmentType::Legs],
                EquipmentType::Head => &[EquipmentType::Head],
                EquipmentType::Hands => &[EquipmentType::Hands],
                EquipmentType::Feet => &[EquipmentType::Feet],
                EquipmentType::Neck => &[EquipmentType::Neck],
                EquipmentType::Shoulder => &[EquipmentType::Shoulder],
                EquipmentType::Waist => &[EquipmentType::Waist],
                EquipmentType::CospWings => &[EquipmentType::CospWings],
                EquipmentType::CospHelmet => &[EquipmentType::CospHelmet],
                EquipmentType::CospBreast => &[EquipmentType::CospBreast],
                EquipmentType::CospFairy => &[EquipmentType::CospFairy],
                EquipmentType::CospTattoo => &[EquipmentType::CospTattoo],
                EquipmentType::CraftitemType1 => &[EquipmentType::CraftitemType1],
                EquipmentType::CraftitemType2 => &[EquipmentType::CraftitemType2],
                EquipmentType::CraftitemType3 => &[EquipmentType::CraftitemType3],
                EquipmentType::CraftitemType4 => &[EquipmentType::CraftitemType4],
                EquipmentType::CraftitemType5 => &[EquipmentType::CraftitemType5],
                EquipmentType::CraftitemMining => &[EquipmentType::CraftitemMining],
                EquipmentType::CraftitemWood => &[EquipmentType::CraftitemWood],
                _ => &[],
            },
            Self::Weapon => &[EquipmentType::WeaponRight, EquipmentType::WeaponLeft],
            Self::RightTwoHanded => &[EquipmentType::WeaponRight],
            Self::LeftTwoHanded => &[EquipmentType::WeaponLeft],
            Self::Earring => &[EquipmentType::Rightear, EquipmentType::Leftear],
            Self::Ring => &[EquipmentType::Rightring, EquipmentType::Leftring],
            Self::CostumeGlove => &[EquipmentType::CospGlove, EquipmentType::CospGlove2],
            Self::Arrow => &[EquipmentType::ArrowSlot],
        }
    }

    /// Whether the kind is a two-handed weapon.
    pub fn is_two_handed(self) -> bool {
        matches!(self, Self::RightTwoHanded | Self::LeftTwoHanded)
    }
}

/// `ItemEquipmentType` of a slot code (the decompiled switch); `None` for a code it sends to
/// `None` (105).
pub fn slot_kind(slot_code: i32) -> Option<SlotKind> {
    Some(match slot_code {
        0 => SlotKind::Weapon,
        1 => SlotKind::Slot(EquipmentType::WeaponRight),
        2 => SlotKind::Slot(EquipmentType::WeaponLeft),
        3 => SlotKind::RightTwoHanded,
        4 => SlotKind::LeftTwoHanded,
        5 => SlotKind::Slot(EquipmentType::Torso),
        6 => SlotKind::Slot(EquipmentType::Legs),
        7 => SlotKind::Slot(EquipmentType::Head),
        8 => SlotKind::Slot(EquipmentType::Hands),
        9 => SlotKind::Slot(EquipmentType::Feet),
        10 => SlotKind::Earring,
        11 => SlotKind::Slot(EquipmentType::Neck),
        12 => SlotKind::Ring,
        13 => SlotKind::Slot(EquipmentType::Shoulder),
        14 => SlotKind::Slot(EquipmentType::Waist),
        // 0x71..=0x77: weapons of the right hand (Q4).
        113..=119 => SlotKind::Slot(EquipmentType::WeaponRight),
        _ => return None,
    })
}

/// The costume codes observed one to one in other players' worn items (`item.md` §4, 334 worn
/// items); the client's own costume mapper was not read. `None` for every other code.
pub fn costume_kind(slot_code: i32) -> Option<SlotKind> {
    Some(match slot_code {
        100 => SlotKind::CostumeGlove,
        105 => SlotKind::Slot(EquipmentType::CospBreast),
        107 => SlotKind::Slot(EquipmentType::CospHelmet),
        110 => SlotKind::Slot(EquipmentType::CospWings),
        111 => SlotKind::Slot(EquipmentType::CospFairy),
        112 => SlotKind::Slot(EquipmentType::CospTattoo),
        _ => return None,
    })
}

/// The item kind of `def` as an `EItemClass`, if it is one.
fn item_class(def: &ItemDef) -> Option<EItemClass> {
    u8::try_from(def.item.kind)
        .ok()
        .and_then(|kind| EItemClass::try_from(kind).ok())
}

/// Where a gathering tool is worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolPlace {
    /// This `CRAFTITEM_*` slot.
    Craft(EquipmentType),
    /// The slot of its slot code, as a weapon.
    SlotCode,
}

/// The place of each gathering tool kind (module documentation; the names of the slots do not match the
/// kinds).
const TOOL_PLACES: [(EItemClass, ToolPlace); 8] = [
    (
        EItemClass::ItemClassGatheringtoolMining,
        ToolPlace::Craft(EquipmentType::CraftitemType5),
    ),
    (
        EItemClass::ItemClassGatheringtoolWoodcutting,
        ToolPlace::Craft(EquipmentType::CraftitemWood),
    ),
    (
        EItemClass::ItemClassGatheringtoolQuarrying,
        ToolPlace::Craft(EquipmentType::CraftitemMining),
    ),
    (
        EItemClass::ItemClassGatheringtoolFishing,
        ToolPlace::SlotCode,
    ),
    (
        EItemClass::ItemClassGatheringtoolHarvesting,
        ToolPlace::Craft(EquipmentType::CraftitemType1),
    ),
    (
        EItemClass::ItemClassGatheringtoolArchaeology,
        ToolPlace::Craft(EquipmentType::CraftitemType4),
    ),
    (
        EItemClass::ItemClassGatheringtoolSkinning,
        ToolPlace::Craft(EquipmentType::CraftitemType3),
    ),
    (
        EItemClass::ItemClassGatheringtoolHerbalism,
        ToolPlace::Craft(EquipmentType::CraftitemType2),
    ),
];

/// The place of the gathering tool `def`; `None` for an item that is no tool.
fn tool_place(def: &ItemDef) -> Option<ToolPlace> {
    let class = item_class(def)?;
    TOOL_PLACES
        .iter()
        .find(|(kind, _)| *kind == class)
        .map(|(_, place)| *place)
}

/// `MMOUtility.IsCraftingEquipment` (`0x145542AD0`): whether the item's craft-type byte is one of
/// the eight gathering tool kinds 150..=157 (module documentation).
pub fn is_crafting_equipment(def: &ItemDef) -> bool {
    tool_place(def).is_some()
}

/// The slot kind of `def` through the client's three paths (module documentation): a crafting
/// tool, an arrow, else its slot code.
///
/// # Errors
/// [`EquipRefusal::UnmappedSlotCode`] for a code without a verified mapping.
pub fn kind_of(def: &ItemDef) -> Result<SlotKind, EquipRefusal> {
    if let Some(ToolPlace::Craft(slot)) = tool_place(def) {
        return Ok(SlotKind::Slot(slot));
    }
    if item_class(def) == Some(EItemClass::ItemClassArrow) {
        return Ok(SlotKind::Arrow);
    }
    let code = def.item.slot;
    slot_kind(code)
        .or_else(|| costume_kind(code))
        .ok_or(EquipRefusal::UnmappedSlotCode(code))
}

/// The slot codes of items that are not worn through c2s 0x29 (`docs/data/tables/item.md` §4): 15 and
/// 16 are never worn, 17 is shared by the consumables and the bags, which go into their slots through
/// `ServerBagProcess` (`docs/phase-4/evidence-official-item-use.md` §3). The 17.0.0 client sends the
/// right-click of such an item as an equip (K287 (1)): it is a use, never a violation.
pub const NOT_WORN_SLOT_CODES: [i32; 3] = [15, 16, 17];

/// Why an equip request is refused. The client is answered with nothing (module documentation);
/// [`EquipRefusal::UnmappedSlotCode`] and [`EquipRefusal::NotAnEquipmentSlot`] are also recorded as
/// violations (D-3, R-SEC-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EquipRefusal {
    /// The item's slot code has no verified mapping (D-3).
    #[error("slot code {0} has no verified equipment slot")]
    UnmappedSlotCode(i32),
    /// The requested slot is not one of the 40 equipment slots, and not `None`.
    #[error("{0:?} is not an equipment slot")]
    NotAnEquipmentSlot(EquipmentType),
    /// The requested slot is not one the item fits.
    #[error("the item does not fit {0:?}")]
    WrongSlot(EquipmentType),
    /// A requirement of the usable test fails.
    #[error("requirement {0:?} is not met")]
    Requirement(Requirement),
}

/// The equipment slot `slot` as a [`SlotRef`]; `None` outside the 40 slots.
pub fn equipment_slot(slot: EquipmentType) -> Option<SlotRef> {
    SlotRef::new(Container::Equipment, u16::from(u8::from(slot)))
}

/// The slot an item with `def` goes to when the client asks for `requested`: the requested slot when
/// the item fits it; for `None` (a double click) the first slot of the item's kind that is empty,
/// else the first (`guessed`: the client names no slot and the server's choice was not observed for
/// a kind with two slots).
///
/// # Errors
/// [`EquipRefusal::UnmappedSlotCode`], [`EquipRefusal::WrongSlot`].
pub fn resolve_slot(
    def: &ItemDef,
    requested: EquipmentType,
    inventory: &Inventory,
) -> Result<EquipmentType, EquipRefusal> {
    let slots = kind_of(def)?.slots();
    if requested != EquipmentType::None {
        return if slots.contains(&requested) {
            Ok(requested)
        } else {
            Err(EquipRefusal::WrongSlot(requested))
        };
    }
    let free = slots
        .iter()
        .copied()
        .find(|slot| equipment_slot(*slot).is_some_and(|at| inventory.get(at).is_none()));
    free.or_else(|| slots.first().copied())
        .ok_or(EquipRefusal::UnmappedSlotCode(def.item.slot))
}

/// Whether `player` may wear the item `def` in `slot` (module documentation): the item's kind
/// fits the slot and the usable test passes, in this order.
///
/// # Errors
/// The first [`EquipRefusal`].
pub fn check(def: &ItemDef, player: &Player, slot: EquipmentType) -> Result<(), EquipRefusal> {
    if !kind_of(def)?.slots().contains(&slot) {
        return Err(EquipRefusal::WrongSlot(slot));
    }
    match stats::usable_refusal(&player.wearer(), def) {
        Some(requirement) => Err(EquipRefusal::Requirement(requirement)),
        None => Ok(()),
    }
}

/// The other hand of a hand slot.
fn other_hand(slot: EquipmentType) -> Option<EquipmentType> {
    match slot {
        EquipmentType::WeaponRight => Some(EquipmentType::WeaponLeft),
        EquipmentType::WeaponLeft => Some(EquipmentType::WeaponRight),
        _ => None,
    }
}

/// The hand whose item an equip of `def` into `slot` takes off (module documentation): the other
/// hand, when it holds an item and either the new item or the worn one is two-handed; `None`
/// otherwise. An item worn in `slot` itself comes out through the equip's swap.
pub fn displaced(
    def: &ItemDef,
    player: &Player,
    slot: EquipmentType,
    items: &ItemTable,
) -> Option<EquipmentType> {
    let other = other_hand(slot)?;
    let worn = player.inventory.get(equipment_slot(other)?)?;
    let two_handed = |def: &ItemDef| kind_of(def).is_ok_and(SlotKind::is_two_handed);
    let worn_two_handed = items.get(worn.item).is_some_and(two_handed);
    (two_handed(def) || worn_two_handed).then_some(other)
}
