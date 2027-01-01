//! The item services beside the upgrade (plan Phase 4 Task 11c; K193, K194): requests of the client's own
//! windows that change an item the player holds. The server bodies are stubs in the client, so the order
//! of the checks is ours; what the windows send and show is in `docs/phase-4/re-item-services.md`, the
//! guesses in `docs/phase-3/guessed-values.md` (rows "P4 T11c").
//!
//! | Request | Does | Cost | Answer |
//! |---|---|---|---|
//! | `Server_ProtectItem` ([`protect`]) | locks or unlocks an item with the account's password, or its 2FA code once it is on ([`two_factor`], K412 (2)) | none | `Client_ProtectionItemResult`, equal flags for a refusal, and a chat line |
//! | `Server_CrossExchange` ([`cross_exchange`]) | a costume becomes another one of its group | the group's price | `Client_CrossExchangeResult` with a code |
//! | `ServerChangeItem_v2` ([`combine`]) | the items of a recipe become another one, by chance | none | no record exists: a chat line |
//! | `ServerKostumRuneItem` ([`costume_rune`], Phase 4 Task 35) | a coupon gives a costume a bonus | the table's price | `ClinetKostumRuneItem` and a chat line |
//! | `Server_RecoverItem` ([`recovery`]) | a bound item becomes its free version | the list's price | no record exists: a chat line |
//!
//! **Where.** The windows open from the character bar and the main menu: no request names an NPC, so no
//! distance is checked. The recovery has no window but a GM page, so it serves a full GM only.
//!
//! **When.** The player is alive, not stunned, not busy ([`Player::is_busy`]: a stall, gathering, an
//! exchange that waits) and not changing its zone, and [`INTERVAL`] has passed since its last service
//! ([`PROTECTION_INTERVAL`] for a protection, which costs a hash check). A protection asks the first part
//! again when its password was checked.
//!
//! **How.** Every change is one Exchange of [`crate::item::txn`]: slots locked, applied and told after the
//! commit. A replaced item ([`Replacement`]) stays in its slot and keeps its duration, runes, rental time,
//! expiry and test-shop mark (K193 (3)); it is a new object with a new serial, and the economy log names
//! the old and the new one.

pub mod attempts;
pub mod combine;
pub mod costume_rune;
pub mod cross_exchange;
pub mod desk;
pub mod password;
pub mod protect;
pub mod recovery;
pub mod two_factor;

use std::time::{Duration, Instant};

use ro_protocol::enums::{ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::WriteLogFromServer;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId};

use super::planner::{Draft, check_gold, take_pieces};
use super::protection::is_protected;
use super::request::{Give, TxnAction, TxnError, TxnLimits, TxnRequest};
use super::txn::{EconomyReason, ItemOp, ItemTxn, TxnId};
use super::weight::weight_of;
use super::{Container, Inventory, ItemInstance, SlotRef};
use crate::instance::InstancePlayer;
use crate::player::{Player, RuneSlot};
use crate::punished_action::PunishedAction;
use ro_content::Content;
use ro_protocol::enums::ItemFlag;

pub use desk::{
    SealChanged, SealChanges, SealCheck, SealDesk, SealPurpose, SealVerdict, spawn_seal_desk,
    spawn_seal_desk_with_changes, spawn_seal_desk_with_totp,
};
pub use password::SealPassword;
pub use two_factor::{MemTotpLookup, TotpLookup, TotpLookupFuture, TotpSource};

/// The least time between two services of one player. The client has a text for a cross exchange asked too
/// soon, so the official server has such a limit; its length is not known (`guessed`).
pub const INTERVAL: Duration = Duration::from_secs(1);

/// The same for a protection (`guessed`): each one costs the desk one or two hash checks, and the player
/// types its password for each.
pub const PROTECTION_INTERVAL: Duration = Duration::from_secs(3);

