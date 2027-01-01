//! Item transactions of the in-memory character repository, with the rules of the Postgres one
//! ([`super::super::item`]): conditional on the expected place and amount, whole or not at all,
//! the economy log rows written with the change.
//!
//! As in Postgres, the "one item per slot" rule is checked once, after every change of the
//! transaction, so two items can change places. Differences: a transaction of an unknown or
//! deleted character is a conflict (Postgres reports the foreign key), and item ids are not
//! checked against the content.
//!
//! A queued [`TxnFault`] (test support, Phase 3 Task 33) is taken by the next transaction: a
//! refusal before the commit, or a commit whose answer is lost.

use std::future::Future;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};

use super::item_ops::new_item;
pub(super) use super::item_ops::{slots_shared, step, store, stored};
use super::{BoxedGoods, Characters, MemCharacterRepo, locked};
use crate::DbError;
use crate::repo::bingo::BINGO_REFUSED;
use crate::repo::character::{BANK_CONTAINER, CharacterItem, MARKET_CLAIM_CONTAINER};
use crate::repo::economy_log::{
    EconomyLogEntry, EconomyLogRow, KIND_GOLD, KIND_ITEM, LogCounterpart,
};
use crate::repo::event_broken_item::{
    BrokenItemPool, BrokenPoolWrite, POOL_ITEM_TAKEN, PoolRow, PooledItem,
};
use crate::repo::event_run::EventRunId;
use crate::repo::identity::IdentityChange;
use crate::repo::item::{
    AWAKE_REFUSED, BANK_GOLD_REFUSED, GOLD_REFUSED, ItemRepo, ItemRepoError, ItemTxnRecord,
    NO_CHARACTER, NewItemRow, Place, SEAL_PASSWORD_EXISTS, SERVER_PLACE,
};
use crate::repo::market::ClaimReason;
use crate::repo::recoverable_item::{
    RECOVERY_BOX_FULL, RECOVERY_NOT_CLAIMABLE, RecoverableItem, RecoverableItems,
    RecoverableSource, RecoveryWrite,
};
use crate::repo::service::{
    BATTLE_POINTS_HELD, NOT_A_NATION_CHANGE, NationMapExit, SERVICE_STALE, ServiceChange,
    StoredIdentity,
};
use crate::repo::sign_in::SIGN_IN_REFUSED;

/// A fault the in-memory repository injects into one item transaction (test support for the
/// anti-dupe proof suite, Phase 3 Task 33; spec 11.4, K145). Queued with
/// [`MemCharacterRepo::inject_txn_fault`]; each item transaction takes the oldest queued fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxnFault {
    /// The database refuses the transaction before its commit: nothing is written and the answer is
    /// [`ItemRepoError::Conflict`].
    Refuse,
    /// The transaction runs as usual (written whole, or refused by its own checks), then its answer
    /// is lost as if the connection broke before it arrived: the answer is
    /// [`ItemRepoError::OutcomeUnknown`] whatever happened (Task 15 review C1).
    LoseAnswer,
}

/// The conflict of a second registration of one serial (the key of `game.character_animal`).
const ANIMAL_REGISTERED: &str = "the mount or pet is registered already";
/// The conflict of an injected refusal.
pub(super) const INJECTED_REFUSAL: &str = "injected refusal before the commit";
/// The connection error of an injected lost answer.
pub(super) const INJECTED_LOST_ANSWER: &str =
    "injected: the answer was lost after the commit was sent";

