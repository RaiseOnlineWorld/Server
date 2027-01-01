//! The rune socket, c2s 0x40 `rune_socket_request` (Phase 5 Task 3, K210 (2);
//! `docs/phase-4/re-sets-runes.md`, "Rune socket 0x40: what the client proves"): a rune stone of the
//! inventory opens, unlocks, clears or fills a rune socket of an item of the inventory. The stone says
//! what is done ([`ro_content::rune`]); the request names the item, the socket (1 to 4) and the stone.
//!
//! **The socket.** `isSlotOpen` says that the socket exists, its type what it holds: `LOCK` a locked one,
//! `UNLOCK` an empty one, anything else a rune (the drop generator's own codes, [`crate::loot::DropRune`],
//! and `item_instance.md`). Its kind is `RuinFlag` ([`SocketKind`]). `isSlotEmpty` is written `true`, as in
//! all 81 observed open sockets, with a rune or without one.
//!
//! **The rules** ([`plan_rune`]), in the order of the checks:
//! - the item is a weapon, a shield, a piece of armour or a shoulder with reforgeable runes, of a class
//!   that has a fee. Jewellery takes no rune (K216 (1), K324: refused by its kind, whatever its class),
//!   nor does a tool or a costume;
//! - neither is protected (K193 (1)), sealed or locked, the item is not `NOT_RUNEABLE`, the stone is not
//!   rented and its time is not over. A stone of the test shop works on an item of the test shop only
//!   (K59). The item gets the strictest binding of the two (K197 (2), [`super::binding`]);
//! - permanent sockets: one, on a two-handed weapon two. A temporary one: weapons and shields from their
//!   upgrade step on ([`ro_content::rune::temporary_socket_step`]). A shoulder has four, locked at first;
//! - a permanent rune is not of a higher quality than the item (K216 (2)), a temporary one of exactly the
//!   same. A socket that holds a rune is cleared first, one whose rune has ended too (`guessed`).
//! - C-11 (`docs/phase-9/re-c11-runeslot-socket-types.md`): a rune goes into an open socket only, of its
//!   own nature (`RuinFlag`: permanent 0, temporary 1, reforgeable 2), and only when its `LimitedSlot` is
//!   a hand the item is worn in (`Asked::accepts`, `guessed` beyond the RE answer). The one-hand and
//!   shield Arcstones of the build are limited to the left hand, the two-hand ones to the right (K329).
//!
//! **The attempt** ([`RuneAttempt`]) is certain or rolled once ([`RuneAttempt::roll`]). A failed one uses up
//! the stone and the fee and leaves the item as it was. One that works always writes a bonus: the weights
//! are relative (K324, [`pick_bonus`]). Both outcomes are planned before the roll, so a
//! refusal never tells how it fell, and both hold the item's slot until the commit.
//!
//! **A timed rune that ends** ([`ended_rune`], P9-139) is refreshed to the matching `(Expirated)` record
//! of its place's table (`docs/phase-9/re-r2-p9-139-expirated-runes.md`).
//!
//! **The transaction** is one Exchange: the fee, one piece of the stone and, when it worked, the item
//! replaced by itself with the changed socket. The item gets a new serial as every item a service changes
//! ([`super::service`]): a save queued before the commit names the old one and so cannot put the old
//! socket back.

use std::collections::BTreeSet;

use jiff::Timestamp;
use ro_content::rune::{
    RuneBonusRow, RuneBonusTable, RuneSocketKind as SocketKind, RuneStoneUse, RuneTier,
    row_of_draw, rune_fee, rune_stone, temporary_socket_step, timed_rune_key, weight_sum,
};
use ro_content::{Content, ItemDef, RuneTable, upgrade_level};
use ro_protocol::enums::{
    EItemClass, ERuinFlagType, ERuinLimitedSlotType, ERuinType, EquipmentType, ItemFlag,
    RuneErrorCode,
};
use ro_protocol::tcp::{RuneSocketRequest, RuneSocketResultFailure, RuneSocketResultSuccess};
use ro_util::{Gold, ItemId};

use super::binding::{may_be_used_up, strictest};
use super::planner::{Draft, check_gold, take_pieces};
use super::protection::is_protected;
use super::request::{Give, TxnAction, TxnError, TxnLimits, TxnRequest};
use super::service::{Replacement, plan_replacement};
use super::txn::{EconomyReason, ItemTxn, TxnId};
use super::{Container, Inventory, ItemInstance, SlotRef, plan};
use crate::equipment::rules::{SlotKind, is_crafting_equipment, kind_of};
use crate::player::{Player, PlayerError, RuneSlot};
use crate::random_stream::FRandomStream;

/// One whole, in percent.
const PERCENT: i32 = 100;
/// Seconds of a minute: the lifetimes of the content are minutes, the stamp of a rune is seconds.
const SECONDS_PER_MINUTE: i64 = 60;

