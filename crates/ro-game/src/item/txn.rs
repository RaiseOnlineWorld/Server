//! Item transactions: the only way items and gold change (spec 11.4, decision D-1).
//!
//! An [`ItemTxn`] is built only by [`plan`](super::plan), which checks a
//! [`TxnRequest`](super::TxnRequest) against
//! the inventory, the balance, the content and the limits. Its fields are private, so no code can
//! make one that skipped the checks. It is one of three commit classes ([`TxnClass`]):
//!
//! | Class | What it may do | When it is applied |
//! |---|---|---|
//! | Consume | take pieces of the owner's own stack, or gold, with no other side | at once, written behind |
//! | Rearrange | move, swap, split, merge and destroy inside the owner's containers | at once, written behind |
//! | Exchange | create an item or gold, remove an item for gold, cross an owner (the account's bank included) or the ground | after its database commit |
//!
//! **The economy log** (`docs/data/tables/economy_log.md`, D-8). An Exchange writes one item row
//! per item it creates or removes and one gold row when gold changes; a Consume of gold writes
//! its gold row; a Consume of items and a Rearrange write none. The `reason` of a row is a code
//! of the enum the row's kind and sign select, so an [`EconomyReason`] must fit the sign of the
//! change it describes ([`EconomyReason::fits`]); [`plan`](super::plan) refuses one that does not.

use std::collections::BTreeSet;

use ro_content::ItemTable;
use ro_db::PasswordHash;
use ro_protocol::enums::ItemFlag;
use ro_util::{CharacterId, ItemId, ItemSerial};

pub use super::reason::{Counterpart, EconomyReason};
use super::weight::{is_carried, weight_of};
use super::{Inventory, ItemInstance, SerialSource, SlotRef};

/// Identity of a transaction inside its instance: monotonic, stamped by the instance when the
/// transaction is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TxnId(pub u64);

impl TxnId {
    /// The id of a planned transaction the instance has not stamped yet.
    pub const DRAFT: Self = Self(0);
}

/// The commit class of a transaction (D-1; table in the module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxnClass {
    /// A decrement of the owner's own stack or gold with no other side.
    Consume,
    /// A change inside the owner's containers.
    Rearrange,
    /// Anything that creates or removes an item or gold with another side.
    Exchange,
}

/// One change of a transaction. Every op names the slot and the serial it expects there, so it
/// is checked again when it is applied and when it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemOp {
    /// A new item appears in the empty slot `at`. Its serial is a draft until the instance draws
    /// the final one when it applies the transaction (K58).
    Create {
        /// The slot.
        at: SlotRef,
        /// The item.
        instance: ItemInstance,
    },
    /// An item that exists already enters the empty slot `at` with its own serial (a ground item
    /// picked up, D-2). Its serial is never drawn again: a taken one is a dupe attempt.
    Reinsert {
        /// The slot.
        at: SlotRef,
        /// The item.
        instance: ItemInstance,
    },
    /// The item `serial` at `at`, holding `amount` pieces, ceases to exist.
    Delete {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// The pieces it holds: a sale or a drop is priced and logged for them (Task 15 review
        /// I3).
        amount: u32,
    },
    /// The item `serial` moves from `from` to the empty slot `to`.
    Move {
        /// The item.
        serial: ItemSerial,
        /// Where it is.
        from: SlotRef,
        /// Where it goes.
        to: SlotRef,
    },
    /// The items of two filled slots change places.
    Swap {
        /// One slot.
        a: SlotRef,
        /// The other slot.
        b: SlotRef,
    },
    /// The stack `serial` at `at` goes from `from` to `to` pieces.
    SetAmount {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// The pieces it holds.
        from: u32,
        /// The pieces it holds afterwards, at least 1.
        to: u32,
    },
    /// `by` pieces leave the stack `serial` at `at`; the stack is removed when none is left.
    Decrement {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// Pieces to take, at least 1.
        by: u32,
    },
    /// `by` uses come off the duration of the single item `serial` at `at`, whose kind counts uses in it
    /// (`ItemDef::counts_uses`); the item is removed when none is left.
    TakeUses {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// Uses to take, at least 1.
        by: u32,
    },
    /// The duration of the item `serial` at `at` becomes `to`.
    SetDuration {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// The new duration, not negative.
        to: i32,
    },
    /// The expiry of the item `serial` at `at` becomes `to` (`None`: never). A bag expansion worn by
    /// `ServerBagProcess` operation 3 expires `Duration` hours after it was put on (Phase 4 Task 7,
    /// [`super::bag`]).
    SetExpiry {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// The new expiry.
        to: Option<jiff::Timestamp>,
    },
    /// The flag of the item `serial` at `at` goes from `from` to `to` (the item protection, Phase 4
    /// Task 11c, [`super::protection`]).
    SetFlag {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// The flag it carries.
        from: ItemFlag,
        /// The new flag.
        to: ItemFlag,
    },
    /// The single item `serial` at `at` becomes the item `to` (an upgrade, Phase 4 Task 11b,
    /// [`super::become_item`]): it keeps its serial, runes, expiry, rental time and test-shop mark.
    /// `from` = `to` only checks that the item is there (an upgrade that leaves it as it is).
    Become {
        /// The slot.
        at: SlotRef,
        /// The item expected there.
        serial: ItemSerial,
        /// Its item number.
        from: ItemId,
        /// The new item number.
        to: ItemId,
        /// The new duration, not negative.
        duration: i32,
        /// The new flag.
        flag: ItemFlag,
    },
}