/// A request of the item services, decoded where it arrives.
#[derive(Debug, Clone, PartialEq)]
pub enum ServiceRpc {
    /// `Server_ProtectItem`.
    Protect(protect::ProtectRequest),
    /// `Server_CrossExchange`.
    CrossExchange(social::ServerCrossExchangeParams),
    /// `ServerChangeItem_v2`.
    Combine(pawn::ServerChangeItemV2Params),
    /// `ServerKostumRuneItem` (Phase 4 Task 35).
    CostumeRune(pc::ServerKostumRuneItemParams),
    /// `Server_RecoverItem`.
    Recover(pc::ServerRecoverItemParams),
    /// `Server_CanAwakeLevelChange()`: the awakening window is asked for (Phase 4 Task 27,
    /// [`crate::awake`]).
    AwakeWindow,
    /// `Server_UpgradeAwakeLevel()` (Phase 4 Task 27, [`crate::awake`]).
    AwakeUpgrade,
    /// `NativeServerPlayerSkillQuest(OpenGuest, ItemGroup)`: the skill book is used (Phase 5 Task 16,
    /// [`crate::quest::skill`]).
    OpenSkill(pc::NativeServerPlayerSkillQuestParams),
    /// A character service (Phase 4 Task 34, [`crate::character_service`]).
    Character(crate::character_service::CharacterRequest),
    /// `Server_CraftingStart()` (Phase 4 Task 32, [`crate::craft`]).
    CraftingStart,
    /// `Server_CraftingCancel()`.
    CraftingCancel,
    /// `Server_RunCraftingExchange(CraftingExchangeInfo)`.
    CraftExchange(social::ServerRunCraftingExchangeParams),
    /// `Server_CraftingXPManupulation(cType, xpAmount, ManupulationType)`.
    CraftExperience(social::ServerCraftingXpManupulationParams),
    /// `Server_RunDismantle(DismantleAsset, SlotIndex, ItemId)`.
    Dismantle(social::ServerRunDismantleParams),
    /// `Server_PossesFishSlot(PossesObject)`.
    FishSlot(social::ServerPossesFishSlotParams),
    /// `Server_PossesObject(PossesObject)`: a gathering node.
    GatherObject(social::ServerPossesObjectParams),
}

impl ServiceRpc {
    /// What a punishment of Phase 8 Task 19 stops of it ([`PunishedAction`]); `None` = no punishment does. The
    /// crafting exchange is kind 13; starting and cancelling the crafting window, and the crafting experience the
    /// client reports, are no exchange (guessed).
    pub const fn punished_action(&self) -> Option<PunishedAction> {
        match self {
            Self::CraftExchange(_) => Some(PunishedAction::Craft),
            Self::Dismantle(_) => Some(PunishedAction::Dismantle),
            Self::FishSlot(_) => Some(PunishedAction::Fish),
            Self::GatherObject(_) => Some(PunishedAction::Gather),
            Self::Protect(_)
            | Self::CrossExchange(_)
            | Self::Combine(_)
            | Self::CostumeRune(_)
            | Self::Recover(_)
            | Self::AwakeWindow
            | Self::AwakeUpgrade
            | Self::OpenSkill(_)
            | Self::Character(_)
            | Self::CraftingStart
            | Self::CraftingCancel
            | Self::CraftExperience(_) => None,
        }
    }
}

/// Why no service is given now, whatever was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotNow {
    /// The player is dead, stunned, busy or leaving.
    Busy,
    /// The last service was less than [`INTERVAL`] ago: the time left.
    TooSoon(Duration),
}

/// Whether the player `who` may ask for a service at `now` (module documentation).
///
/// # Errors
/// [`NotNow`].
pub fn admitted(who: &InstancePlayer, now: Instant) -> Result<(), NotNow> {
    admitted_after(who, now, INTERVAL)
}

/// Whether the player `who` may ask for something that changes what it holds: alive, neither stunned nor
/// busy, and not on its way to another zone or out of the game. The one check of the item services, the
/// bags, the crafts and the registration of a mount or pet.
pub fn may_act(who: &InstancePlayer, now: Instant) -> bool {
    !is_kept_busy(who, now)
}

/// The opposite of [`may_act`].
fn is_kept_busy(who: &InstancePlayer, now: Instant) -> bool {
    let player = &who.player;
    player.is_dead()
        || player.unit.is_frozen(now)
        || player.is_busy()
        || who.transfer_pending()
        || who.is_leaving()
}

/// [`admitted`] for a service that starts `interval` after the last one at the earliest.
fn admitted_after(who: &InstancePlayer, now: Instant, interval: Duration) -> Result<(), NotNow> {
    if is_kept_busy(who, now) {
        return Err(NotNow::Busy);
    }
    let left = who
        .last_item_service_at()
        .map(|at| interval.saturating_sub(now.saturating_duration_since(at)))
        .filter(|left| *left > Duration::ZERO);
    left.map_or(Ok(()), |left| Err(NotNow::TooSoon(left)))
}