/// A `rune_socket_request` as sent; nothing of it is trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneRequest {
    /// The inventory slot of the item.
    pub item_slot: u8,
    /// The socket, 1 to 4.
    pub socket: u8,
    /// The inventory slot of the stone.
    pub stone_slot: u8,
}

impl From<&RuneSocketRequest> for RuneRequest {
    fn from(request: &RuneSocketRequest) -> Self {
        Self {
            item_slot: request.inventory_slot,
            socket: request.rune_slot,
            stone_slot: request.rune_stone_slot,
        }
    }
}

impl RuneRequest {
    /// What to record when the request names a slot or a socket that does not exist (R-PROTO-7, R-SEC-3);
    /// [`plan_rune`] refuses it beside.
    pub fn outside(&self) -> Option<&'static str> {
        if inventory_slot(self.item_slot).is_none() || inventory_slot(self.stone_slot).is_none() {
            Some("rune request names a slot outside the inventory")
        } else if self.socket_index().is_none() {
            Some("rune request names a rune socket outside 1 to 4")
        } else {
            None
        }
    }

    /// The place of the socket in [`ItemInstance::runes`].
    fn socket_index(&self) -> Option<usize> {
        let index = usize::from(self.socket).checked_sub(1)?;
        (index < RuneBonusTable::SHOULDER.len()).then_some(index)
    }
}

fn inventory_slot(index: u8) -> Option<SlotRef> {
    SlotRef::new(Container::Inventory, u16::from(index))
}

/// Why a rune request is refused. Nothing changed, nothing was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneRefusal {
    /// The player may not act now, asks too soon, an exchange holds a slot, or the commit failed.
    NotNow,
    /// The request names no socket 1 to 4.
    NoSuchSocket,
    /// The item's slot is empty.
    NoItem,
    /// The stone's slot is empty, or it is the item's slot.
    NoStone,
    /// The item in the stone's slot is no rune stone, or an arcstone whose bonus does not exist.
    NotAStone,
    /// The stone may not be used up: sealed, locked, rented, or its time is over.
    StoneNotUsable,
    /// The item or the stone is protected.
    Protected,
    /// The item takes no runes, or not this one: its kind, its class, its flag, its quality.
    ItemNotSuitable,
    /// The stone is for another kind of socket.
    WrongStone,
    /// The item gets no such socket, or the socket cannot be opened, unlocked or written.
    SocketNotUpgradeable,
    /// The socket holds a rune: it has to be cleared first.
    SocketFilled,
    /// The socket holds no rune to remove, or a shoulder does not hold four.
    NothingToChange,
    /// The gold does not cover the fee.
    NotEnoughGold,
    /// The item core refused it: a fault of the server.
    Failed,
}

impl RuneRefusal {
    /// The code the client's window turns into its text. Which refusal the official server answers with
    /// which code is read from the texts (`guessed`).
    pub fn code(self) -> RuneErrorCode {
        match self {
            Self::NotNow => RuneErrorCode::TryAgain,
            Self::NoSuchSocket => RuneErrorCode::InvalidSocket,
            Self::NoItem => RuneErrorCode::WrongItem,
            Self::NoStone => RuneErrorCode::MissingStone,
            Self::NotAStone => RuneErrorCode::InvalidStone,
            Self::StoneNotUsable | Self::WrongStone => RuneErrorCode::WrongStone,
            Self::Protected | Self::ItemNotSuitable => RuneErrorCode::ItemNotSuitable,
            Self::SocketNotUpgradeable => RuneErrorCode::SocketNotUpgradeable,
            Self::SocketFilled => RuneErrorCode::SocketOnlyCleared,
            Self::NothingToChange => RuneErrorCode::NotSuitableForOperation,
            Self::NotEnoughGold => RuneErrorCode::NotEnoughGold,
            Self::Failed => RuneErrorCode::Generic11,
        }
    }

    /// A chat line beside the code, where the window's text does not say why (our own text).
    pub fn chat_line(self) -> Option<&'static str> {
        (self == Self::Protected).then_some("A protected item cannot be used here.")
    }

    /// The refusal of a transaction the item core does not plan.
    fn of(error: &TxnError) -> Self {
        match error {
            TxnError::NotEnoughGold => Self::NotEnoughGold,
            TxnError::SlotLocked(_) => Self::NotNow,
            TxnError::Protected => Self::Protected,
            TxnError::TestShopItem => Self::StoneNotUsable,
            _ => Self::Failed,
        }
    }
}

/// What a rune socket holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SocketState {
    /// It does not exist.
    Absent,
    Locked,
    Empty,
    Filled,
}

fn state_of(rune: &RuneSlot) -> SocketState {
    match rune.kind {
        _ if !rune.is_open => SocketState::Absent,
        ERuinType::Lock => SocketState::Locked,
        ERuinType::Unlock => SocketState::Empty,
        _ => SocketState::Filled,
    }
}

/// What kind of item takes runes, and the table its permanent runes are rolled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Weapons, shields and armour with this many permanent sockets, worn in `hands`.
    Gear {
        table: RuneBonusTable,
        sockets: usize,
        hands: &'static [ERuinLimitedSlotType],
    },
    Shoulder,
}