impl ItemOp {
    /// The serial of the held item the op names, for the ops that name one by serial (not the
    /// inserts, whose serial is their own, nor a swap, which names slots).
    fn named_serial_mut(&mut self) -> Option<&mut ItemSerial> {
        match self {
            Self::Delete { serial, .. }
            | Self::Move { serial, .. }
            | Self::SetAmount { serial, .. }
            | Self::Decrement { serial, .. }
            | Self::TakeUses { serial, .. }
            | Self::SetDuration { serial, .. }
            | Self::SetExpiry { serial, .. }
            | Self::SetFlag { serial, .. }
            | Self::Become { serial, .. } => Some(serial),
            Self::Create { .. } | Self::Reinsert { .. } | Self::Swap { .. } => None,
        }
    }

    /// The slots the op reads or changes.
    fn slots(&self) -> [Option<SlotRef>; 2] {
        match *self {
            Self::Create { at, .. }
            | Self::Reinsert { at, .. }
            | Self::Delete { at, .. }
            | Self::SetAmount { at, .. }
            | Self::Decrement { at, .. }
            | Self::TakeUses { at, .. }
            | Self::SetDuration { at, .. }
            | Self::SetExpiry { at, .. }
            | Self::SetFlag { at, .. }
            | Self::Become { at, .. } => [Some(at), None],
            Self::Move { from, to, .. } => [Some(from), Some(to)],
            Self::Swap { a, b } => [Some(a), Some(b)],
        }
    }
}

