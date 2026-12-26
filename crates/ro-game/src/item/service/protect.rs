//! `Server_ProtectItem(itemslot, RequiredItemID, ProtectionPassword)` and its answer (K193 (2), K194):
//! one request locks an open item and unlocks a protected one ([`crate::item::protection`]). No fee, no
//! second item.
//!
//! **The password** belongs to the account. The first protection creates it: its hash is stored in the
//! transaction that locks that item, so both exist or neither does. Then it stays; nothing in the game
//! changes it (the account web panel does, Phase 8 Task 12). A protected item of an account without a password (nothing makes one today) is not
//! unlocked by a new password.
//!
//! **Two steps.** The request is checked here ([`ProtectRequest::check`]) and the password by the desk off
//! the tick ([`super::desk`]). When the desk answers, [`SealRequest::judged`] looks at the item again, by
//! its serial: it may have moved inside the inventory meanwhile (then it is still the item the player
//! meant), but it must not have left it nor carry another flag.
//!
//! **What the player is told** ([`refusal_text`], [`done_text`]): every operation ends with a chat line. The
//! client's window never sends the password of its last success twice (`LastpasswordValue`,
//! `docs/phase-4/RE-queue.md` Q-UP-9), so the line of a success says that one more digit at the end makes
//! it pass.

use std::time::{Duration, Instant};

use ro_content::Content;
use ro_db::PasswordHash;
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::{ItemId, ItemSerial};

use super::password::SealPassword;
use super::{
    NotNow, PROTECTION_INTERVAL, SealVerdict, admitted_after, is_kept_busy, named, planned,
};
use crate::instance::InstancePlayer;
use crate::item::protection::{is_protected, toggled};
use crate::item::request::{TxnAction, TxnError};
use crate::item::txn::ItemTxn;
use crate::item::{Container, SlotRef};
use crate::player::Player;

/// `Server_ProtectItem` as sent; an absent parameter is 0 (the engine does not send a zero).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectRequest {
    /// `itemslot`.
    pub slot: i32,
    /// `RequiredItemID`.
    pub item: ItemId,
    /// `ProtectionPassword`; `None` unless it is 4 to 10 digits.
    pub password: Option<SealPassword>,
}

impl ProtectRequest {
    /// The request of the decoded parameters; the readable password lives on in [`SealPassword`] only.
    pub fn of(params: pc::ServerProtectItemParams) -> Self {
        Self {
            slot: params.itemslot.unwrap_or(0),
            item: ItemId(params.required_item_id.unwrap_or(0)),
            password: SealPassword::from_wire(params.protection_password),
        }
    }
}

/// A protection whose password the desk is checking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SealRequest {
    /// The slot as sent, for a refusal.
    pub slot: i32,
    /// The item.
    pub item: ItemId,
    /// The object the player meant.
    pub serial: ItemSerial,
    /// The flag it carried.
    pub flag: ItemFlag,
}

/// Why an item is neither locked nor unlocked. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectRefusal {
    /// The player is busy, or an exchange holds the item.
    Busy,
    /// Too soon after the last service.
    TooSoon,
    /// The slot does not hold the item (any more).
    NoItem,
    /// The item's flag has no counterpart.
    NotProtectable,
    /// The password is not 4 to 10 digits.
    BadPassword,
    /// A new password of 10 digits: it has 4 to 9.
    NewPasswordTooLong,
    /// A protected item in an account without a password.
    NoPassword,
    /// The password is wrong; the wait before the next attempt is judged.
    WrongPassword(Duration),
    /// Too many wrong passwords: the wait left.
    Wait(Duration),
    /// The check or the database is not available.
    Unavailable,
}

impl ProtectRequest {
    /// The checks before the password (module documentation).
    ///
    /// # Errors
    /// [`ProtectRefusal`], the first that fails.
    pub fn check(
        &self,
        who: &InstancePlayer,
        now: Instant,
    ) -> Result<(SealRequest, SealPassword), ProtectRefusal> {
        let player = &who.player;
        admitted_after(who, now, PROTECTION_INTERVAL).map_err(|not_now| match not_now {
            NotNow::Busy => ProtectRefusal::Busy,
            NotNow::TooSoon(_) => ProtectRefusal::TooSoon,
        })?;
        let (_, item) = named(player, self.slot, self.item).ok_or(ProtectRefusal::NoItem)?;
        if toggled(item.flag).is_none() {
            return Err(ProtectRefusal::NotProtectable);
        }
        let password = self.password.clone().ok_or(ProtectRefusal::BadPassword)?;
        if player.seal_password.is_none() {
            if is_protected(item.flag) {
                return Err(ProtectRefusal::NoPassword);
            }
            if password.as_new().is_none() {
                return Err(ProtectRefusal::NewPasswordTooLong);
            }
        }
        let request = SealRequest {
            slot: self.slot,
            item: item.item,
            serial: item.serial,
            flag: item.flag,
        };
        Ok((request, password))
    }
}

/// A protection that was carried out, for its records ([`crate::item::TxnNotice::Protected`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectNotice {
    /// Where the item lies.
    pub at: SlotRef,
    /// The item.
    pub item: ItemId,
    /// Its flag before.
    pub from: ItemFlag,
    /// Its flag now.
    pub to: ItemFlag,
    /// The account's password was created with it.
    pub is_first: bool,
}