/// The `LimitedSlot` values of the hands an item of `slot` is worn in (C-11,
/// `docs/phase-9/re-c11-runeslot-socket-types.md`): a one-handed weapon for either hand both, a weapon
/// of one hand only and a two-handed weapon its own hand (`docs/data/tables/item.md` §4), and no hand
/// for an unpaired shape (armour). Jewellery, the other paired shape, takes no rune (K324).
fn hands_of(slot: SlotKind) -> &'static [ERuinLimitedSlotType] {
    match slot {
        SlotKind::Weapon => &[
            ERuinLimitedSlotType::LeftHand,
            ERuinLimitedSlotType::RightHand,
        ],
        SlotKind::Slot(EquipmentType::WeaponRight) | SlotKind::RightTwoHanded => {
            &[ERuinLimitedSlotType::RightHand]
        }
        SlotKind::Slot(EquipmentType::WeaponLeft) | SlotKind::LeftTwoHanded => {
            &[ERuinLimitedSlotType::LeftHand]
        }
        _ => &[],
    }
}

impl Shape {
    /// The shape of `def`; `None` for an item that takes no runes.
    fn of(def: &ItemDef) -> Option<Self> {
        let class = u8::try_from(def.item.kind)
            .ok()
            .and_then(|kind| EItemClass::try_from(kind).ok())?;
        if is_jewellery(class) {
            return None;
        }
        if class == EItemClass::ItemClassReforgableItem {
            return Some(Self::Shoulder);
        }
        if def.is_stack() || is_crafting_equipment(def) {
            return None;
        }
        let armour = matches!(
            class,
            EItemClass::ItemClassArmorWarrior
                | EItemClass::ItemClassArmorRogue
                | EItemClass::ItemClassArmorMage
                | EItemClass::ItemClassArmorPriest
        );
        let slot = kind_of(def).ok()?;
        let (table, sockets) = match slot {
            SlotKind::Slot(EquipmentType::Torso) if armour => (RuneBonusTable::Pauldron, 1),
            SlotKind::Slot(EquipmentType::Legs) if armour => (RuneBonusTable::Pad, 1),
            SlotKind::Slot(EquipmentType::Head) if armour => (RuneBonusTable::Helmet, 1),
            SlotKind::Slot(EquipmentType::Hands) if armour => (RuneBonusTable::Glove, 1),
            SlotKind::Slot(EquipmentType::Feet) if armour => (RuneBonusTable::Boot, 1),
            _ if class == EItemClass::ItemClassShield => (RuneBonusTable::Shield, 1),
            SlotKind::Weapon | SlotKind::Slot(EquipmentType::WeaponRight) => {
                (RuneBonusTable::OneHand, 1)
            }
            SlotKind::RightTwoHanded | SlotKind::LeftTwoHanded => (RuneBonusTable::TwoHand, 2),
            _ => return None,
        };
        Some(Self::Gear {
            table,
            sockets,
            hands: hands_of(slot),
        })
    }

    /// Whether a rune limited to `limited` may be written on the item (C-11): an unlimited one on any
    /// item, a limited one only on an item worn in that hand.
    fn takes(self, limited: ERuinLimitedSlotType) -> bool {
        limited == ERuinLimitedSlotType::None
            || matches!(self, Self::Gear { hands, .. } if hands.contains(&limited))
    }

    /// The kind of the socket `rune`. The flag 2 is a shoulder's own, and on any other item a temporary
    /// rune that has ended ([`super::rune_expiry`]).
    fn kind_of_socket(self, rune: &RuneSlot) -> SocketKind {
        match (self, rune.flag) {
            (Self::Shoulder, _) => SocketKind::Shoulder,
            (Self::Gear { .. }, ERuinFlagType::None) => SocketKind::Permanent,
            (Self::Gear { .. }, ERuinFlagType::Expirated | ERuinFlagType::Reforgable) => {
                SocketKind::Temporary
            }
        }
    }
}

/// K324 (K216 (1)): a rune on jewellery is refused. The rings, earrings, necklaces and belts of the
/// classes 1 to 3 stand in the client's fee table, so the kind decides, not the class.
fn is_jewellery(class: EItemClass) -> bool {
    matches!(
        class,
        EItemClass::ItemClassEarring
            | EItemClass::ItemClassAmulet
            | EItemClass::ItemClassRing
            | EItemClass::ItemClassBelt
    )
}

/// An empty socket of `kind`, as an opening, an unlocking and a clearing leave it: type `UNLOCK`, value 0
/// (the rows of 508160000 and 508162000 in `DT_ReforgableRune`).
fn empty_socket(kind: SocketKind) -> RuneSlot {
    RuneSlot {
        is_empty: true,
        is_open: true,
        kind: ERuinType::Unlock,
        value: 0,
        limited: ERuinLimitedSlotType::None,
        flag: match kind {
            SocketKind::Permanent => ERuinFlagType::None,
            SocketKind::Temporary => ERuinFlagType::Expirated,
            SocketKind::Shoulder => ERuinFlagType::Reforgable,
        },
        expiration_time: 0,
    }
}