/// A checked transaction. Built only by [`plan`](super::plan).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemTxn {
    id: TxnId,
    character: CharacterId,
    class: TxnClass,
    ops: Vec<ItemOp>,
    gold_delta: i64,
    /// The signed change of the gold in the account's bank (Phase 4 Task 8).
    bank_gold_delta: i64,
    /// The item protection password it creates for the account (Phase 4 Task 11c).
    seal_password: Option<PasswordHash>,
    /// The awakening it carries out (Phase 4 Task 27, [`crate::awake`]).
    awake: Option<crate::awake::Awakening>,
    /// The character service it carries out (Phase 4 Task 34, [`crate::character_service`]).
    service: Option<Box<ro_db::ServiceChange>>,
    /// The mount or pet entry it registers (Phase 4 Task 13, [`crate::animal::register`]).
    animal: Option<crate::animal::AnimalEntry>,
    /// The time it adds to the player helper (Phase 4 Task 33, [`crate::helper::item`]).
    helper: Option<ro_db::HelperCharge>,
    /// What it changes of the unlocked quest skills (Phase 5 Task 16, [`crate::quest::unlocks`]).
    skill_unlock: Option<ro_db::SkillUnlockChange>,
    /// The quest it accepts or finishes (Phase 5 Tasks 9b and 11, [`crate::quest`]).
    quest: Option<ro_db::QuestWrite>,
    /// Slots and weight it holds beside those of its ops ([`Self::holding`]).
    held_slots: BTreeSet<SlotRef>,
    held_weight: u32,
    reason: Option<EconomyReason>,
    counterpart: Counterpart,
    /// The web shop order the transaction delivers (Phase 4 Task 28).
    shop_order: Option<Box<crate::cash_shop::ShopWrite>>,
    /// The items it keeps for a buy-back, or the kept item it gives back (K319, [`crate::item_recovery`]).
    recovery: Option<Box<ro_db::RecoveryWrite>>,
    /// What it writes of the New Year pool of broken items (K412 (3), [`crate::broken_pool`]).
    broken_pool: Option<ro_db::BrokenPoolWrite>,
    /// The daily sign-in gift it gives (Phase 7 Task 27, [`crate::daily::sign_in`]).
    sign_in: Option<crate::daily::sign_in::SignInGift>,
    /// The step of the account's bingo card it carries (Phase 7 Task 29, [`crate::daily::bingo`]).
    bingo: Option<Box<ro_db::BingoWrite>>,
    /// What it writes of a reward (Phase 7 Task 7, [`crate::reward::delivery`]).
    reward: Option<Box<ro_db::RewardWrite>>,
}

impl ItemTxn {
    pub(super) fn new(
        request: (TxnId, CharacterId),
        class: TxnClass,
        ops: Vec<ItemOp>,
        gold_delta: i64,
        reason: Option<EconomyReason>,
        counterpart: Counterpart,
    ) -> Self {
        Self {
            id: request.0,
            character: request.1,
            class,
            ops,
            gold_delta,
            bank_gold_delta: 0,
            seal_password: None,
            awake: None,
            service: None,
            animal: None,
            helper: None,
            skill_unlock: None,
            quest: None,
            held_slots: BTreeSet::new(),
            held_weight: 0,
            reason,
            counterpart,
            shop_order: None,
            recovery: None,
            broken_pool: None,
            sign_in: None,
            bingo: None,
            reward: None,
        }
    }

    /// The transaction, which also keeps items for a buy-back or gives a kept item back (K319,
    /// [`crate::item_recovery`]).
    pub(crate) fn with_recovery(self, write: ro_db::RecoveryWrite) -> Self {
        Self {
            recovery: Some(Box::new(write)),
            ..self
        }
    }

    /// The items the transaction keeps, or the kept item it gives back.
    pub fn recovery(&self) -> Option<&ro_db::RecoveryWrite> {
        self.recovery.as_deref()
    }

    /// The transaction, which also puts the item a failed upgrade broke into the New Year pool, or marks the pooled
    /// item a box gives drawn (K412 (3), [`crate::broken_pool`]).
    pub(crate) fn with_broken_pool(self, write: ro_db::BrokenPoolWrite) -> Self {
        Self {
            broken_pool: Some(write),
            ..self
        }
    }

    /// What the transaction writes of the New Year pool of broken items.
    pub fn broken_pool(&self) -> Option<ro_db::BrokenPoolWrite> {
        self.broken_pool
    }

    /// The transaction, which also delivers the web shop order `delivery` (Phase 4 Task 28,
    /// [`crate::cash_shop`]).
    pub(crate) fn with_shop_order(self, write: crate::cash_shop::ShopWrite) -> Self {
        Self {
            shop_order: Some(Box::new(write)),
            ..self
        }
    }

    /// The transaction, which also writes `write` of a reward (Phase 7 Task 7): the claim of an event, or
    /// waiting lines that are delivered.
    pub(crate) fn with_reward(self, write: ro_db::RewardWrite) -> Self {
        Self {
            reward: Some(Box::new(write)),
            ..self
        }
    }

    /// What the transaction writes of a reward.
    pub fn reward(&self) -> Option<&ro_db::RewardWrite> {
        self.reward.as_deref()
    }