impl SealRequest {
    /// The transaction the desk's `verdict` leads to for the player `who` as it is at `now`.
    ///
    /// # Errors
    /// [`ProtectRefusal`]: the verdict, the player may not act any more, or the item is not what it was.
    pub fn judged(
        &self,
        who: &InstancePlayer,
        content: &Content,
        verdict: SealVerdict,
        now: Instant,
    ) -> Result<(ItemTxn, ProtectNotice), ProtectRefusal> {
        let new_password: Option<PasswordHash> = match verdict {
            SealVerdict::Correct => None,
            SealVerdict::New(hash) => Some(hash),
            SealVerdict::Wrong(wait) => return Err(ProtectRefusal::WrongPassword(wait)),
            SealVerdict::Wait(left) => return Err(ProtectRefusal::Wait(left)),
            SealVerdict::Unavailable => return Err(ProtectRefusal::Unavailable),
        };
        if is_kept_busy(who, now) {
            return Err(ProtectRefusal::Busy);
        }
        let player = &who.player;
        let at = player
            .inventory
            .find_serial(self.serial)
            .filter(|at| at.container() == Container::Inventory)
            .filter(|at| {
                player
                    .inventory
                    .get(*at)
                    .is_some_and(|item| item.item == self.item && item.flag == self.flag)
            })
            .ok_or(ProtectRefusal::NoItem)?;
        let to = toggled(self.flag).ok_or(ProtectRefusal::NotProtectable)?;
        let notice = ProtectNotice {
            at,
            item: self.item,
            from: self.flag,
            to,
            is_first: new_password.is_some(),
        };
        let action = TxnAction::Protect {
            at,
            from: self.flag,
            new_password,
        };
        planned(player, content, action)
            .map(|txn| (txn, notice))
            .map_err(|error| match error {
                TxnError::SlotLocked(_) => ProtectRefusal::Busy,
                error => {
                    tracing::error!(
                        character_id = player.character.0,
                        %error,
                        "item protection refused by the item core"
                    );
                    ProtectRefusal::Unavailable
                }
            })
    }
}

/// The chat line of a refusal (our own text, `guessed`).
pub fn refusal_text(refusal: ProtectRefusal) -> String {
    let wait = |left: Duration| {
        // Whole minutes, rounded up: the first wait is a minute.
        let minutes = left.as_secs().div_ceil(60);
        format!("Try again in {minutes} min.")
    };
    match refusal {
        ProtectRefusal::Busy => "You are busy right now!".to_owned(),
        ProtectRefusal::TooSoon => "Please wait a moment and try again.".to_owned(),
        ProtectRefusal::NoItem => "The item is no longer in that slot.".to_owned(),
        ProtectRefusal::NotProtectable => "This item cannot be protected.".to_owned(),
        ProtectRefusal::BadPassword | ProtectRefusal::NewPasswordTooLong => {
            "The item protection password has 4 to 9 digits.".to_owned()
        }
        ProtectRefusal::NoPassword => {
            "Your account has no item protection password yet. Protect another item first."
                .to_owned()
        }
        ProtectRefusal::WrongPassword(left) if left.is_zero() => {
            "Wrong item protection password.".to_owned()
        }
        ProtectRefusal::WrongPassword(left) => {
            format!("Wrong item protection password. {}", wait(left))
        }
        ProtectRefusal::Wait(left) => {
            format!("Too many wrong item protection passwords. {}", wait(left))
        }
        ProtectRefusal::Unavailable => "The item protection is not available right now.".to_owned(),
    }
}

/// The chat line of a carried-out protection (our own text, `guessed`; K194: told after every operation).
pub fn done_text(notice: &ProtectNotice) -> &'static str {
    match (notice.is_first, is_protected(notice.to)) {
        (true, _) => {
            "Your item is protected. The password you typed is now your account's item protection \
             password and cannot be changed in the game. The next time, type it with any one extra \
             digit at the end."
        }
        (false, true) => {
            "Your item is protected. The next time, type your password with any one extra digit at \
             the end, or without it if you used one now."
        }
        (false, false) => {
            "Your item is no longer protected. The next time, type your password with any one extra \
             digit at the end, or without it if you used one now."
        }
    }
}

impl Player {
    /// `Client_ProtectionItemResult` of a carried-out protection: the window shows a success, since the
    /// flags differ.
    pub fn protection_done(&self, notice: &ProtectNotice) -> pc::ClientProtectionItemResultParams {
        protection_result(
            notice.item,
            i32::from(notice.at.index()),
            (notice.from, notice.to),
        )
    }

    /// `Client_ProtectionItemResult` of a refused request for the inventory slot `slot` as sent: the flag
    /// of the item there twice (0 for an empty slot), which the window shows as a failure.
    pub fn protection_refused(
        &self,
        slot: i32,
        item: ItemId,
    ) -> pc::ClientProtectionItemResultParams {
        let flag = named(self, slot, item).map_or(ItemFlag::ItemFlagNone, |(_, held)| held.flag);
        protection_result(item, slot, (flag, flag))
    }
}

fn protection_result(
    item: ItemId,
    slot: i32,
    (old, new): (ItemFlag, ItemFlag),
) -> pc::ClientProtectionItemResultParams {
    pc::ClientProtectionItemResultParams {
        item_num: Some(item.0),
        itemslot: Some(slot),
        old_item_flag: Some(i32::from(u8::from(old))),
        new_item_flag: Some(i32::from(u8::from(new))),
    }
}