/// The My Orders box of `character` with the recovered `item` in its lowest free slot (K319, F 31073), as the
/// claim of Postgres writes it. `items` are the character's items as the transaction left them.
///
/// # Errors
/// [`ItemRepoError::SerialTaken`] for a serial that exists anywhere; [`RECOVERY_BOX_FULL`] for a full box.
fn boxed_after(
    state: &Characters,
    items: &[CharacterItem],
    character: CharacterId,
    item: &NewItemRow,
) -> Result<Vec<CharacterItem>, ItemRepoError> {
    let serial = item.serial;
    let carried = state.held.iter().chain(&state.escrowed);
    let exists = items.iter().any(|held| held.serial == serial)
        || carried
            .flat_map(|(_, held)| held)
            .any(|held| held.serial == serial)
        || state
            .banked
            .iter()
            .flat_map(|(_, held)| held)
            .any(|held| held.serial == serial);
    if exists {
        return Err(ItemRepoError::SerialTaken(serial));
    }
    let mut boxed = stored(&state.escrowed, &character);
    let (container, slots) = MARKET_CLAIM_CONTAINER;
    let slot_number = (0..slots)
        .find(|slot| {
            !boxed
                .iter()
                .any(|held| held.container == container && held.slot_number == *slot)
        })
        .ok_or(ItemRepoError::Conflict(RECOVERY_BOX_FULL))?;
    let at = Place {
        container,
        slot_number,
    };
    boxed.push(new_item(at, item));
    Ok(boxed)
}

/// The balance `gold` after `change`: a loss never below 0, a gain never above the cap (as in Postgres).
pub(super) fn gold_after(
    gold: i64,
    change: crate::repo::item::GoldChange,
) -> Result<i64, ItemRepoError> {
    let delta = change.delta.get();
    gold.checked_add(delta)
        .filter(|after| *after >= 0 && (delta < 0 || *after <= change.cap))
        .ok_or(ItemRepoError::Conflict(GOLD_REFUSED))
}

/// Appends the economy log rows of `txn` to `log`.
pub(super) fn write_log(log: &mut Vec<EconomyLogRow>, txn: &ItemTxnRecord) {
    for entry in &txn.log {
        push_log_row(log, txn.character, txn.occurred_at, txn.counterpart, entry);
    }
}

/// Appends the row of one `entry` of `character` to `log`, as `economy_log::insert` writes it.
pub(super) fn push_log_row(
    log: &mut Vec<EconomyLogRow>,
    character: CharacterId,
    occurred_at: Timestamp,
    counterpart: Option<LogCounterpart>,
    entry: &EconomyLogEntry,
) {
    let log_id = i64::try_from(log.len())
        .unwrap_or(i64::MAX)
        .saturating_add(1);
    let mut row = EconomyLogRow {
        log_id,
        occurred_at,
        character,
        kind: 0,
        reason: 0,
        item_serial: None,
        item_id: None,
        amount: None,
        gold_delta: None,
        currency_delta: None,
        counterpart_kind: counterpart.map(|c| i16::from(c.kind)),
        counterpart_id: counterpart.and_then(|c| c.id),
    };
    match *entry {
        EconomyLogEntry::Item {
            serial,
            item_id,
            amount,
            reason,
        } => {
            row.kind = KIND_ITEM;
            row.reason = reason.get();
            row.item_serial = Some(serial);
            row.item_id = Some(item_id);
            row.amount = Some(amount.get());
        }
        EconomyLogEntry::Gold { delta, reason } => {
            row.kind = KIND_GOLD;
            row.reason = reason.get();
            row.gold_delta = Some(delta.get());
        }
        EconomyLogEntry::Currency {
            currency,
            delta,
            reason,
        } => {
            row.kind = currency.kind();
            row.reason = reason.get();
            row.currency_delta = Some(delta.get());
        }
    }
    log.push(row);
}

impl MemCharacterRepo {
    /// The economy log rows written for a character, oldest first.
    pub fn economy_log(&self, character: CharacterId) -> Vec<EconomyLogRow> {
        locked(&self.state)
            .economy_log
            .iter()
            .filter(|row| row.character == character)
            .cloned()
            .collect()
    }

    /// Every economy log row, oldest first.
    pub fn all_economy_log(&self) -> Vec<EconomyLogRow> {
        locked(&self.state).economy_log.clone()
    }

    /// Queues `fault` for the next item transaction that has none (module documentation).
    pub fn inject_txn_fault(&self, fault: TxnFault) {
        locked(&self.state).faults.push_back(fault);
    }

    /// The items a character holds now, in the order they were stored (empty for an unknown id).
    pub fn held_items(&self, character: CharacterId) -> Vec<CharacterItem> {
        stored(&locked(&self.state).held, &character)
    }