    /// The web shop order the transaction delivers or buys.
    pub fn shop_order(&self) -> Option<&crate::cash_shop::ShopWrite> {
        self.shop_order.as_deref()
    }

    /// An Exchange of `character` that changes no item and moves `gold_delta` gold (Phase 4 Task 28
    /// fix round 1): a web shop purchase paid with gold or Action Points, or the delivery of an order
    /// that gives only premiums or an animal. The instance checks the gold against the balance when
    /// it starts it, like every Exchange; it writes no item row.
    pub(crate) fn without_items(
        character: CharacterId,
        gold_delta: i64,
        reason: EconomyReason,
        counterpart: Counterpart,
    ) -> Self {
        Self::new(
            (TxnId::DRAFT, character),
            TxnClass::Exchange,
            Vec::new(),
            gold_delta,
            Some(reason),
            counterpart,
        )
    }

    /// The transaction with `counterpart` as its other side (a sale at a stall is planned as a trade,
    /// Phase 6 Task 16a).
    pub(crate) fn with_counterpart(self, counterpart: Counterpart) -> Self {
        Self {
            counterpart,
            ..self
        }
    }

    /// The transaction with the change `delta` of the gold in the account's bank.
    pub(super) fn with_bank_gold(self, delta: i64) -> Self {
        Self {
            bank_gold_delta: delta,
            ..self
        }
    }

    /// The transaction, which also creates the account's protection password `password`.
    pub(super) fn with_seal_password(self, password: Option<PasswordHash>) -> Self {
        Self {
            seal_password: password,
            ..self
        }
    }

    /// The transaction, which also carries out the awakening `awake` (Phase 4 Task 27).
    pub(crate) fn with_awake(self, awake: crate::awake::Awakening) -> Self {
        Self {
            awake: Some(awake),
            ..self
        }
    }

    /// The transaction, which also carries out the character service `change` (Phase 4 Task 34).
    pub(crate) fn with_service(self, change: ro_db::ServiceChange) -> Self {
        Self {
            service: Some(Box::new(change)),
            ..self
        }
    }

    /// An Exchange that carries out `change` for `character` and moves nothing: a service without a
    /// price (the job change, K208) waits for its commit like a paid one.
    pub(crate) fn of_service(character: CharacterId, change: ro_db::ServiceChange) -> Self {
        Self::new(
            (TxnId::DRAFT, character),
            TxnClass::Exchange,
            Vec::new(),
            0,
            None,
            Counterpart::None,
        )
        .with_service(change)
    }

    /// The transaction, which also registers the mount or pet entry `entry` (Phase 4 Task 13): the
    /// entry's row is inserted with the transaction and memory takes it after the commit.
    pub(crate) fn with_animal(self, entry: crate::animal::AnimalEntry) -> Self {
        Self {
            animal: Some(entry),
            ..self
        }
    }

    /// The transaction, which also adds `charge` to the player helper's time (Phase 4 Task 33).
    pub(crate) fn with_helper(self, charge: ro_db::HelperCharge) -> Self {
        Self {
            helper: Some(charge),
            ..self
        }
    }

    /// The transaction, which also changes the unlocked quest skills (Phase 5 Task 16): their rows are
    /// written with the transaction and memory follows after the commit.
    pub(crate) fn with_skill_unlock(self, change: ro_db::SkillUnlockChange) -> Self {
        Self {
            skill_unlock: Some(change),
            ..self
        }
    }

    /// The transaction, which also takes the place `gift` in the list of the daily sign-in (Phase 7
    /// Task 27).
    pub(crate) fn with_sign_in(self, gift: crate::daily::sign_in::SignInGift) -> Self {
        Self {
            sign_in: Some(gift),
            ..self
        }
    }

    /// The transaction, which also takes the step `write` of the account's bingo card (Phase 7 Task 29): the
    /// card's rows are written with the transaction and the player's copy follows after the commit.
    pub(crate) fn with_bingo(self, write: ro_db::BingoWrite) -> Self {
        Self {
            bingo: Some(Box::new(write)),
            ..self
        }
    }