/// What an attempt does when it works.
#[derive(Debug, Clone, Copy)]
enum Change<'c> {
    Open(SocketKind),
    Unlock(SocketKind),
    Clear(SocketKind),
    /// One of the bonuses is written.
    Write(&'c [RuneBonusRow]),
    /// Every filled socket of a shoulder gets a new bonus of its pool; `None`: the socket is not filled
    /// and stays as it is (official: the Renewal Scroll re-rolls the active runes, F 30935, 2026-08-08).
    Renew([Option<&'c [RuneBonusRow]>; 4]),
}

/// What an attempt led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneOutcome {
    /// A socket was created.
    Opened,
    /// A locked socket is open now.
    Unlocked,
    /// The rune written.
    Written(RuneSlot),
    /// The shoulder's sockets after a renewal: every filled one written again, the others as they were.
    Renewed([RuneSlot; 4]),
    /// The rune was removed.
    Cleared,
    /// The rune did not take: the stone and the fee are gone, the item is as it was.
    Failed,
}

/// A rune request that passed every check, before its roll.
#[derive(Debug, Clone, Copy)]
pub struct RuneAttempt<'c> {
    at: SlotRef,
    stone_at: SlotRef,
    /// The place of the socket among the item's four.
    index: usize,
    before: [RuneSlot; 4],
    flag_before: ItemFlag,
    flag: ItemFlag,
    success_percent: i32,
    fee: Gold,
    change: Change<'c>,
}

/// A rolled attempt: what the transaction does and the client is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunePlan {
    /// The gold paid.
    pub fee: Gold,
    /// The slot of the stone, one piece of which is used up.
    pub consumed: SlotRef,
    /// What the attempt led to.
    pub outcome: RuneOutcome,
    /// The item's change.
    change: RuneChange,
}

/// The change of an item by a rune stone ([`TxnAction::Rune`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneChange {
    /// The slot of the item.
    pub at: SlotRef,
    /// The slot of the stone; one piece is used up.
    pub stone_at: SlotRef,
    /// The fee, not negative.
    pub fee: Gold,
    /// The item's sockets and flag afterwards; `None` for a failed attempt, which leaves the item alone.
    pub item: Option<([RuneSlot; 4], ItemFlag)>,
}

/// What the owner is told of a carried-out attempt ([`super::TxnNotice::Rune`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneNotice {
    /// The slot of the item.
    pub at: SlotRef,
    /// The slot the stone was in.
    pub stone_at: SlotRef,
    /// The place of the socket among the item's four.
    pub index: usize,
    /// The rune did not take.
    pub failed: bool,
    /// The record of one socket does not tell all that changed: four sockets, or the binding.
    pub whole_item: bool,
    /// The gold paid.
    pub cost: Gold,
    /// `GoldCarryCap`.
    pub cap: Gold,
}

/// Checks the request of `player` at `now` (read-only; module documentation).
///
/// # Errors
/// [`RuneRefusal`], the first check that fails.
pub fn plan_rune<'c>(
    player: &Player,
    request: RuneRequest,
    content: &'c Content,
    now: Timestamp,
) -> Result<RuneAttempt<'c>, RuneRefusal> {
    use RuneRefusal as Refusal;
    let held = |slot| {
        let at = inventory_slot(slot)?;
        Some((at, *player.inventory.get(at)?))
    };
    let index = request.socket_index().ok_or(Refusal::NoSuchSocket)?;
    let (at, item) = held(request.item_slot).ok_or(Refusal::NoItem)?;
    let (stone_at, stone) = held(request.stone_slot)
        .filter(|(stone_at, _)| *stone_at != at)
        .ok_or(Refusal::NoStone)?;
    let kind = rune_stone(stone.item).ok_or(Refusal::NotAStone)?;
    if is_protected(item.flag) || is_protected(stone.flag) {
        return Err(Refusal::Protected);
    }
    if !stone_is_usable(&stone, now) {
        return Err(Refusal::StoneNotUsable);
    }
    let def = content.items.get(item.item);
    let def = def.ok_or(Refusal::ItemNotSuitable)?;
    let shape = Shape::of(def).ok_or(Refusal::ItemNotSuitable)?;
    let tier = RuneTier::of_quality(def.gear.quality).ok_or(Refusal::ItemNotSuitable)?;
    if !may_be_used_up(item.flag) || item.flag == ItemFlag::ItemFlagNotRuneable {
        return Err(Refusal::ItemNotSuitable);
    }
    let asked = Asked {
        runes: &item.runes,
        index,
        shape,
        tier,
        def,
        table: &content.runes,
    };
    let change = asked.change(kind.usage, &stone)?;
    let fee = crate::premium::discounted(
        rune_fee(tier, kind.usage).0,
        player
            .premiums
            .modifiers(&content.premiums)
            .rune_discount_percent(),
    );
    let attempt = RuneAttempt {
        at,
        stone_at,
        index,
        before: item.runes,
        flag_before: item.flag,
        flag: strictest([item.flag, stone.flag]),
        success_percent: kind.success_percent,
        fee: Gold(fee),
        change,
    };
    // Both outcomes, so that the roll decides nothing but which one it is.
    for change in [attempt.changed(attempt.before), attempt.failed()] {
        attempt.transaction_of(player, content, change)?;
    }
    Ok(attempt)
}