impl ServiceRpc {
    /// What to record when the request names a slot outside the inventory (R-PROTO-7, R-SEC-3); its own
    /// checks refuse it beside. `BonusItemSlot` is -1 without a Lucky Charm and is not read.
    pub(crate) fn slot_outside(&self) -> Option<&'static str> {
        use crate::character_service::CharacterRequest;
        let outside = |index: i32| inventory_slot(index).is_none();
        let byte_outside = |index: Option<u8>| index.is_some_and(|i| outside(i32::from(i)));
        let (is_outside, detail) = match self {
            Self::Protect(request) => (
                outside(request.slot),
                "item protection names a slot outside the inventory",
            ),
            Self::CrossExchange(params) => (
                byte_outside(params.itemslot),
                "cross exchange names a slot outside the inventory",
            ),
            Self::Combine(params) => (
                params.item_slot_list.iter().flatten().any(|i| outside(*i)),
                "item combine names a slot outside the inventory",
            ),
            Self::CostumeRune(params) => (
                byte_outside(params.itemslot) || byte_outside(params.scrol_slot),
                "costume enhancement names a slot outside the inventory",
            ),
            Self::Character(CharacterRequest::Coupon(params)) => (
                params.itemslot.is_some_and(outside),
                "premium coupon names a slot outside the inventory",
            ),
            _ => return None,
        };
        is_outside.then_some(detail)
    }
}

/// The inventory slot of a wire index; `None` outside the inventory.
fn inventory_slot(index: i32) -> Option<SlotRef> {
    SlotRef::new(Container::Inventory, u16::try_from(index).ok()?)
}

/// The item `item` in the inventory slot `index`, as a request names both.
fn named(player: &Player, index: i32, item: ItemId) -> Option<(SlotRef, ItemInstance)> {
    let at = inventory_slot(index)?;
    let held = player.inventory.get(at)?;
    (held.item == item).then_some((at, *held))
}

/// Whether the client's reference names the data asset `asset` (an object path, `package.object`). The
/// client always names an asset by its path, since the server gives it no NetGUID; a reference without a
/// path says nothing, and the item decides the asset anyway.
fn names_asset(reference: Option<&ObjectRef>, asset: &str) -> bool {
    let path = reference
        .and_then(|r| r.export.as_ref())
        .and_then(|export| export.path.as_ref());
    let Some(path) = path else {
        return true;
    };
    let outer = path.outer.export.as_ref().and_then(|e| e.path.as_ref());
    let package = outer.and_then(|package| package.name.to_text().ok());
    // Object names ignore case, as the engine's names do.
    match (package, path.name.to_text(), asset.rsplit_once('.')) {
        (Some(package), Ok(object), Some(named)) => {
            package.eq_ignore_ascii_case(named.0) && object.eq_ignore_ascii_case(named.1)
        }
        _ => false,
    }
}

/// The object path (`package.object`) by which the client names a data asset; `None` without one.
pub(crate) fn asset_path(reference: &ObjectRef) -> Option<String> {
    let path = reference.export.as_ref()?.path.as_ref()?;
    let package = path.outer.export.as_ref()?.path.as_ref()?;
    let (package, object) = (package.name.to_text().ok()?, path.name.to_text().ok()?);
    Some(format!("{package}.{object}"))
}

/// A single item that becomes another one in its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replacement {
    /// The slot.
    pub at: SlotRef,
    /// The new item.
    pub item: ItemId,
    /// Its flag.
    pub flag: ItemFlag,
    /// The fee, not negative.
    pub price: Gold,
    /// Why ([`EconomyReason::ItemService`]).
    pub reason: EconomyReason,
    /// Its rune slots; `None`: those of the old item.
    pub runes: Option<[RuneSlot; 4]>,
    /// The pieces of another slot the service uses up.
    pub used_up: Option<Give>,
}