    /// The transaction, which also accepts or finishes a quest (Phase 5 Tasks 9b and 11): the quest row is
    /// written with the transaction and the quest log follows after the commit.
    pub(crate) fn with_quest(self, write: ro_db::QuestWrite) -> Self {
        Self {
            quest: Some(write),
            ..self
        }
    }

    /// An Exchange of `character` that writes `write` and moves nothing: the turn-in of a quest that asks
    /// for no item and gives none.
    pub(crate) fn of_quest(character: CharacterId, write: ro_db::QuestWrite) -> Self {
        Self::new(
            (TxnId::DRAFT, character),
            TxnClass::Exchange,
            Vec::new(),
            0,
            None,
            Counterpart::None,
        )
        .with_quest(write)
    }

    /// The transaction, which while it waits also locks `slots` and reserves the weight `weight`: those of
    /// the outcome that was not rolled, so that nothing tells which one it is before the commit.
    pub(super) fn holding(self, slots: BTreeSet<SlotRef>, weight: u32) -> Self {
        Self {
            held_slots: slots,
            held_weight: weight,
            ..self
        }
    }

    /// The transaction's id ([`TxnId::DRAFT`] until the instance stamps it).
    pub fn id(&self) -> TxnId {
        self.id
    }

    /// The owner of every slot the transaction names.
    pub fn character(&self) -> CharacterId {
        self.character
    }

    /// The commit class.
    pub fn class(&self) -> TxnClass {
        self.class
    }

    /// The item changes, in order.
    pub fn ops(&self) -> &[ItemOp] {
        &self.ops
    }

    /// The signed change of carried gold.
    pub fn gold_delta(&self) -> i64 {
        self.gold_delta
    }

    /// The signed change of the gold in the account's bank.
    pub fn bank_gold_delta(&self) -> i64 {
        self.bank_gold_delta
    }

    /// The mount or pet entry the transaction registers.
    pub fn animal(&self) -> Option<crate::animal::AnimalEntry> {
        self.animal
    }

    /// The time the transaction adds to the player helper.
    pub fn helper(&self) -> Option<ro_db::HelperCharge> {
        self.helper
    }

    /// What the transaction changes of the unlocked quest skills.
    pub fn skill_unlock(&self) -> Option<&ro_db::SkillUnlockChange> {
        self.skill_unlock.as_ref()
    }

    /// The daily sign-in gift the transaction gives.
    pub fn sign_in(&self) -> Option<crate::daily::sign_in::SignInGift> {
        self.sign_in
    }

    /// The step of the bingo card the transaction takes.
    pub fn bingo(&self) -> Option<&ro_db::BingoWrite> {
        self.bingo.as_deref()
    }

    /// The quest the transaction accepts or finishes.
    pub fn quest(&self) -> Option<&ro_db::QuestWrite> {
        self.quest.as_ref()
    }

    /// The hash of the item protection password the transaction creates for the account.
    pub fn seal_password(&self) -> Option<&PasswordHash> {
        self.seal_password.as_ref()
    }

    /// The awakening the transaction carries out.
    pub fn awake(&self) -> Option<crate::awake::Awakening> {
        self.awake
    }

    /// The character service the transaction carries out.
    pub fn service(&self) -> Option<&ro_db::ServiceChange> {
        self.service.as_deref()
    }

    /// Why, for the economy log; `None` for a transaction that writes no log row (a Rearrange, a
    /// Consume of items, a swap of two bank slots, a protection).
    pub fn reason(&self) -> Option<EconomyReason> {
        self.reason
    }

    /// The other side.
    pub fn counterpart(&self) -> Counterpart {
        self.counterpart
    }

    /// Every slot the transaction reads, changes or holds: what a pending exchange locks.
    pub fn touched(&self) -> BTreeSet<SlotRef> {
        let ops = self.ops.iter().flat_map(ItemOp::slots).flatten();
        ops.chain(self.held_slots.iter().copied()).collect()
    }