    /// The items in the bank of an account, in the order they were stored (empty for an unknown id).
    pub fn bank_items(&self, account: AccountId) -> Vec<CharacterItem> {
        stored(&locked(&self.state).banked, &account)
    }

    /// The gold in the bank of an account; `None` for an unknown one.
    pub fn bank_gold(&self, account: AccountId) -> Option<i64> {
        self.accounts.bank_money(account)
    }

    /// The items of every character, in the order the characters were created.
    pub fn all_held(&self) -> Vec<(CharacterId, Vec<CharacterItem>)> {
        locked(&self.state).held.clone()
    }

    /// The gold a living character carries; `None` for an unknown or deleted one.
    pub fn gold(&self, character: CharacterId) -> Option<i64> {
        locked(&self.state)
            .rows
            .iter()
            .find(|(row, deleted)| !*deleted && row.id == character)
            .map(|(row, _)| row.gold)
    }

    fn apply_now(&self, txn: &ItemTxnRecord) -> Result<(), ItemRepoError> {
        self.apply_in(&mut locked(&self.state), txn)
    }

    /// Applies `txn` to the locked state, whole or not at all: it checks everything before it changes
    /// anything. The clan's records run it beside their own change (Phase 6 Task 3).
    pub(super) fn apply_in(
        &self,
        state: &mut Characters,
        txn: &ItemTxnRecord,
    ) -> Result<(), ItemRepoError> {
        if txn.touches_server_places() {
            return Err(ItemRepoError::Conflict(SERVER_PLACE));
        }
        let Some(row_index) = state
            .rows
            .iter()
            .position(|(row, deleted)| !*deleted && row.id == txn.character)
        else {
            return Err(ItemRepoError::Conflict(NO_CHARACTER));
        };
        let Some(account) = state.rows.get(row_index).map(|(row, _)| row.account) else {
            return Err(ItemRepoError::Conflict(NO_CHARACTER));
        };
        // The character's items and its account's bank: what the transaction may name. The container
        // of an item says whose it is.
        let mut items = stored(&state.held, &txn.character);
        items.extend(stored(&state.banked, &account));
        {
            let (held, banked) = (&state.held, &state.banked);
            // Goods on sale or in the My Orders box exist too, whoever they belong to.
            let escrowed = &state.escrowed;
            let taken = |serial: i64| {
                let others = held
                    .iter()
                    .filter(|(character, _)| *character != txn.character)
                    .flat_map(|(_, items)| items);
                let banks = banked
                    .iter()
                    .filter(|(owner, _)| *owner != account)
                    .flat_map(|(_, items)| items);
                let escrowed = escrowed.iter().flat_map(|(_, items)| items);
                others
                    .chain(banks)
                    .chain(escrowed)
                    .any(|item| item.serial == serial)
            };
            // The carried uses first, like the Postgres repository (K173 (1)).
            for carried in &txn.carried {
                step(&mut items, &carried.op(), &taken)?;
            }
            for op in &txn.ops {
                step(&mut items, op, &taken)?;
            }
        }
        // The slot key, checked once after every change (deferred in Postgres).
        if slots_shared(&items) {
            return Err(ItemRepoError::Conflict("the slot holds another item"));
        }
        let gold = match (txn.gold, state.rows.get(row_index)) {
            (Some(change), Some((row, _))) => Some(gold_after(row.gold, change)?),
            _ => None,
        };
        let bank_gold = match txn.bank_gold {
            Some(change) => {
                let delta = change.delta.get();
                Some(
                    self.accounts
                        .bank_money_after(account, delta)
                        .filter(|after| *after >= 0 && (delta < 0 || *after <= change.cap))
                        .ok_or(ItemRepoError::Conflict(BANK_GOLD_REFUSED))?,
                )
            }
            None => None,
        };
        if txn.seal_password.is_some() && self.accounts.seal_password(account).is_some() {
            return Err(ItemRepoError::Conflict(SEAL_PASSWORD_EXISTS));
        }
        let not_waiting = ItemRepoError::Conflict(crate::repo::item::ORDER_NOT_WAITING);
        let (order, bought) = match txn.shop_order.as_deref() {
            Some(crate::repo::item::ShopOrderWrite::Deliver(order)) => {
                if order.account != account.0 {
                    return Err(not_waiting);
                }
                let index = state
                    .shop_orders
                    .iter()
                    .position(|o| {
                        o.order == order.order
                            && o.account.0 == order.account
                            && o.product == order.product
                            && o.reward == order.reward
                            && o.delivered_to.is_none()
                    })
                    .ok_or(not_waiting)?;
                (Some((index, order.premiums.clone())), None)
            }
            Some(crate::repo::item::ShopOrderWrite::Purchase(order)) => {
                if order.account != account.0 {
                    return Err(not_waiting);
                }
                let points = match (order.action_points, state.rows.get(row_index)) {
                    (Some(delta), Some((row, _))) => Some(
                        i64::from(row.action_points)
                            .checked_add(delta.get())
                            .filter(|after| *after >= 0)
                            .and_then(|after| i32::try_from(after).ok())
                            .ok_or(ItemRepoError::Conflict(
                                crate::repo::item::ACTION_POINTS_REFUSED,
                            ))?,
                    ),
                    _ => None,
                };
                (None, Some((order, points)))
            }
            None => (None, None),
        };
        // The awakening, like the Postgres repository (Phase 4 Task 27).
        let awake = match (txn.awake, state.rows.get(row_index)) {
            (Some(change), Some((row, _))) => {
                let points = (change.action_points >= 0)
                    .then(|| row.action_points.checked_sub(change.action_points))
                    .flatten()
                    .filter(|left| *left >= 0);
                match points {
                    Some(left) if row.awake_level == change.from => Some((change, left)),
                    _ => return Err(ItemRepoError::Conflict(AWAKE_REFUSED)),
                }
            }
            _ => None,
        };
        // The key of `game.character_animal`: a serial is registered once.
        if let Some(animal) = &txn.animal
            && state
                .animals
                .iter()
                .any(|(_, rows)| rows.iter().any(|a| a.serial == animal.serial))
        {
            return Err(ItemRepoError::Conflict(ANIMAL_REGISTERED));
        }
        let unlocked = match &txn.skill_unlock {
            Some(change) => Some(super::quests::changed_unlocks(
                state.unlocked_skills.get(&txn.character),
                change,
            )?),
            None => None,
        };
        // The daily sign-in, like the Postgres repository (Phase 7 Task 27).
        let signed_in = match txn.sign_in {
            Some(claim) => {
                let account = state
                    .rows
                    .get(row_index)
                    .map(|(row, _)| row.account)
                    .ok_or(ItemRepoError::Conflict(SIGN_IN_REFUSED))?;
                let held = state
                    .sign_ins
                    .get(&account)
                    .and_then(|rows| rows.iter().find(|row| row.event == claim.event));
                let row = claim
                    .taken_from(held, txn.occurred_at)
                    .ok_or(ItemRepoError::Conflict(SIGN_IN_REFUSED))?;
                Some((account, row))
            }
            None => None,
        };
        // The bingo card, like the Postgres repository (Phase 7 Task 29).
        let bingo = match &txn.bingo {
            Some(write) => {
                let account = state
                    .rows
                    .get(row_index)
                    .map(|(row, _)| row.account)
                    .ok_or(ItemRepoError::Conflict(BINGO_REFUSED))?;
                let held = state.bingo.get(&account).map_or(&[][..], Vec::as_slice);
                let card = write
                    .applied_to(held)
                    .ok_or(ItemRepoError::Conflict(BINGO_REFUSED))?;
                Some((account, card))
            }
            None => None,
        };
        let stored_points = state
            .rows
            .get(row_index)
            .map_or(0, |(row, _)| row.action_points);
        let reward_points = super::rewards::check(state, txn, stored_points)?;
        let quests = match &txn.quest {
            Some(write) => Some(
                super::quests::written(state.quests.get(&txn.character), write).ok_or(
                    ItemRepoError::Conflict(crate::repo::quest_txn::QUEST_REFUSED),
                )?,
            ),
            None => None,
        };
        // K319: a claim marks an unclaimed row of the character kept in the month served and puts the item into
        // the lowest free slot of the character's My Orders box (F 31073), as Postgres does.
        let claimed = match &txn.recovery {
            Some(RecoveryWrite::Claim {
                id,
                kept_since,
                item,
            }) => {
                let index = state
                    .recoverable
                    .iter()
                    .position(|(owner, row)| {
                        *owner == txn.character
                            && row.id == *id
                            && row.claimed_at.is_none()
                            && row.kept_at >= *kept_since
                    })
                    .ok_or(ItemRepoError::Conflict(RECOVERY_NOT_CLAIMABLE))?;
                Some((
                    index,
                    boxed_after(state, &items, txn.character, item)?,
                    item.serial,
                ))
            }
            Some(RecoveryWrite::Keep(_)) | None => None,
        };
        // K412 (3): a draw marks an undrawn pooled item once, as Postgres does.
        let drawn = match txn.broken_pool {
            Some(BrokenPoolWrite::Draw { id }) => Some(
                state
                    .broken_pool
                    .iter()
                    .position(|row| row.id == id && row.drawn.is_none())
                    .ok_or(ItemRepoError::Conflict(POOL_ITEM_TAKEN))?,
            ),
            Some(BrokenPoolWrite::Pool(_)) | None => None,
        };
        // The last check, and at once its change: an identity change checks before it changes.
        let service = txn.service.as_deref();
        match service {
            Some(ServiceChange::Name { from, to }) => {
                if state.rows.get(row_index).map(|(row, _)| &row.name) != Some(from) {
                    return Err(ItemRepoError::Conflict(SERVICE_STALE));
                }
                if state.rows.iter().any(|(row, deleted)| {
                    !*deleted && row.id != txn.character && row.name.eq_ignore_ascii_case(to)
                }) {
                    return Err(ItemRepoError::NameTaken);
                }
            }
            Some(
                ServiceChange::Identity { from, change }
                | ServiceChange::Nation { from, change, .. },
            ) => {
                if matches!(service, Some(ServiceChange::Nation { .. }))
                    && !matches!(change, IdentityChange::Nation { .. })
                {
                    return Err(ItemRepoError::Conflict(NOT_A_NATION_CHANGE));
                }
                let stored = state.rows.get(row_index).map(|(row, _)| StoredIdentity {
                    nation: row.nation,
                    race: row.race,
                    class: row.class,
                });
                if stored != Some(*from) {
                    return Err(ItemRepoError::Conflict(SERVICE_STALE));
                }
                if let IdentityChange::Nation { account, .. } = change
                    && super::quests::others_have_open(
                        state,
                        *account,
                        txn.character,
                        txn.occurred_at,
                    )
                {
                    return Err(ItemRepoError::AccountQuests);
                }
                Self::change_identity_in(&self.accounts, state, change)?;
            }
            Some(ServiceChange::BattlePoints(_)) => {
                if state.rows.get(row_index).map(|(row, _)| row.loyalty) != Some(0) {
                    return Err(ItemRepoError::Conflict(BATTLE_POINTS_HELD));
                }
            }
            Some(ServiceChange::Premium(_)) | None => {}
        }
        // Nothing can fail from here on: the transaction is applied whole.
        let (banked, held) = items
            .into_iter()
            .partition(|item| item.container == BANK_CONTAINER.0);
        store(&mut state.held, txn.character, held);
        store(&mut state.banked, account, banked);
        if let Some(bank_gold) = bank_gold {
            self.accounts.set_bank_money(account, bank_gold);
        }
        if let Some(password) = &txn.seal_password {
            self.accounts.set_seal_password(account, password.clone());
        }
        if let Some(animal) = txn.animal {
            match state.animals.iter_mut().find(|(c, _)| *c == txn.character) {
                Some((_, rows)) => rows.push(animal),
                None => state.animals.push((txn.character, vec![animal])),
            }
        }
        if let Some(charge) = txn.helper {
            let held = state.helpers.entry(txn.character).or_default();
            held.magic_puppet_bought_s = held
                .magic_puppet_bought_s
                .saturating_add(charge.magic_puppet_s);
            held.power_up_bought_s = held.power_up_bought_s.saturating_add(charge.power_up_s);
        }
        if let Some(unlocked) = unlocked {
            state.unlocked_skills.insert(txn.character, unlocked);
        }
        if let Some((account, card)) = bingo {
            let cards = state.bingo.entry(account).or_default();
            cards.retain(|held| held.event != card.event);
            cards.push(card);
            cards.sort_by_key(|held| held.event);
        }
        if let Some((account, row)) = signed_in {
            let rows = state.sign_ins.entry(account).or_default();
            rows.retain(|held| held.event != row.event);
            rows.push(row);
            rows.sort_by_key(|held| held.event);
        }
        if let Some(quests) = quests {
            state.quests.insert(txn.character, quests);
        }
        if let Some(crate::repo::quest_txn::QuestWrite::Complete(done)) = &txn.quest
            && let Some(next) = done.next_spin
        {
            state.wheel_spins.insert(txn.character, next);
        }
        if let (Some(gold), Some((row, _))) = (gold, state.rows.get_mut(row_index)) {
            row.gold = gold;
        }
        if let Some((index, boxed, serial)) = claimed {
            if let Some((_, row)) = state.recoverable.get_mut(index) {
                row.claimed_at = Some(txn.occurred_at);
            }
            store(&mut state.escrowed, txn.character, boxed);
            state.boxed.push(BoxedGoods {
                owner: txn.character,
                reason: ClaimReason::Recovered,
                serial,
                at: txn.occurred_at,
            });
        }
        if let Some(RecoveryWrite::Keep(items)) = &txn.recovery {
            for kept in items {
                let id = i64::try_from(state.recoverable.len())
                    .unwrap_or(i64::MAX)
                    .saturating_add(1);
                let row = RecoverableItem {
                    id,
                    kept: kept.clone(),
                    kept_at: txn.occurred_at,
                    claimed_at: None,
                };
                state.recoverable.push((txn.character, row));
            }
        }
        match (txn.broken_pool, drawn) {
            (Some(BrokenPoolWrite::Pool(item)), _) => {
                let id = i64::try_from(state.broken_pool.len())
                    .unwrap_or(i64::MAX)
                    .saturating_add(1);
                state.broken_pool.push(PoolRow {
                    id,
                    character: txn.character,
                    item,
                    broken_at: txn.occurred_at,
                    drawn: None,
                });
            }
            (_, Some(index)) => {
                if let Some(row) = state.broken_pool.get_mut(index) {
                    row.drawn = Some((txn.occurred_at, txn.character));
                }
            }
            _ => {}
        }
        super::rewards::write(state, txn);
        if let (Some(points), Some((row, _))) = (reward_points, state.rows.get_mut(row_index)) {
            row.action_points = points;
        }
        if let Some((purchase, points)) = bought {
            if let (Some(points), Some((row, _))) = (points, state.rows.get_mut(row_index)) {
                row.action_points = points;
            }
            let pieces = purchase.rewards.iter().copied().map(Some);
            for reward in std::iter::once(None).chain(pieces) {
                let order = i64::try_from(state.shop_orders.len())
                    .unwrap_or(i64::MAX)
                    .saturating_add(1);
                state.shop_orders.push(super::MemShopOrder {
                    order,
                    account,
                    product: purchase.product,
                    reward,
                    delivered_to: None,
                });
            }
        }
        if let Some((index, premiums)) = order {
            if let Some(stored) = state.shop_orders.get_mut(index) {
                stored.delivered_to = Some(txn.character);
            }
            if let Some(premiums) = premiums {
                super::store_premiums(&mut state.premiums, account, &premiums);
            }
        }
        if let (Some((change, left)), Some((row, _))) = (awake, state.rows.get_mut(row_index)) {
            row.awake_level = change.to;
            row.experience = change.experience;
            row.action_points = left;
        }
        match service {
            Some(ServiceChange::Name { to, .. }) => {
                if let Some((row, _)) = state.rows.get_mut(row_index) {
                    row.name.clone_from(to);
                }
            }
            Some(ServiceChange::BattlePoints(points)) => {
                if let Some((row, _)) = state.rows.get_mut(row_index) {
                    row.loyalty = *points;
                }
            }
            Some(ServiceChange::Premium(save)) => {
                super::store_premiums(&mut state.premiums, account, save);
            }
            // K411 (12): the account's characters on a map of the nation it left go to the exit, as Postgres does.
            Some(ServiceChange::Nation {
                change: IdentityChange::Nation { account, .. },
                exit,
                ..
            }) => leave_nation_maps(state, *account, exit),
            Some(ServiceChange::Identity { .. } | ServiceChange::Nation { .. }) | None => {}
        }
        write_log(&mut state.economy_log, txn);
        Ok(())
    }
}