/// Adds the ops of `replacement` and returns the gold change: the old item is removed and the new one is
/// made in the same slot with what the old one carried (module documentation). The removed serial ends:
/// the new item gets its own (K58).
pub(super) fn plan_replacement(
    draft: &mut Draft<'_>,
    inv: &Inventory,
    gold: Gold,
    limits: &TxnLimits,
    replacement: &Replacement,
) -> Result<i64, TxnError> {
    let Replacement { at, item, flag, .. } = *replacement;
    let delta = replacement
        .price
        .0
        .checked_neg()
        .filter(|delta| *delta <= 0)
        .ok_or(TxnError::ZeroGold)?;
    if !replacement.reason.fits(true, true, delta) {
        return Err(TxnError::ReasonMismatch);
    }
    let old = draft.held(at)?;
    if is_protected(old.flag) {
        return Err(TxnError::Protected);
    }
    let old_def = draft.def(&old)?;
    let new_def = draft.items.get(item).ok_or(TxnError::UnknownItem(item))?;
    if new_def.is_pseudo() {
        return Err(TxnError::PseudoItem(item));
    }
    if !draft.items.is_reachable(item) {
        return Err(TxnError::UnreachableItem(item));
    }
    if old_def.is_stack() || new_def.is_stack() {
        return Err(TxnError::Stackable);
    }
    let heavier = weight_of(new_def, 1)
        .zip(weight_of(old_def, 1))
        .map(|(new, old)| new.saturating_sub(old))
        .ok_or(TxnError::Overweight)?;
    if let Some(give) = replacement.used_up {
        if give.at == at {
            return Err(TxnError::SameSlot);
        }
        let piece = draft.held(give.at)?;
        if is_protected(piece.flag) {
            return Err(TxnError::Protected);
        }
        if piece.is_test_shop_item && !old.is_test_shop_item {
            return Err(TxnError::TestShopItem);
        }
        take_pieces(draft, give.at, &piece, give.count)?;
    }
    let serial = draft.draft_serial()?;
    draft.push(ItemOp::Delete {
        at,
        serial: old.serial,
        amount: old.amount,
    })?;
    draft.push(ItemOp::Create {
        at,
        instance: ItemInstance {
            serial,
            item,
            flag,
            runes: replacement.runes.unwrap_or(old.runes),
            ..old
        },
    })?;
    let after = inv
        .total_weight(draft.items)?
        .checked_add(inv.reserve().weight_in)
        .and_then(|held| held.checked_add(heavier));
    if heavier > 0 && after.is_none_or(|after| after > limits.max_weight) {
        return Err(TxnError::Overweight);
    }
    check_gold(inv, gold, limits, delta)?;
    Ok(delta)
}

/// Plans `action` for `player`.
fn planned(player: &Player, content: &Content, action: TxnAction) -> Result<ItemTxn, TxnError> {
    super::plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action,
        },
    )
}

impl Player {
    /// s2c 0x27/0x15 `write_log_from_server` with a service's text: a line of the item log, in the
    /// colour of an error when the service was refused ([`Self::bag_refusal`]). The client shows the
    /// text of message type `Green` as it is (`ClinetWriteLogFromServer` `0x14565D6E0`, default case).
    pub fn service_line(&self, text: &str, done: bool) -> WriteLogFromServer {
        if !done {
            return self.bag_refusal(text);
        }
        WriteLogFromServer {
            message_type: EPlayerStateMessageType::Green,
            log_text: text.into(),
            system_message_type: u8::from(ENativeSystemMessageType::Normal),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Item),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::FString;
    use ro_protocol::ue::{ObjectExport, ObjectPath};

    const ASSET: &str = "/Game/MMO/CloakExchange.CloakExchange";

    fn by_path(outer: ObjectRef, name: &str) -> ObjectRef {
        ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: 1,
                path: Some(ObjectPath {
                    outer,
                    name: FString::new(name),
                    network_checksum: None,
                }),
            })),
        }
    }

    #[test]
    fn an_asset_is_named_by_its_package_and_its_object() {
        let asset = |package, object| by_path(by_path(ObjectRef::new(0), package), object);
        for package in ["/Game/MMO/CloakExchange", "/game/mmo/cloakexchange"] {
            assert!(names_asset(Some(&asset(package, "CloakExchange")), ASSET));
        }
        for (package, object) in [
            ("/Game/MMO/CloakExchange", "WingExchange"),
            ("/Game/MMO/WingExchange", "CloakExchange"),
            ("/Game/MMO", "CloakExchange"),
            ("", ""),
        ] {
            let other = asset(package, object);
            assert!(!names_asset(Some(&other), ASSET), "{package}.{object}");
        }
        let alone = by_path(ObjectRef::new(0), "CloakExchange");
        assert!(
            !names_asset(Some(&alone), ASSET),
            "an object without its package"
        );
        // Nothing to compare: the item alone decides.
        assert!(names_asset(None, ASSET));
        assert!(names_asset(Some(&ObjectRef::new(0)), ASSET));
    }
}
