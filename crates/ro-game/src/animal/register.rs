//! The registration of a mount or pet item (`ServerPlayerAnimalExchange(itemslot, ItemNum)`, module
//! [`super`]): the item of the inventory slot `itemslot` is used up and becomes an entry of the list
//! that ends `Duration` hours later. An emote item registers the same way, but only with an end. An item that already has an end keeps it, so a timed item never
//! becomes a lasting one (as K193 (3) for the cross exchange). A protected item may be registered:
//! it is a use (K193 (1)).
//!
//! **One transaction** (spec 11.4, K202, `docs/data/tables/character_animal.md` §3): the Exchange that
//! gives the item away (economy row `EItemDeleteOperationType::DeleteOperationShopAnimal`, [`REGISTERED`])
//! carries the entry, whose row (`game.character_animal`, the item's serial) is inserted in the same
//! database transaction; memory takes the entry after the commit. A crash before the commit keeps the
//! item, after it the entry; never both, never neither.
//!
//! Nothing the client sends is trusted (R-PROTO-7, [`plan_registration`]): the slot must lie in the
//! inventory and hold an item of the number sent, the item must be a mount or pet with its summon
//! skill, a mount must have a row of the client's mount table (`DT_MountInfoDB`, `content.mount`: the
//! client runs at that row's speed and finds no mesh without one, `0x1456B5620`), and the character
//! must not hold a living entry of the same skill already (the cast names the skill only). What the
//! official server answers a refusal with is not known: nothing is sent (guessed,
//! `docs/phase-3/guessed-values.md`).

use jiff::{SignedDuration, Timestamp};
use ro_content::Content;
use ro_protocol::facts;
use ro_util::ItemId;

use super::{AnimalEntry, AnimalKind, REGISTERED, summon_of};
use crate::effect::Effect;
use crate::item::{
    Container, Counterpart, Exchange, Give, SlotRef, TxnAction, TxnError, TxnId, TxnLimits,
    TxnNotice, TxnRequest, plan,
};
use crate::player::Player;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// Seconds per hour of an entry's `Duration` (`udp.animal.seconds_per_duration`, guessed).
const SECONDS_PER_DURATION: i64 = facts::UDP_ANIMAL_SECONDS_PER_DURATION;

/// The pieces one registration uses up: an entry is one item.
const ONE_PIECE: u32 = 1;

/// Why a registration is refused; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RegisterRefusal {
    /// `itemslot` lies outside the inventory.
    #[error("slot {0} lies outside the inventory")]
    Slot(u8),
    /// The slot holds no item.
    #[error("the slot is empty")]
    Empty,
    /// A pending exchange holds the slot.
    #[error("the slot is locked by a pending exchange")]
    Locked,
    /// The slot holds another item than `ItemNum`.
    #[error("the slot holds item {}, not {sent}", .held.0)]
    OtherItem {
        /// The item there.
        held: ItemId,
        /// `ItemNum` as sent.
        sent: i32,
    },
    /// The item is no mount or pet with a summon skill.
    #[error("item {} is no mount or pet", .0.0)]
    NotAnAnimal(ItemId),
    /// A mount the client's mount table does not hold.
    #[error("mount {} has no row of the mount table", .0.0)]
    NoMountRow(ItemId),
    /// The slot holds a stack of several pieces: an entry is one item, keyed by the item's serial,
    /// so a stack is not registered (review M-6; no shipped mount or pet stacks).
    #[error("the slot holds a stack of {0} pieces")]
    Stacked(u32),
    /// The item's time has passed, or its `Duration` gives no end.
    #[error("the item's time has passed or it has no duration")]
    NoTime,
    /// A living entry of the same summon skill is registered, or its registration waits.
    #[error("an entry of the same skill is registered or waits")]
    Registered,
    /// The planner refused the Exchange.
    #[error(transparent)]
    Txn(#[from] TxnError),
}

impl RegisterRefusal {
    /// Whether the official client never sends the request (a slot outside its inventory, another
    /// item than the slot's, an item its dialog does not take): a violation (R-SEC-3).
    pub fn is_impossible(self) -> bool {
        matches!(
            self,
            Self::Slot(_) | Self::OtherItem { .. } | Self::NotAnAnimal(_)
        )
    }
}