    /// The weight the transaction adds through new items, grown stacks and items taken out of the bank
    /// (what a pending exchange reserves; a slot that carries no weight adds none, [`is_carried`]);
    /// `u32::MAX` when it cannot be computed, so that nothing else fits beside it. The
    /// ops are walked on a copy of `before`, so a stack an earlier op of the same transaction made
    /// is found (Task 15 review I1). At least the weight it holds ([`Self::holding`]).
    pub fn weight_in(&self, before: &Inventory, items: &ItemTable) -> u32 {
        let of = |item: ItemId, amount: u32| items.get(item).and_then(|def| weight_of(def, amount));
        let mut work = before.clone();
        // An item replaced in its slot (a removal, then a new item there) adds what it is heavier.
        let mut freed: Option<(SlotRef, u32)> = None;
        self.ops
            .iter()
            .try_fold(0u32, |sum, op| {
                let replaced = freed.take();
                let added = match *op {
                    ItemOp::Create { at, instance } | ItemOp::Reinsert { at, instance }
                        if is_carried(at) =>
                    {
                        let left = replaced
                            .filter(|(slot, _)| *slot == at)
                            .map_or(0, |(_, w)| w);
                        of(instance.item, instance.amount)?.saturating_sub(left)
                    }
                    ItemOp::Delete { at, amount, .. } if is_carried(at) => {
                        freed = Some((at, of(work.get(at)?.item, amount)?));
                        0
                    }
                    ItemOp::SetAmount { at, from, to, .. } if to > from && is_carried(at) => {
                        let item = work.get(at)?.item;
                        of(item, to)?.checked_sub(of(item, from)?)?
                    }
                    ItemOp::Become { from, to, .. } => of(to, 1)?.saturating_sub(of(from, 1)?),
                    ItemOp::Move { from, to, .. } if !is_carried(from) && is_carried(to) => {
                        let item = work.get(from)?;
                        of(item.item, item.amount)?
                    }
                    _ => 0,
                };
                work.step(op, items).ok()?;
                sum.checked_add(added)
            })
            .unwrap_or(u32::MAX)
            .max(self.held_weight)
    }

    /// Stamps the instance's id on the transaction (apply phase).
    pub(crate) fn stamp(&mut self, id: TxnId) {
        self.id = id;
    }

    /// Gives every new item ([`ItemOp::Create`]) a serial drawn from `source` (apply phase): the
    /// serials of a planned transaction are drafts until then, and a serial the database reported
    /// as taken is replaced the same way (K58). The later ops that name the new item (a second lot
    /// of the same kind filling the stack the first one made) follow it (Task 15 review I1). An
    /// item inserted again ([`ItemOp::Reinsert`]) keeps its serial. The item a recovery claim puts into the My
    /// Orders box ([`ro_db::RecoveryWrite::Claim`], F 31073) is a new item too and draws its own.
    pub(crate) fn redraw_serials(&mut self, source: &mut dyn SerialSource) {
        if let Some(ro_db::RecoveryWrite::Claim { item, .. }) = self.recovery.as_deref_mut() {
            item.serial = source.draw().0;
        }
        // Draft -> final, looked up with each op's own serial before it is replaced, so a drawn
        // serial is never mapped a second time.
        let mut drawn: Vec<(ItemSerial, ItemSerial)> = Vec::new();
        for op in &mut self.ops {
            if let ItemOp::Create { instance, .. } = op {
                let fresh = source.draw();
                drawn.retain(|(draft, _)| *draft != instance.serial);
                drawn.push((instance.serial, fresh));
                instance.serial = fresh;
            } else if let Some(serial) = op.named_serial_mut()
                && let Some((_, fresh)) = drawn.iter().find(|(draft, _)| draft == serial)
            {
                *serial = *fresh;
            }
        }
    }

    /// Whether the transaction creates a new item (it needs a serial source): in a slot of the character, or
    /// in its My Orders box for a recovery claim.
    pub fn creates(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, ItemOp::Create { .. }))
            || matches!(
                self.recovery.as_deref(),
                Some(ro_db::RecoveryWrite::Claim { .. })
            )
    }

    /// Whether the transaction inserts the existing item `serial` again ([`ItemOp::Reinsert`]).
    pub fn reinserts(&self, serial: ItemSerial) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, ItemOp::Reinsert { instance, .. } if instance.serial == serial))
    }
}