/// Whether the stone may be used up at `now`.
fn stone_is_usable(stone: &ItemInstance, now: Timestamp) -> bool {
    may_be_used_up(stone.flag)
        && stone.flag != ItemFlag::ItemFlagRented
        && stone.remaining_rental_time == 0
        && stone.expires_at.is_none_or(|end| end > now)
}

/// The socket a request is about and the item it is part of.
struct Asked<'a, 'c> {
    runes: &'a [RuneSlot; 4],
    index: usize,
    shape: Shape,
    tier: RuneTier,
    def: &'a ItemDef,
    table: &'c RuneTable,
}

impl<'c> Asked<'_, 'c> {
    fn socket(&self) -> RuneSlot {
        self.runes.get(self.index).copied().unwrap_or_default()
    }

    /// What `usage` of `stone` does to the socket.
    fn change(&self, usage: RuneStoneUse, stone: &ItemInstance) -> Result<Change<'c>, RuneRefusal> {
        use RuneRefusal as Refusal;
        match usage {
            RuneStoneUse::Open(kind) => {
                self.may_open(kind)?;
                Ok(Change::Open(kind))
            }
            RuneStoneUse::Unlock(kind) => {
                self.fits(kind)?;
                match state_of(&self.socket()) {
                    SocketState::Locked => Ok(Change::Unlock(kind)),
                    // The four sockets of a shoulder exist from the start; a new one has them blank.
                    SocketState::Absent if kind == SocketKind::Shoulder => Ok(Change::Unlock(kind)),
                    _ => Err(Refusal::SocketNotUpgradeable),
                }
            }
            RuneStoneUse::Clear(kind) => {
                self.fits(kind)?;
                self.has_kind(kind)?;
                match state_of(&self.socket()) {
                    SocketState::Filled => Ok(Change::Clear(kind)),
                    _ => Err(Refusal::NothingToChange),
                }
            }
            RuneStoneUse::WritePermanent(tier) => {
                self.fits(SocketKind::Permanent)?;
                if tier > self.tier {
                    return Err(Refusal::ItemNotSuitable);
                }
                self.may_write(SocketKind::Permanent)?;
                let Shape::Gear { table, .. } = self.shape else {
                    return Err(Refusal::ItemNotSuitable);
                };
                let pool = self.pool(table, stone.item.0)?;
                self.accepts(&self.socket(), pool).map(Change::Write)
            }
            RuneStoneUse::WriteTemporary(tier) => {
                self.fits(SocketKind::Temporary)?;
                if tier != self.tier {
                    return Err(Refusal::ItemNotSuitable);
                }
                self.may_write(SocketKind::Temporary)?;
                let key = timed_rune_key(tier, stone.duration).ok_or(Refusal::NotAStone)?;
                let pool = self.pool(self.timed_table()?, key)?;
                self.accepts(&self.socket(), pool).map(Change::Write)
            }
            RuneStoneUse::WriteShoulder => {
                self.fits(SocketKind::Shoulder)?;
                self.may_write(SocketKind::Shoulder)?;
                let table = RuneBonusTable::SHOULDER.get(self.index).copied();
                let pool = self.pool(table.ok_or(Refusal::NoSuchSocket)?, stone.item.0)?;
                self.accepts(&self.socket(), pool).map(Change::Write)
            }
            RuneStoneUse::RenewShoulder => {
                self.fits(SocketKind::Shoulder)?;
                // Official (F 30935): the active runes are re-rolled, whatever their number; only a
                // shoulder without one has nothing to renew.
                if self
                    .runes
                    .iter()
                    .all(|r| state_of(r) != SocketState::Filled)
                {
                    return Err(Refusal::NothingToChange);
                }
                let mut pools = [None; 4];
                for ((pool, rune), table) in pools
                    .iter_mut()
                    .zip(self.runes)
                    .zip(RuneBonusTable::SHOULDER)
                {
                    if state_of(rune) == SocketState::Filled {
                        *pool = Some(self.accepts(rune, self.pool(table, stone.item.0)?)?);
                    }
                }
                Ok(Change::Renew(pools))
            }
        }
    }

    /// C-11 (`docs/phase-9/re-c11-runeslot-socket-types.md`): a rune is written into an open socket (the
    /// caller's check) only when every bonus `pool` can write has the socket's nature, its `RuinFlag`
    /// (permanent `None`, temporary `Expirated`, reforgeable `Reforgable`), and a `LimitedSlot` of a hand
    /// the item is worn in ([`Shape::takes`]). Every pool of the build is of one flag and one
    /// `LimitedSlot`, so the whole pool is checked before the roll and a refusal never tells how it fell.
    fn accepts(
        &self,
        socket: &RuneSlot,
        pool: &'c [RuneBonusRow],
    ) -> Result<&'c [RuneBonusRow], RuneRefusal> {
        if pool.iter().any(|row| row.flag != socket.flag) {
            return Err(RuneRefusal::WrongStone);
        }
        if pool.iter().any(|row| !self.shape.takes(row.limited)) {
            return Err(RuneRefusal::ItemNotSuitable);
        }
        Ok(pool)
    }

    /// A shoulder takes the shoulder's stones only, and nothing else takes them.
    fn fits(&self, kind: SocketKind) -> Result<(), RuneRefusal> {
        match (self.shape, kind) {
            (Shape::Shoulder, SocketKind::Shoulder)
            | (Shape::Gear { .. }, SocketKind::Permanent | SocketKind::Temporary) => Ok(()),
            (Shape::Shoulder, _) => Err(RuneRefusal::WrongStone),
            (Shape::Gear { .. }, SocketKind::Shoulder) => Err(RuneRefusal::ItemNotSuitable),
        }
    }

    /// The existing socket is of `kind`.
    fn has_kind(&self, kind: SocketKind) -> Result<(), RuneRefusal> {
        let socket = self.socket();
        if socket.is_open && self.shape.kind_of_socket(&socket) != kind {
            return Err(RuneRefusal::WrongStone);
        }
        Ok(())
    }

    /// A socket of `kind` may be created at the asked place. The place itself is not checked: any absent
    /// position 1 to 4 is taken while the item has fewer sockets of the kind than it may have; the positions
    /// the client's window uses per kind are not read yet (`guessed`, register, audit C-11).
    fn may_open(&self, kind: SocketKind) -> Result<(), RuneRefusal> {
        self.fits(kind)?;
        let most = match (self.shape, kind) {
            (Shape::Gear { sockets, .. }, SocketKind::Permanent) => sockets,
            (Shape::Gear { table, .. }, SocketKind::Temporary) => {
                let quality = self.def.gear.quality;
                let (step, _) = upgrade_level(&self.def.item.name, quality);
                let reached = temporary_socket_step(quality).is_some_and(|needed| step >= needed);
                usize::from(table.has_temporary_socket() && reached)
            }
            _ => 0,
        };
        let held = self
            .runes
            .iter()
            .filter(|rune| rune.is_open && self.shape.kind_of_socket(rune) == kind)
            .count();
        if state_of(&self.socket()) == SocketState::Absent && held < most {
            Ok(())
        } else {
            Err(RuneRefusal::SocketNotUpgradeable)
        }
    }

    /// The asked socket is an empty one of `kind`.
    fn may_write(&self, kind: SocketKind) -> Result<(), RuneRefusal> {
        self.has_kind(kind)?;
        match state_of(&self.socket()) {
            SocketState::Empty => Ok(()),
            SocketState::Filled => Err(RuneRefusal::SocketFilled),
            SocketState::Absent | SocketState::Locked => Err(RuneRefusal::SocketNotUpgradeable),
        }
    }

    fn timed_table(&self) -> Result<RuneBonusTable, RuneRefusal> {
        let table = match self.shape {
            Shape::Gear { table, .. } => table.timed(),
            Shape::Shoulder => None,
        };
        table.ok_or(RuneRefusal::ItemNotSuitable)
    }

    /// The bonuses of `stone` in `table`. Without one the stone does not fit this item, and an arcstone
    /// that has none in any table is no stone at all.
    fn pool(&self, table: RuneBonusTable, stone: i32) -> Result<&'c [RuneBonusRow], RuneRefusal> {
        let content: &'c RuneTable = self.table;
        let pool = content.pool(table, stone);
        if !pool.is_empty() {
            return Ok(pool);
        }
        let elsewhere = RuneBonusTable::ALL
            .into_iter()
            .any(|table| !content.pool(table, stone).is_empty());
        Err(if elsewhere {
            RuneRefusal::ItemNotSuitable
        } else {
            RuneRefusal::NotAStone
        })
    }
}