/// A registration that passed its checks: the slot whose item is used up and the entry it makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registration {
    /// The inventory slot of the item.
    pub from: SlotRef,
    /// The entry.
    pub entry: AnimalEntry,
}

/// `ServerPlayerAnimalExchange(slot, item_num)` of `player` (arena id `id`) at `now` (module
/// documentation): the Exchange with [`TxnNotice::Registered`], or the refusal's log line and, for
/// a request the client never sends, a violation.
pub fn register_request(
    player: &Player,
    id: PlayerId,
    slot: u8,
    item_num: i32,
    content: &Content,
    limits: &TxnLimits,
    now: Timestamp,
) -> Vec<Effect> {
    let planned = plan_registration(player, slot, item_num, content, now).and_then(|r| {
        let txn = plan(
            &player.inventory,
            player.gold,
            &content.items,
            limits,
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action: TxnAction::Exchange(Exchange {
                    receive: Vec::new(),
                    give: vec![Give {
                        at: r.from,
                        count: ONE_PIECE,
                    }],
                    gold_delta: 0,
                    reason: REGISTERED,
                    counterpart: Counterpart::None,
                }),
            },
        )?;
        Ok((txn.with_animal(r.entry), r.entry))
    });
    let refusal = match planned {
        Ok((txn, entry)) => {
            return vec![Effect::ItemTxnNoticed {
                player: id,
                txn,
                notice: TxnNotice::Registered(entry),
            }];
        }
        Err(refusal) => refusal,
    };
    tracing::debug!(
        character_id = player.character.0,
        %refusal,
        "animal registration refused"
    );
    if refusal.is_impossible() {
        vec![Effect::Violation(Violation {
            kind: ViolationKind::UnexpectedMessage,
            severity: Severity::Low,
            context: ViolationContext {
                character: Some(player.character),
                opcode: None,
                detail: "animal registration the client never sends",
            },
        })]
    } else {
        Vec::new()
    }
}

/// The checks of a registration against `player` as it is at `now` (module documentation).
///
/// # Errors
/// [`RegisterRefusal`].
pub fn plan_registration(
    player: &Player,
    slot: u8,
    item_num: i32,
    content: &Content,
    now: Timestamp,
) -> Result<Registration, RegisterRefusal> {
    let from =
        SlotRef::new(Container::Inventory, u16::from(slot)).ok_or(RegisterRefusal::Slot(slot))?;
    let held = *player.inventory.get(from).ok_or(RegisterRefusal::Empty)?;
    if held.item.0 != item_num {
        return Err(RegisterRefusal::OtherItem {
            held: held.item,
            sent: item_num,
        });
    }
    if player.inventory.is_locked(from) {
        return Err(RegisterRefusal::Locked);
    }
    if held.amount != ONE_PIECE {
        return Err(RegisterRefusal::Stacked(held.amount));
    }
    let def = content
        .items
        .get(held.item)
        .ok_or(RegisterRefusal::NotAnAnimal(held.item))?;
    let summon = summon_of(def, &content.magic).ok_or(RegisterRefusal::NotAnAnimal(held.item))?;
    if summon.kind == AnimalKind::Mount && content.mounts.speed(held.item).is_none() {
        return Err(RegisterRefusal::NoMountRow(held.item));
    }
    if super::skill_taken(player, content, summon.skill, now.as_second()) {
        return Err(RegisterRefusal::Registered);
    }
    let expires_at = match held.expires_at {
        Some(end) if end <= now => return Err(RegisterRefusal::NoTime),
        Some(end) => end,
        // Every emote item has the duration 1, while the shop sells them for 30 days with an end of their own:
        // how long one without an end would last is not known, so it is kept.
        None if summon.kind == AnimalKind::Emote => return Err(RegisterRefusal::NoTime),
        None if held.duration <= 0 => return Err(RegisterRefusal::NoTime),
        None => i64::from(held.duration)
            .checked_mul(SECONDS_PER_DURATION)
            .and_then(|seconds| now.checked_add(SignedDuration::from_secs(seconds)).ok())
            .ok_or(RegisterRefusal::NoTime)?,
    };
    Ok(Registration {
        from,
        entry: AnimalEntry {
            serial: held.serial,
            item: held.item,
            expires_at: Some(expires_at),
            flag: held.flag,
        },
    })
}