/// Puts every living character of `account` that stands on one of `exit.zones` at `exit`, its channel forgotten, as
/// Postgres does after a nation change (K411 (12); every member account of a whole clan's change, K423 (6)).
pub(super) fn leave_nation_maps(state: &mut Characters, account: AccountId, exit: &NationMapExit) {
    for (row, deleted) in &mut state.rows {
        if !*deleted && row.account == account && exit.zones.contains(&row.zone_id) {
            row.zone_id = exit.zone;
            row.channel = None;
            row.position = glam::IVec3::from_array(exit.position);
        }
    }
}

impl MemCharacterRepo {
    /// Every row of the New Year pool of broken items, in the order they were written (K412 (3)).
    pub fn broken_items(&self) -> Vec<PoolRow> {
        locked(&self.state).broken_pool.clone()
    }
}

impl BrokenItemPool for MemCharacterRepo {
    fn oldest_undrawn(
        &self,
        run: EventRunId,
    ) -> impl Future<Output = Result<Option<PooledItem>, DbError>> + Send {
        // The order of Postgres: the time it broke, then its number.
        let oldest = locked(&self.state)
            .broken_pool
            .iter()
            .filter(|row| row.item.run == run && row.drawn.is_none())
            .min_by_key(|row| (row.broken_at, row.id))
            .map(|row| PooledItem {
                id: row.id,
                pool_item_id: row.item.pool_item_id,
            });
        std::future::ready(Ok(oldest))
    }
}