/// The bonus one draw of `stream` picks in `pool` (K324): the weights are relative, so a bonus comes with
/// the chance of its weight over the sum of the pool's weights, drawn from 1 to that sum. The pool holds
/// the bonuses the item may get, without those of `content.rune_excluded_bonus` and those of weight 0
/// ([`RuneTable`]), so there is no draw without a bonus. `None` only for a pool without weight (no pool
/// [`plan_rune`] accepts is one).
pub fn pick_bonus<'p>(
    pool: &'p [RuneBonusRow],
    stream: &mut FRandomStream,
) -> Option<&'p RuneBonusRow> {
    let sum = weight_sum(pool).filter(|sum| *sum > 0)?;
    row_of_draw(pool, stream.rand_range(1, sum))
}

/// The rune a draw of `pool` gives at `now`: a bonus by its share of the weights, then its value.
fn rolled(
    pool: &[RuneBonusRow],
    stream: &mut FRandomStream,
    now: Timestamp,
) -> Result<RuneSlot, RuneRefusal> {
    let row = pick_bonus(pool, stream).ok_or(RuneRefusal::Failed)?;
    let expiration_time = match row.lifetime_minutes {
        0 => 0,
        minutes => i64::from(minutes)
            .checked_mul(SECONDS_PER_MINUTE)
            .and_then(|seconds| now.as_second().checked_add(seconds))
            .and_then(|end| i32::try_from(end).ok())
            .ok_or(RuneRefusal::Failed)?,
    };
    Ok(RuneSlot {
        is_empty: true,
        is_open: true,
        kind: row.kind,
        value: stream.rand_range(row.minimum, row.maximum),
        limited: row.limited,
        flag: row.flag,
        expiration_time,
    })
}