impl RecoverableItems for MemCharacterRepo {
    fn kept(
        &self,
        character: CharacterId,
        source: RecoverableSource,
        kept_since: Timestamp,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<RecoverableItem>, DbError>> + Send {
        let mut rows: Vec<RecoverableItem> = locked(&self.state)
            .recoverable
            .iter()
            .filter(|(owner, row)| {
                *owner == character && row.kept.source == source && row.kept_at >= kept_since
            })
            .map(|(_, row)| row.clone())
            .collect();
        // Newest first, as Postgres orders them.
        rows.sort_by(|a, b| b.kept_at.cmp(&a.kept_at).then(b.id.cmp(&a.id)));
        rows.truncate(usize::try_from(limit).unwrap_or(0));
        async move { Ok(rows) }
    }
}

impl ItemRepo for MemCharacterRepo {
    fn apply_txn(
        &self,
        txn: &ItemTxnRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        let fault = locked(&self.state).faults.pop_front();
        let result = match fault {
            None => self.apply_now(txn),
            Some(TxnFault::Refuse) => Err(ItemRepoError::Conflict(INJECTED_REFUSAL)),
            Some(TxnFault::LoseAnswer) => {
                // Whatever the transaction did, its answer does not arrive.
                let _ = self.apply_now(txn);
                Err(ItemRepoError::OutcomeUnknown(DbError::Connect(
                    INJECTED_LOST_ANSWER.to_owned(),
                )))
            }
        };
        async move { result }
    }

    fn apply_trade(
        &self,
        trade: &crate::repo::trade::TradeRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        self.apply_trade_faulted(trade)
    }
}