/// The socket an ended timed rune of `item` is refreshed to (P9-139, decided by K329):
/// the matching `(Expirated)` record of the table of the item's place ([`RuneBonusTable::timed`], every
/// place has one). When that table holds the rune's bonus with its value (the weapons and the shield),
/// the rune stays, marked ended: `Reforgable`, its type, value, limited slot and stamp kept, as Phase 4
/// Task 27 has it ([`super::rune_expiry`]). When it does not (the armour tables of the build are empty
/// records, and jewellery and tools take no rune), the record carries no bonus and the socket is left an
/// empty temporary one (`UNLOCK`, 0), as an Arcstone Removal leaves it.
pub fn ended_rune(content: &Content, item: ItemId, rune: &RuneSlot) -> RuneSlot {
    let table = content
        .items
        .get(item)
        .and_then(Shape::of)
        .and_then(|shape| match shape {
            Shape::Gear { table, .. } => table.timed(),
            Shape::Shoulder => None,
        });
    if table.is_some_and(|table| content.runes.has_record(table, rune.kind, rune.value)) {
        RuneSlot {
            flag: ERuinFlagType::Reforgable,
            ..*rune
        }
    } else {
        empty_socket(SocketKind::Temporary)
    }
}

impl RuneAttempt<'_> {
    /// The gold the attempt costs.
    pub fn fee(&self) -> Gold {
        self.fee
    }

    /// How often it works, in percent.
    pub fn success_percent(&self) -> i32 {
        self.success_percent
    }

    /// Rolls the attempt: whether it works, then the bonuses it writes, in this order from `stream`. A
    /// certain attempt draws nothing for the first.
    ///
    /// # Errors
    /// [`RuneRefusal::Failed`] when a drawn rune cannot be written (an end of its time past the year 2038).
    pub fn roll(
        &self,
        stream: &mut FRandomStream,
        now: Timestamp,
    ) -> Result<RunePlan, RuneRefusal> {
        let works = self.success_percent >= PERCENT
            || stream.rand_range(1, PERCENT) <= self.success_percent;
        if !works {
            return Ok(self.plan(RuneOutcome::Failed, self.failed()));
        }
        let (outcome, runes) = match self.change {
            Change::Open(kind) => (RuneOutcome::Opened, self.with(empty_socket(kind))),
            Change::Unlock(kind) => (RuneOutcome::Unlocked, self.with(empty_socket(kind))),
            Change::Clear(kind) => (RuneOutcome::Cleared, self.with(empty_socket(kind))),
            Change::Write(pool) => {
                let rune = rolled(pool, stream, now)?;
                (RuneOutcome::Written(rune), self.with(rune))
            }
            Change::Renew(pools) => {
                // One draw per filled socket, in socket order.
                let mut runes = self.before;
                for (rune, pool) in runes.iter_mut().zip(pools) {
                    if let Some(pool) = pool {
                        *rune = rolled(pool, stream, now)?;
                    }
                }
                (RuneOutcome::Renewed(runes), runes)
            }
        };
        Ok(self.plan(outcome, self.changed(runes)))
    }

    /// The transaction of `plan`, which this attempt rolled.
    ///
    /// # Errors
    /// [`RuneRefusal`] when the item core refuses it: not after [`plan_rune`] for the same state.
    pub fn transaction(
        &self,
        player: &Player,
        content: &Content,
        plan: &RunePlan,
    ) -> Result<ItemTxn, RuneRefusal> {
        self.transaction_of(player, content, plan.change)
    }

    /// What the owner is told of `plan` once it is carried out.
    pub fn notice(&self, plan: &RunePlan, cap: Gold) -> RuneNotice {
        let failed = plan.outcome == RuneOutcome::Failed;
        RuneNotice {
            at: self.at,
            stone_at: self.stone_at,
            index: self.index,
            failed,
            whole_item: !failed
                && (matches!(plan.outcome, RuneOutcome::Renewed(_))
                    || self.flag != self.flag_before),
            cost: self.fee,
            cap,
        }
    }

    /// The sockets with `rune` in the asked place.
    fn with(&self, rune: RuneSlot) -> [RuneSlot; 4] {
        let mut runes = self.before;
        if let Some(socket) = runes.get_mut(self.index) {
            *socket = rune;
        }
        runes
    }

    fn plan(&self, outcome: RuneOutcome, change: RuneChange) -> RunePlan {
        RunePlan {
            fee: self.fee,
            consumed: self.stone_at,
            outcome,
            change,
        }
    }

    fn changed(&self, runes: [RuneSlot; 4]) -> RuneChange {
        RuneChange {
            item: Some((runes, self.flag)),
            ..self.failed()
        }
    }

    fn failed(&self) -> RuneChange {
        RuneChange {
            at: self.at,
            stone_at: self.stone_at,
            fee: self.fee,
            item: None,
        }
    }

    fn transaction_of(
        &self,
        player: &Player,
        content: &Content,
        change: RuneChange,
    ) -> Result<ItemTxn, RuneRefusal> {
        plan(
            &player.inventory,
            player.gold,
            &content.items,
            &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action: TxnAction::Rune(change),
            },
        )
        .map_err(|error| {
            let refusal = RuneRefusal::of(&error);
            if refusal == RuneRefusal::Failed {
                tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "rune change refused by the item core"
                );
            }
            refusal
        })
    }
}

/// Adds the ops of `change` and returns the gold change and the slots the transaction holds beside those
/// of its ops: a failed attempt names the stone alone, and the item stays where it is until the commit.
pub(super) fn plan_change(
    draft: &mut Draft<'_>,
    inv: &Inventory,
    gold: Gold,
    limits: &TxnLimits,
    change: &RuneChange,
) -> Result<(i64, BTreeSet<SlotRef>), TxnError> {
    let stone = Give {
        at: change.stone_at,
        count: 1,
    };
    let held = BTreeSet::from([change.at]);
    let item = draft.held(change.at)?;
    if let Some((runes, flag)) = change.item {
        let replacement = Replacement {
            at: change.at,
            item: item.item,
            flag,
            price: change.fee,
            reason: EconomyReason::RUNE,
            runes: Some(runes),
            used_up: Some(stone),
        };
        let delta = plan_replacement(draft, inv, gold, limits, &replacement)?;
        return Ok((delta, held));
    }
    if stone.at == change.at {
        return Err(TxnError::SameSlot);
    }
    let piece = draft.held(stone.at)?;
    if is_protected(item.flag) || is_protected(piece.flag) {
        return Err(TxnError::Protected);
    }
    if piece.is_test_shop_item && !item.is_test_shop_item {
        return Err(TxnError::TestShopItem);
    }
    take_pieces(draft, stone.at, &piece, stone.count)?;
    let delta = change
        .fee
        .0
        .checked_neg()
        .filter(|delta| *delta <= 0)
        .ok_or(TxnError::ZeroGold)?;
    if !EconomyReason::RUNE.fits(false, true, delta) {
        return Err(TxnError::ReasonMismatch);
    }
    check_gold(inv, gold, limits, delta)?;
    Ok((delta, held))
}

impl Player {
    /// s2c 0x40/0x01 `rune_socket_result_success`: the socket as it is now. The client writes it into the
    /// item and takes one piece of the stone; `is_burn_material` tells it that the rune did not take.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a slot does not fit its field or holds no such socket.
    pub fn rune_changed(
        &self,
        notice: &RuneNotice,
    ) -> Result<RuneSocketResultSuccess, PlayerError> {
        let slot = |at: SlotRef, field| {
            u8::try_from(at.index()).map_err(|_| PlayerError::OutOfRange(field))
        };
        let number = u8::try_from(notice.index)
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or(PlayerError::OutOfRange("rune_slot_number"))?;
        let rune = self
            .inventory
            .get(notice.at)
            .and_then(|item| item.runes.get(notice.index))
            .ok_or(PlayerError::OutOfRange("rune_slot_number"))?;
        Ok(RuneSocketResultSuccess {
            target_inventory_slot: slot(notice.at, "target_inventory_slot")?,
            rune_stone_inventory_slot: slot(notice.stone_at, "rune_stone_inventory_slot")?,
            rune_slot_number: number,
            rune_is_slot_empty: rune.is_empty,
            rune_is_slot_open: rune.is_open,
            rune_type: rune.kind,
            rune_value: rune.value,
            is_burn_material: notice.failed,
            rune_limited_slot: rune.limited,
            rune_flag: rune.flag,
            rune_expiration_time: rune.expiration_time,
        })
    }

    /// s2c 0x40/0x00 `rune_socket_result_failure`: the window shows the text of the code.
    pub fn rune_refused(&self, refusal: RuneRefusal) -> RuneSocketResultFailure {
        RuneSocketResultFailure {
            error_code: refusal.code(),
        }
    }
}
