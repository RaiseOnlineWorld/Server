//! In-memory repositories for tests of code that needs [`AccountRepo`] / [`CharacterRepo`] (spec
//! §11.4). They follow the rules of the tables: names unique without regard to case (ASCII case
//! folding, like the `"C"` collation), the lowest free slot of four per account, one nation per
//! account, the CHECK ranges of a new character, and the check order of the Postgres repository:
//! name and values, account (`AccountMissing`), nation, name taken, slot. The character repository
//! works on a shared [`MemAccountRepo`]: the first character of an account sets its nation there.
//! Creation holds the character lock from the first check to the insert, so creations through one
//! `MemCharacterRepo` are serialised and cannot both claim a nationless account.
//!
//! The start grant (K101) is applied like the Postgres repository does: gold, loyalty and action points
//! on the character, bank money on the account's first character ever (deleted ones count), items and
//! shortcuts kept per character ([`MemCharacterRepo::items`], [`MemCharacterRepo::shortcuts`]); a serial
//! already used by another character is refused with `InvalidValue("item_serial")`, as Postgres maps its
//! primary key.
//!
//! Item transactions (`items.rs`) follow the Postgres repository: every change is conditional on
//! the expected place and amount, a transaction is applied whole or not at all, and its economy
//! log rows are kept ([`MemCharacterRepo::economy_log`]).
//!
//! **Fault injection** (the anti-dupe proof suite, Phase 3 Task 33; spec 11.4, K145): a test queues
//! [`TxnFault`]s with [`MemCharacterRepo::inject_txn_fault`]; each item transaction takes the
//! oldest one. [`TxnFault::Refuse`] is a refusal before the commit (nothing written, a conflict),
//! [`TxnFault::LoseAnswer`] a commit whose answer is lost (written whole, the outcome reported as
//! unknown). The read helpers [`MemCharacterRepo::held_items`], [`MemCharacterRepo::all_held`],
//! [`MemCharacterRepo::gold`] and [`MemCharacterRepo::all_economy_log`] show what the "database"
//! holds, so a test can compare it with the instances' memory after every tick.
//!
//! Remaining differences from Postgres: a snapshot is not range-checked (Postgres refuses values the
//! CHECKs refuse); ids are 1, 2, 3, ... per repository; a password hash is not parsed; the account
//! nation is changed only through the character repository, so two `MemCharacterRepo`s on one
//! `MemAccountRepo` do not serialise against each other; there is no transaction, so nothing can
//! fail halfway. Time comes from the injected clock (R-ARCH-8).

mod clan;
mod friend;
mod item_ops;
mod items;
mod market;
mod pieces;
mod quests;
mod rewards;
mod trade;

pub use clan::MemClanRepo;
pub use friend::MemFriendRepo;
pub use items::TxnFault;
pub use market::MemMarketRepo;

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, Clock};

use super::account::{AccountRepo, AccountRow, CreateAccountError, valid_login_name};
use super::character::{
    CharacterEntry, CharacterItem, CharacterRepo, CharacterRow, CharacterShortcut,
    CharacterSnapshot, CreateCharacterError, EQUIPMENT_CONTAINER, EquippedItemRow, ItemRune,
    NewCharacter, SLOT_COUNT, StartItem, StartShortcut, StayExit, validate_new,
};
use super::economy_log::EconomyLogRow;
use super::premium::{AccountPremium, AccountPremiumSave};
use super::profession::CharacterProfession;
use super::quest::{QuestJobError, QuestJobRecord, QuestRow, SaveReport};
use super::saved_skill::SavedSkill;
use crate::DbError;
use crate::password::PasswordHash;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock only means another test thread panicked; the data is still consistent.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Default)]
struct Accounts {
    next_id: i64,
    rows: Vec<AccountRow>,
    /// `seal_password_hash` by account.
    seal_passwords: HashMap<AccountId, PasswordHash>,
    /// `cash` by account (a column of its own in Postgres; no row = 0).
    cash: HashMap<AccountId, i64>,
}

/// The current time of the injected clock.
fn now(clock: &dyn Clock) -> Timestamp {
    Timestamp::from_millisecond(clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// Accounts in memory.
pub struct MemAccountRepo {
    clock: Arc<dyn Clock>,
    state: Mutex<Accounts>,
}

impl std::fmt::Debug for MemAccountRepo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemAccountRepo").finish_non_exhaustive()
    }
}

/// Why a nation claim failed.
enum NationClaim {
    NoAccount,
    OtherNation,
}

impl MemAccountRepo {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            state: Mutex::new(Accounts::default()),
        }
    }

    /// Checks the account's nation against `nation` without changing it.
    fn check_nation(&self, id: AccountId, nation: i32) -> Result<(), NationClaim> {
        match locked(&self.state).rows.iter().find(|r| r.id == id) {
            None => Err(NationClaim::NoAccount),
            Some(row) if row.nation.is_some_and(|n| n != nation) => Err(NationClaim::OtherNation),
            Some(_) => Ok(()),
        }
    }

    /// The account's bank money plus `amount`; `None` on overflow or for an unknown account.
    fn bank_money_after(&self, id: AccountId, amount: i64) -> Option<i64> {
        locked(&self.state)
            .rows
            .iter()
            .find(|r| r.id == id)
            .and_then(|row| row.bank_money.checked_add(amount))
    }

    /// The account's bank money; `None` for an unknown account.
    fn bank_money(&self, id: AccountId) -> Option<i64> {
        locked(&self.state)
            .rows
            .iter()
            .find(|r| r.id == id)
            .map(|row| row.bank_money)
    }

    fn set_bank_money(&self, id: AccountId, bank_money: i64) {
        if let Some(row) = locked(&self.state).rows.iter_mut().find(|r| r.id == id) {
            row.bank_money = bank_money;
        }
    }

    /// The item protection password of an account (a column of its own in Postgres; kept beside the
    /// rows here, since [`AccountRow`] is what the login reads).
    pub fn seal_password(&self, id: AccountId) -> Option<PasswordHash> {
        locked(&self.state).seal_passwords.get(&id).cloned()
    }

    fn set_seal_password(&self, id: AccountId, password: PasswordHash) {
        locked(&self.state).seal_passwords.insert(id, password);
    }

    /// The Rise Cash of an account; `None` for an unknown one.
    pub fn cash(&self, id: AccountId) -> Option<i64> {
        let state = locked(&self.state);
        state
            .rows
            .iter()
            .any(|r| r.id == id)
            .then(|| state.cash.get(&id).copied().unwrap_or(0))
    }

    /// Writes the Rise Cash of an account (a clan's record, a test).
    pub fn set_cash(&self, id: AccountId, cash: i64) {
        locked(&self.state).cash.insert(id, cash);
    }

    /// Sets the nation of an account (a GM's nation change, Phase 3 Task 32); `false` for an unknown
    /// account.
    fn set_nation(&self, id: AccountId, nation: i32) -> bool {
        match locked(&self.state).rows.iter_mut().find(|r| r.id == id) {
            Some(row) => {
                row.nation = Some(nation);
                true
            }
            None => false,
        }
    }

    /// Pauses the logins of an account until `until` (a clan nation change, K391 (2), or a test); `false` for an
    /// unknown account.
    pub fn pause_login(&self, id: AccountId, until: Timestamp) -> bool {
        match locked(&self.state).rows.iter_mut().find(|r| r.id == id) {
            Some(row) => {
                row.login_paused_until = Some(until);
                true
            }
            None => false,
        }
    }

    /// Sets the nation of an account that has none (the first character does this, like the
    /// Postgres repository).
    fn set_nation_if_none(&self, id: AccountId, nation: i32) {
        if let Some(row) = locked(&self.state).rows.iter_mut().find(|r| r.id == id)
            && row.nation.is_none()
        {
            row.nation = Some(nation);
        }
    }
}

impl MemAccountRepo {
    /// Sets the e-mail address of an account (the column has no writer in the login API; tests and
    /// operators set it). `false` for an unknown account.
    pub fn set_email(&self, id: AccountId, email: Option<String>) -> bool {
        match locked(&self.state).rows.iter_mut().find(|r| r.id == id) {
            Some(row) => {
                row.email = email;
                true
            }
            None => false,
        }
    }
}

impl MemAccountRepo {
    /// Closes an account (an operator does this by SQL). `false` for an unknown account.
    pub fn close(&self, id: AccountId) -> bool {
        match locked(&self.state).rows.iter_mut().find(|r| r.id == id) {
            Some(row) => {
                row.status = "closed".to_owned();
                true
            }
            None => false,
        }
    }
}

impl crate::repo::AccountAuthority for MemAccountRepo {
    fn set_authority(
        &self,
        login: &str,
        authority: i32,
    ) -> impl Future<Output = Result<Option<AccountId>, DbError>> + Send {
        let found = locked(&self.state)
            .rows
            .iter_mut()
            .find(|r| r.login_name.eq_ignore_ascii_case(login))
            .map(|row| {
                row.authority = authority;
                row.id
            });
        async move { Ok(found) }
    }
}

impl crate::repo::GmAuthority for MemAccountRepo {
    fn change_authority(
        &self,
        change: crate::repo::AuthorityChange,
    ) -> impl Future<Output = Result<Result<i32, crate::repo::AuthorityRefusal>, DbError>> + Send
    {
        let mut state = locked(&self.state);
        let of = |id: AccountId| state.rows.iter().find(|r| r.id == id).map(|r| r.authority);
        let judged = crate::repo::authority::judge(&change, of(change.actor), of(change.target));
        if judged.is_ok()
            && let Some(row) = state.rows.iter_mut().find(|r| r.id == change.target)
        {
            row.authority = change.authority;
        }
        async move { Ok(judged) }
    }
}

impl AccountRepo for MemAccountRepo {
    fn find_by_login(
        &self,
        login: &str,
    ) -> impl Future<Output = Result<Option<AccountRow>, DbError>> + Send {
        let found = locked(&self.state)
            .rows
            .iter()
            .find(|r| r.login_name.eq_ignore_ascii_case(login))
            .cloned();
        async move { Ok(found) }
    }

    fn create(
        &self,
        login: &str,
        password_hash: &PasswordHash,
    ) -> impl Future<Output = Result<AccountRow, CreateAccountError>> + Send {
        let result = {
            let mut state = locked(&self.state);
            if !valid_login_name(login) {
                Err(CreateAccountError::InvalidLogin)
            } else if state
                .rows
                .iter()
                .any(|r| r.login_name.eq_ignore_ascii_case(login))
            {
                Err(CreateAccountError::NameTaken)
            } else {
                state.next_id = state.next_id.saturating_add(1);
                let row = AccountRow {
                    id: AccountId(state.next_id),
                    login_name: login.to_owned(),
                    password_hash: password_hash.clone(),
                    authority: 1,
                    nation: None,
                    status: "active".to_owned(),
                    created_at: now(self.clock.as_ref()),
                    last_login_at: None,
                    bank_money: 0,
                    email: None,
                    // Postgres draws a random UUID; here one derived from the id, unique per
                    // repository like the column's key.
                    sub: format!("00000000-0000-4000-8000-{:012x}", state.next_id),
                    login_paused_until: None,
                };
                state.rows.push(row.clone());
                Ok(row)
            }
        };
        async move { result }
    }

    fn touch_login(
        &self,
        id: AccountId,
        at: Timestamp,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let result = match locked(&self.state).rows.iter_mut().find(|r| r.id == id) {
            Some(row) => {
                row.last_login_at = Some(at);
                Ok(())
            }
            None => Err(DbError::NoSuchRow("account")),
        };
        async move { result }
    }
}

/// The start items and the skill bar of a character.
type Grant = (CharacterId, Vec<StartItem>, Vec<StartShortcut>);

/// The skill bar of a character that leaves its class, as the Postgres repository writes it.
fn leave_skill_tree(
    grants: &mut [Grant],
    character: CharacterId,
    tree: Option<&super::identity::SkillTreeMapping>,
) {
    let Some((_, _, bar)) = grants.iter_mut().find(|(c, _, _)| *c == character) else {
        return;
    };
    match tree {
        Some(tree) => bar
            .iter_mut()
            .for_each(|slot| slot.magic_id = tree.counterpart(slot.magic_id)),
        None => bar.clear(),
    }
}

/// [`crate::repo::points::save`] on a stored row: the points as a difference.
fn add_points(row: &mut CharacterRow, points: &crate::repo::points::PointDelta) {
    row.loyalty = row.loyalty.saturating_add(points.battle_points).max(0);
    row.loyalty_monthly = points.monthly_after(row.loyalty_monthly, row.loyalty_period);
    row.loyalty_period = points.season_after(row.loyalty_period);
    if points.in_month() {
        let day = row.action_points_reset_day;
        let (action_points, day) = points.action_points_after(row.action_points, day);
        row.action_points = action_points;
        row.action_points_reset_day = Some(day);
    }
}

#[derive(Debug, Clone, Default)]
struct Characters {
    next_id: i64,
    /// Deleted characters stay in the list with `deleted` set; they are invisible and free their name.
    rows: Vec<(CharacterRow, bool)>,
    /// The start items and shortcuts of each created character.
    grants: Vec<Grant>,
    /// The items each character holds now: its start items, then what its item transactions made
    /// of them (`items.rs`).
    held: Vec<(CharacterId, Vec<CharacterItem>)>,
    /// The items of each account's bank (`game.inventory_slot` container 5).
    banked: Vec<(AccountId, Vec<CharacterItem>)>,
    /// The goods each character has on sale and in its My Orders box (`game.inventory_slot` containers
    /// from 100 on, Phase 6 Task 3). Only the market's records write them; a load never sees them.
    escrowed: Vec<(CharacterId, Vec<CharacterItem>)>,
    /// The saved buffs of each character (Phase 3 Task 28), replaced by a save that carries them.
    saved: Vec<(CharacterId, Vec<SavedSkill>)>,
    /// The professions of each character (Phase 4 Task 32), replaced by a save that carries them.
    professions: Vec<(CharacterId, Vec<CharacterProfession>)>,
    /// The premiums of each account (Phase 4 Task 14), written by a save that carries them.
    premiums: Vec<(AccountId, Vec<AccountPremium>)>,
    /// The punishments (Phase 6 Task 19); tests write them.
    punishments: Vec<crate::repo::moderation::PunishmentRow>,
    /// The registered mounts and pets of each character (Phase 4 Task 13), written by the item
    /// transactions that register them.
    pub(super) animals: Vec<(CharacterId, Vec<crate::repo::animal::CharacterAnimal>)>,
    /// The player helper's time of each character (Phase 4 Task 33).
    pub(super) helpers: std::collections::HashMap<CharacterId, super::helper::CharacterHelper>,
    /// The places of each account in the daily sign-in lists (Phase 7 Task 27).
    pub(super) sign_ins: std::collections::HashMap<AccountId, Vec<super::sign_in::AccountSignIn>>,
    /// The bingo cards of each account (Phase 7 Task 29).
    pub(super) bingo: std::collections::HashMap<AccountId, Vec<super::bingo::StoredBingoCard>>,
    /// The auto-loot filter of each character that set one (Phase 4 Task 35), written by a save.
    auto_loot: Vec<(CharacterId, crate::repo::auto_loot::CharacterAutoLoot)>,
    /// The quest rows of each character (Phase 5 Task 8, `quests.rs`).
    quests: HashMap<CharacterId, std::collections::BTreeMap<ro_util::QuestId, QuestRow>>,
    /// The last daily quest reset of each character and of each account (Phase 5 Task 13).
    quest_resets: HashMap<CharacterId, jiff::Timestamp>,
    account_quest_resets: HashMap<AccountId, jiff::Timestamp>,
    /// The quest skills each character has unlocked (Phase 5 Task 16), written by the item transactions.
    unlocked_skills: HashMap<
        CharacterId,
        std::collections::BTreeMap<i32, crate::repo::skill_unlock::SkillUnlockSource>,
    >,
    /// The earliest next spin of the quest wheel of each character that spun it (Phase 5 Task 14).
    wheel_spins: HashMap<CharacterId, jiff::Timestamp>,
    /// The economy log rows the item transactions and the creations (a gift, P9-306) wrote, oldest
    /// first.
    economy_log: Vec<EconomyLogRow>,
    /// The stored world route of a character and the zone it was drawn for (K123).
    routes: Vec<(CharacterId, String, i32)>,
    /// The faults the next item transactions take, oldest first (`items.rs`).
    faults: VecDeque<TxnFault>,
    /// The web shop orders the tests placed (Phase 4 Task 28).
    shop_orders: Vec<MemShopOrder>,
    /// The kept items of every character, in the order they were kept (K319): the row's id is its place
    /// in the list, from 1.
    pub(super) recoverable: Vec<(CharacterId, super::recoverable_item::RecoverableItem)>,
    /// The New Year pool of broken items (K412 (3)), in the order the rows were written: a row's id is its place
    /// in the list, from 1. The occurrence is not checked (Postgres checks its foreign key).
    pub(super) broken_pool: Vec<super::event_broken_item::PoolRow>,
    /// The box entries an item transaction wrote (a recovered item, K319 and F 31073) that the market
    /// repository has not taken over yet: their goods lie in `escrowed` already ([`BoxedGoods`]).
    pub(super) boxed: Vec<BoxedGoods>,
    /// The claims and the waiting lines of rewards (Phase 7 Task 7, `rewards.rs`).
    rewards: rewards::MemRewards,
}

/// An entry of a My Orders box that an item transaction wrote: the claim of a kept item puts the item into the
/// box (K319, official forum F 31073). Its goods lie in the characters' `escrowed` items at once; the market repository
/// ([`MemMarketRepo`]) makes it an entry of its own at its next record or read, as Postgres has the entry in the
/// same transaction.
#[derive(Debug, Clone)]
pub(super) struct BoxedGoods {
    /// Whose box.
    pub(super) owner: CharacterId,
    /// Why it waits there.
    pub(super) reason: super::market::ClaimReason,
    /// The item in container 101.
    pub(super) serial: i64,
    /// When it arrived.
    pub(super) at: jiff::Timestamp,
}

/// A web shop order in memory (Phase 4 Task 28): what a delivery checks and marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MemShopOrder {
    pub(crate) order: i64,
    pub(crate) account: AccountId,
    pub(crate) product: i32,
    /// The item of a premium's free piece.
    pub(crate) reward: Option<i32>,
    pub(crate) delivered_to: Option<CharacterId>,
}

/// Characters in memory.
pub struct MemCharacterRepo {
    accounts: Arc<MemAccountRepo>,
    clock: Arc<dyn Clock>,
    state: Mutex<Characters>,
}

impl std::fmt::Debug for MemCharacterRepo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemCharacterRepo").finish_non_exhaustive()
    }
}

impl MemCharacterRepo {
    /// [`CharacterRepo::change_identity`] at once, as the Postgres repository's transaction: a
    /// character without a counterpart refuses the whole change. The `content.class_start` keys are
    /// the database's; the memory repository applies what it is given.
    fn change_identity_now(
        &self,
        change: &super::identity::IdentityChange,
    ) -> Result<Vec<super::identity::CharacterIdentity>, super::identity::IdentityError> {
        Self::change_identity_in(&self.accounts, &mut locked(&self.state), change)
    }

    /// [`Self::change_identity_now`] on the locked state: it checks everything before it changes
    /// anything.
    fn change_identity_in(
        accounts: &MemAccountRepo,
        state: &mut Characters,
        change: &super::identity::IdentityChange,
    ) -> Result<Vec<super::identity::CharacterIdentity>, super::identity::IdentityError> {
        use super::identity::{CharacterIdentity, IdentityChange, IdentityError};
        match change {
            IdentityChange::Character {
                character,
                race,
                class,
                points,
            } => {
                let (row, _) = state
                    .rows
                    .iter_mut()
                    .find(|(r, deleted)| !*deleted && r.id == *character)
                    .ok_or(DbError::NoSuchRow("character"))?;
                row.race = *race;
                row.class = *class;
                let nation = row.nation;
                if let Some(points) = points {
                    [
                        row.strength,
                        row.stamina,
                        row.dexterity,
                        row.intelligence,
                        row.charisma,
                    ] = points.stats;
                    row.stat_points = points.stat_points;
                    row.skill_points = Default::default();
                    if let Some(free) = row.skill_points.first_mut() {
                        *free = points.skill_points;
                    }
                    leave_skill_tree(&mut state.grants, *character, None);
                }
                Ok(vec![CharacterIdentity {
                    character: *character,
                    nation,
                    race: *race,
                    class: *class,
                    left_clan: None,
                }])
            }
            IdentityChange::Nation {
                account,
                nation,
                races,
                trees,
            } => {
                let mut changed = Vec::new();
                for (row, _) in state.rows.iter().filter(|(r, _)| r.account == *account) {
                    let to = races
                        .iter()
                        .find(|m| m.from == row.race)
                        .ok_or(IdentityError::NoCounterpart(row.id))?;
                    // The character repository in memory knows no clans ([`super::MemClanRepo`] keeps
                    // its own): nobody leaves one here.
                    changed.push(CharacterIdentity {
                        character: row.id,
                        nation: *nation,
                        race: to.race,
                        class: to.class,
                        left_clan: None,
                    });
                }
                if !accounts.set_nation(*account, *nation) {
                    return Err(DbError::NoSuchRow("account").into());
                }
                for (row, _) in state.rows.iter_mut().filter(|(r, _)| r.account == *account) {
                    if let Some(to) = changed.iter().find(|c| c.character == row.id) {
                        let tree = trees.iter().find(|tree| tree.class == row.class);
                        leave_skill_tree(&mut state.grants, row.id, tree);
                        row.nation = to.nation;
                        row.race = to.race;
                        row.class = to.class;
                    }
                }
                changed.sort_by_key(|c| c.character.0);
                Ok(changed)
            }
        }
    }

    /// `accounts` is the repository whose accounts own the characters: a new character checks and
    /// sets the account's nation there.
    pub fn new(accounts: Arc<MemAccountRepo>, clock: Arc<dyn Clock>) -> Self {
        Self {
            accounts,
            clock,
            state: Mutex::new(Characters::default()),
        }
    }

    /// The start items given to a character at its creation (empty for an unknown id).
    pub fn items(&self, id: CharacterId) -> Vec<StartItem> {
        locked(&self.state)
            .grants
            .iter()
            .find(|(c, _, _)| *c == id)
            .map(|(_, items, _)| items.clone())
            .unwrap_or_default()
    }

    /// Stores the unlock of `magic_id` for `character`, as a finished skill quest or skill book writes it
    /// (`game.character_skill_quest`, K228, K295), paid with the first way (Phase 5 Task 16). A second unlock of
    /// the same skill changes nothing.
    pub fn unlock_skill(&self, character: CharacterId, magic_id: i32) {
        locked(&self.state)
            .unlocked_skills
            .entry(character)
            .or_default()
            .entry(magic_id)
            .or_insert(crate::repo::skill_unlock::SkillUnlockSource::PrimaryCost);
    }

    /// The player helper's time of a character (all zero for an unknown one).
    pub fn helper(&self, character: CharacterId) -> super::helper::CharacterHelper {
        locked(&self.state)
            .helpers
            .get(&character)
            .copied()
            .unwrap_or_default()
    }

    /// The bingo cards of an account, by event (empty for an unknown one).
    pub fn bingo(&self, account: AccountId) -> Vec<super::bingo::StoredBingoCard> {
        locked(&self.state)
            .bingo
            .get(&account)
            .cloned()
            .unwrap_or_default()
    }

    /// The places of an account in the daily sign-in lists, by event (empty for an unknown one).
    pub fn sign_ins(&self, account: AccountId) -> Vec<super::sign_in::AccountSignIn> {
        locked(&self.state)
            .sign_ins
            .get(&account)
            .cloned()
            .unwrap_or_default()
    }

    /// The premiums of an account, by kind and server (empty for an unknown one).
    pub fn premiums(&self, account: AccountId) -> Vec<AccountPremium> {
        locked(&self.state)
            .premiums
            .iter()
            .find(|(a, _)| *a == account)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default()
    }

    /// Stores a punishment as a GM's order would (for tests).
    pub fn punish(&self, row: crate::repo::moderation::PunishmentRow) {
        locked(&self.state).punishments.push(row);
    }

    /// Takes every punishment away (for tests).
    pub fn pardon(&self) {
        locked(&self.state).punishments.clear();
    }

    fn punishments_of(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> Vec<crate::repo::moderation::PunishmentRow> {
        use crate::repo::moderation::PunishmentOwner;
        let state = locked(&self.state);
        let rows = state.punishments.iter().filter(|row| match row.owner {
            PunishmentOwner::Account(owner) => owner == account,
            PunishmentOwner::Character(owner) => Some(owner) == character,
        });
        rows.copied().collect()
    }

    /// Places the waiting web shop order `order` of `account` for `product` (Phase 4 Task 28).
    pub fn add_shop_order(&self, order: i64, account: AccountId, product: i32) {
        locked(&self.state).shop_orders.push(MemShopOrder {
            order,
            account,
            product,
            reward: None,
            delivered_to: None,
        });
    }

    /// The character the web shop order `order` was delivered to; `None` while it waits (or for
    /// an unknown order).
    pub fn shop_order_delivered_to(&self, order: i64) -> Option<CharacterId> {
        locked(&self.state)
            .shop_orders
            .iter()
            .find(|o| o.order == order)
            .and_then(|o| o.delivered_to)
    }

    /// Writes premiums of `account` as if they were stored before (a purchase, for tests).
    pub fn set_premiums(&self, account: AccountId, save: &AccountPremiumSave) {
        store_premiums(&mut locked(&self.state).premiums, account, save);
    }

    /// The registered mounts and pets of a character, in the order they were registered.
    pub fn animals(&self, id: CharacterId) -> Vec<crate::repo::animal::CharacterAnimal> {
        locked(&self.state)
            .animals
            .iter()
            .find(|(c, _)| *c == id)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default()
    }

    /// The auto-loot filter of a character, as its last save that carried one wrote it.
    pub fn auto_loot(&self, id: CharacterId) -> Option<crate::repo::auto_loot::CharacterAutoLoot> {
        locked(&self.state)
            .auto_loot
            .iter()
            .find(|(c, _)| *c == id)
            .map(|(_, filter)| filter.clone())
    }

    /// The professions of a character, as its last save that carried them wrote them (empty for an
    /// unknown id).
    pub fn professions(&self, id: CharacterId) -> Vec<CharacterProfession> {
        locked(&self.state)
            .professions
            .iter()
            .find(|(c, _)| *c == id)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default()
    }

    /// The saved buffs of a character, as its last save that carried them wrote them (empty for an
    /// unknown id).
    pub fn saved_skills(&self, id: CharacterId) -> Vec<SavedSkill> {
        locked(&self.state)
            .saved
            .iter()
            .find(|(c, _)| *c == id)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default()
    }

    /// The skill bar shortcuts of a character: given at its creation, replaced by a save that carries
    /// a bar (empty for an unknown id).
    pub fn shortcuts(&self, id: CharacterId) -> Vec<StartShortcut> {
        locked(&self.state)
            .grants
            .iter()
            .find(|(c, _, _)| *c == id)
            .map(|(_, _, shortcuts)| shortcuts.clone())
            .unwrap_or_default()
    }

    /// Marks a character deleted; its name and slot are free at once (K68). `false` if there is no
    /// living character with this id.
    pub fn delete(&self, id: CharacterId) -> bool {
        match locked(&self.state)
            .rows
            .iter_mut()
            .find(|(r, deleted)| r.id == id && !*deleted)
        {
            Some((_, deleted)) => {
                *deleted = true;
                true
            }
            None => false,
        }
    }
}

impl CharacterRepo for MemCharacterRepo {
    fn add_points(
        &self,
        character: CharacterId,
        points: &crate::repo::points::PointDelta,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let mut state = locked(&self.state);
        let result = if points.is_empty() {
            Ok(())
        } else {
            match state
                .rows
                .iter_mut()
                .find(|(row, deleted)| !*deleted && row.id == character)
            {
                Some((row, _)) => {
                    add_points(row, points);
                    Ok(())
                }
                None => Err(DbError::NoSuchRow("character")),
            }
        };
        std::future::ready(result)
    }

    fn end_detached_stay(
        &self,
        character: CharacterId,
        points: &crate::repo::points::PointDelta,
        exit: Option<&StayExit>,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let mut state = locked(&self.state);
        let row = state
            .rows
            .iter_mut()
            .find(|(row, deleted)| !*deleted && row.id == character);
        let result = match row {
            Some((row, _)) => {
                if !points.is_empty() {
                    add_points(row, points);
                }
                if let Some(exit) = exit {
                    row.zone_id = exit.zone_id;
                    row.channel = exit.channel;
                    if let Some(position) = exit.position {
                        row.position = position.as_ivec3();
                    }
                }
                Ok(())
            }
            None => Err(DbError::NoSuchRow("character")),
        };
        std::future::ready(result)
    }

    fn world_route(
        &self,
        id: CharacterId,
        fresh: &str,
    ) -> impl Future<Output = Result<String, DbError>> + Send {
        let result = (|| {
            let mut state = locked(&self.state);
            let zone = state
                .rows
                .iter()
                .find(|(r, deleted)| r.id == id && !*deleted)
                .map(|(r, _)| r.zone_id)
                .ok_or(DbError::NoSuchRow("character"))?;
            if let Some((_, route, _)) = state
                .routes
                .iter()
                .find(|(c, _, drawn_for)| *c == id && *drawn_for == zone)
            {
                return Ok(route.clone());
            }
            if fresh.len() != 64
                || !fresh
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(DbError::StoredValue("world_route"));
            }
            state.routes.retain(|(c, _, _)| *c != id);
            state.routes.push((id, fresh.to_owned(), zone));
            Ok(fresh.to_owned())
        })();
        async move { result }
    }

    fn list(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<CharacterRow>, DbError>> + Send {
        let mut rows: Vec<CharacterRow> = locked(&self.state)
            .rows
            .iter()
            .filter(|(r, deleted)| !*deleted && r.account == account)
            .map(|(r, _)| r.clone())
            .collect();
        rows.sort_by_key(|r| r.slot);
        async move { Ok(rows) }
    }

    fn equipped_items(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<EquippedItemRow>, DbError>> + Send {
        let state = locked(&self.state);
        let living: Vec<CharacterId> = state
            .rows
            .iter()
            .filter(|(r, deleted)| !*deleted && r.account == account)
            .map(|(r, _)| r.id)
            .collect();
        let mut out: Vec<EquippedItemRow> = state
            .held
            .iter()
            .filter(|(c, _)| living.contains(c))
            .flat_map(|(c, items)| {
                items
                    .iter()
                    .filter(|i| i.container == EQUIPMENT_CONTAINER)
                    .map(|i| EquippedItemRow {
                        character: *c,
                        item_id: i.item_id,
                        slot_number: i.slot_number,
                    })
            })
            .collect();
        drop(state);
        out.sort_by_key(|r| (r.character, r.slot_number));
        async move { Ok(out) }
    }

    fn create(
        &self,
        new: &NewCharacter,
    ) -> impl Future<Output = Result<CharacterRow, CreateCharacterError>> + Send {
        let result = (|| {
            validate_new(new)?;
            // Held until the insert: the nation check and the nation claim are one step.
            let mut state = locked(&self.state);
            self.accounts
                .check_nation(new.account, new.nation)
                .map_err(|e| match e {
                    NationClaim::NoAccount => CreateCharacterError::AccountMissing,
                    NationClaim::OtherNation => CreateCharacterError::NationMismatch,
                })?;
            let living: Vec<&CharacterRow> = state
                .rows
                .iter()
                .filter(|(_, deleted)| !*deleted)
                .map(|(r, _)| r)
                .collect();
            if living
                .iter()
                .any(|r| r.name.eq_ignore_ascii_case(&new.name))
            {
                return Err(CreateCharacterError::NameTaken);
            }
            let slot = (0..SLOT_COUNT)
                .find(|s| {
                    !living
                        .iter()
                        .any(|r| r.account == new.account && r.slot == *s)
                })
                .ok_or(CreateCharacterError::SlotTaken)?;
            // The account's first character ever, deleted ones included (K101).
            let first_character = !state.rows.iter().any(|(r, _)| r.account == new.account);
            let bank_money = if first_character {
                Some(
                    self.accounts
                        .bank_money_after(new.account, new.start.bank_money)
                        .ok_or(CreateCharacterError::InvalidValue("bank_money"))?,
                )
            } else {
                None
            };
            if new.start.items.iter().any(|item| {
                let held = state.held.iter().flat_map(|(_, items)| items);
                let banked = state.banked.iter().flat_map(|(_, items)| items);
                let escrowed = state.escrowed.iter().flat_map(|(_, items)| items);
                held.chain(banked)
                    .chain(escrowed)
                    .any(|i| i.serial == item.serial)
            }) {
                return Err(CreateCharacterError::InvalidValue("item_serial"));
            }
            self.accounts.set_nation_if_none(new.account, new.nation);
            if let Some(bank_money) = bank_money {
                self.accounts.set_bank_money(new.account, bank_money);
            }
            state.next_id = state.next_id.saturating_add(1);
            let row = row_from_new(
                CharacterId(state.next_id),
                slot,
                new,
                now(self.clock.as_ref()),
            );
            let held = new
                .start
                .items
                .iter()
                .map(|item| stored_item(item, row.created_at))
                .collect::<Result<Vec<_>, DbError>>()?;
            state.rows.push((row.clone(), false));
            // The gift's log rows (P9-306), as the Postgres repository writes them.
            for entry in &new.start.gift_log() {
                items::push_log_row(&mut state.economy_log, row.id, row.created_at, None, entry);
            }
            state
                .grants
                .push((row.id, new.start.items.clone(), new.start.shortcuts.clone()));
            state.held.push((row.id, held));
            Ok(row)
        })();
        async move { result }
    }

    fn load(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterRow>, DbError>> + Send {
        let found = locked(&self.state)
            .rows
            .iter()
            .find(|(r, deleted)| !*deleted && r.id == id)
            .map(|(r, _)| r.clone());
        async move { Ok(found) }
    }

    fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> impl Future<Output = Result<Vec<crate::repo::moderation::PunishmentRow>, DbError>> + Send
    {
        std::future::ready(Ok(self.punishments_of(account, character)))
    }

    fn load_entry(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterEntry>, DbError>> + Send {
        let found = locked(&self.state)
            .rows
            .iter()
            .find(|(r, deleted)| !*deleted && r.id == id)
            .map(|(r, _)| r.clone());
        let result = found
            .map(|row| {
                let bank_money = self
                    .accounts
                    .bank_money(row.account)
                    .ok_or(DbError::NoSuchRow("account"))?;
                let seal_password = self.accounts.seal_password(row.account);
                let items = self.stored_items(&row)?;
                let mut shortcuts: Vec<CharacterShortcut> = self
                    .shortcuts(row.id)
                    .into_iter()
                    .map(|s| CharacterShortcut {
                        bar: s.bar,
                        slot: s.slot,
                        magic_id: s.magic_id,
                    })
                    .collect();
                shortcuts.sort_by_key(|s| (s.bar, s.slot));
                let premiums = self.premiums(row.account);
                let punishments = self.punishments_of(row.account, Some(row.id));
                let mut saved_skills = self.saved_skills(row.id);
                saved_skills.sort_by_key(|s| s.magic_id);
                let mut professions = self.professions(row.id);
                professions.sort_by_key(|p| p.crafting_type);
                let animals = self.animals(row.id);
                let helper = self.helper(row.id);
                let auto_loot = self.auto_loot(row.id);
                let quests = self.quests(row.id);
                for quest in &quests {
                    super::quest::checked(quest.clone())?;
                }
                let quest_resets = self.quest_resets(row.id, row.account);
                let unlocked_skills = self.unlocked_skills(row.id);
                let sign_ins = self.sign_ins(row.account);
                let bingo = self.bingo(row.account);
                let next_wheel_spin = self.next_wheel_spin(row.id);
                Ok(CharacterEntry {
                    row,
                    bank_money,
                    seal_password,
                    premiums,
                    punishments,
                    items,
                    shortcuts,
                    saved_skills,
                    professions,
                    animals,
                    helper,
                    auto_loot,
                    quests,
                    quest_resets,
                    unlocked_skills,
                    sign_ins,
                    bingo,
                    next_wheel_spin,
                })
            })
            .transpose();
        async move { result }
    }

    fn change_identity(
        &self,
        change: &super::identity::IdentityChange,
    ) -> impl Future<
        Output = Result<Vec<super::identity::CharacterIdentity>, super::identity::IdentityError>,
    > + Send {
        let result = self.change_identity_now(change);
        std::future::ready(result)
    }

    fn run_quest_job(
        &self,
        job: &QuestJobRecord,
    ) -> impl Future<Output = Result<(), QuestJobError>> + Send {
        std::future::ready(self.run_quest_job_now(job))
    }

    fn save_snapshot(
        &self,
        s: &CharacterSnapshot,
    ) -> impl Future<Output = Result<SaveReport, DbError>> + Send {
        let mut state = locked(&self.state);
        let result = match state
            .rows
            .iter_mut()
            .find(|(r, deleted)| !*deleted && r.id == s.id)
        {
            Some((row, _)) => {
                row.zone_id = s.zone_id;
                row.channel = s.channel;
                row.hides_equipment_info =
                    s.hides_equipment_info.unwrap_or(row.hides_equipment_info);
                row.position = s.position.as_ivec3();
                row.rotation_yaw = s.rotation_yaw;
                // Level and experience only when the save writes them (P9-481), the experience only where the
                // stored awake level is still the save's (Phase 4 Task 27 review C1), like the Postgres save;
                // the awake level is never written by a save.
                if s.writes_level_and_experience {
                    row.level = s.level;
                    if s.progress.is_none_or(|p| p.awake_level == row.awake_level) {
                        row.experience = s.experience;
                    }
                }
                row.health = s.health;
                row.mana = s.mana;
                // Gold is not part of a save: only item transactions write it.
                row.appearance = s.appearance.clone();
                row.game_total_seconds = s.game_total_seconds;
                row.logged_out_at = s.logged_out_at;
                // The stats and points only where the stored class is still the save's, like Postgres
                // (Phase 4 Task 34).
                if let Some(p) = s.progress.as_ref().filter(|p| p.class == row.class) {
                    row.strength = p.strength;
                    row.stamina = p.stamina;
                    row.dexterity = p.dexterity;
                    row.intelligence = p.intelligence;
                    row.charisma = p.charisma;
                    row.stat_points = p.stat_points;
                    row.skill_points = p.skill_points;
                }
                // The points as a difference, like Postgres.
                if let Some(points) = &s.points {
                    add_points(row, points);
                }
                Ok(())
            }
            None => Err(DbError::NoSuchRow("character")),
        };
        if result.is_ok() && !s.settled_rewards.is_empty() {
            let wrote_experience = s.writes_level_and_experience
                && state.rows.iter().any(|(row, _)| {
                    row.id == s.id && s.progress.is_none_or(|p| p.awake_level == row.awake_level)
                });
            rewards::settle(&mut state, s.id, &s.settled_rewards, wrote_experience);
        }
        // The skill bar replaces the character's rows, like the Postgres save (the table's CHECKs
        // are not repeated here: the game refuses a bad bar before it reaches a save), where the stored
        // class is still the save's.
        let keeps_class = s.progress.as_ref().is_none_or(|p| {
            let mut rows = state.rows.iter();
            rows.any(|(row, _)| row.id == s.id && row.class == p.class)
        });
        if result.is_ok()
            && keeps_class
            && let Some(shortcuts) = &s.shortcuts
        {
            let stored: Vec<StartShortcut> = shortcuts
                .iter()
                .map(|c| StartShortcut {
                    bar: c.bar,
                    slot: c.slot,
                    magic_id: c.magic_id,
                })
                .collect();
            match state.grants.iter_mut().find(|(c, _, _)| *c == s.id) {
                Some((_, _, bar)) => *bar = stored,
                None => state.grants.push((s.id, Vec::new(), stored)),
            }
        }
        if result.is_ok()
            && let Some(filter) = &s.auto_loot
        {
            state.auto_loot.retain(|(c, _)| *c != s.id);
            state.auto_loot.push((s.id, filter.clone()));
        }
        // The item durations, where the character still holds the item, like the Postgres save
        // (K171 (1)).
        if result.is_ok()
            && !s.item_durations.is_empty()
            && let Some((_, held)) = state.held.iter_mut().find(|(c, _)| *c == s.id)
        {
            for set in &s.item_durations {
                if let Some(item) = held.iter_mut().find(|i| i.serial == set.serial) {
                    item.duration = set.duration;
                }
            }
        }
        // The rune flags, where the character still holds the item, like the Postgres save (Phase 4
        // Task 27).
        if result.is_ok()
            && !s.item_rune_flags.is_empty()
            && let Some((_, held)) = state.held.iter_mut().find(|(c, _)| *c == s.id)
        {
            for set in &s.item_rune_flags {
                if let Some(item) = held.iter_mut().find(|i| i.serial == set.serial) {
                    for (rune, flag) in item.runes.iter_mut().zip(set.flags) {
                        rune.flag = flag;
                    }
                }
            }
        }
        // The pieces used in memory, relative to the stored amounts, like the Postgres save
        // (K173 (1)): a decrement that does not fit takes nothing.
        if result.is_ok()
            && !s.item_decrements.is_empty()
            && let Some((_, held)) = state.held.iter_mut().find(|(c, _)| *c == s.id)
        {
            for d in &s.item_decrements {
                let Some(index) = held.iter().position(|i| {
                    i.serial == d.serial
                        && i.container == d.at.container
                        && i.slot_number == d.at.slot_number
                        && d.by > 0
                        && i.amount >= d.by
                }) else {
                    continue;
                };
                match held.get_mut(index) {
                    Some(item) if item.amount > d.by => {
                        item.amount = item.amount.saturating_sub(d.by)
                    }
                    _ => {
                        held.remove(index);
                    }
                }
            }
        }
        // The account's premiums, like the Postgres save.
        if result.is_ok()
            && let Some(save) = &s.premiums
            && let Some(account) = state
                .rows
                .iter()
                .find(|(r, _)| r.id == s.id)
                .map(|(r, _)| r.account)
        {
            store_premiums(&mut state.premiums, account, save);
        }
        // The player helper's time, clamped like the Postgres save.
        if result.is_ok()
            && let Some(save) = &s.helper
        {
            let held = state.helpers.entry(s.id).or_default();
            super::helper::note_clamped(
                s.id.0,
                save.magic_puppet_used_s > held.magic_puppet_bought_s
                    || save.power_up_used_s > held.power_up_bought_s,
            );
            held.spent = super::helper::CharacterHelperSave {
                magic_puppet_used_s: save
                    .magic_puppet_used_s
                    .min(held.magic_puppet_bought_s)
                    .max(0),
                power_up_used_s: save.power_up_used_s.min(held.power_up_bought_s).max(0),
                ..*save
            };
        }
        // The saved buffs replace the character's rows, like the Postgres save.
        if result.is_ok()
            && let Some(saved) = &s.saved_skills
        {
            match state.saved.iter_mut().find(|(c, _)| *c == s.id) {
                Some((_, rows)) => rows.clone_from(saved),
                None => state.saved.push((s.id, saved.clone())),
            }
        }
        if result.is_ok()
            && let Some(professions) = &s.professions
        {
            match state.professions.iter_mut().find(|(c, _)| *c == s.id) {
                Some((_, rows)) => rows.clone_from(professions),
                None => state.professions.push((s.id, professions.clone())),
            }
        }
        let result = result.map(|()| quests::save(&mut state, s));
        drop(state);
        async move { result }
    }
}

impl MemCharacterRepo {
    /// The items a living character holds, ordered by container and slot like the Postgres query.
    fn stored_items(&self, row: &CharacterRow) -> Result<Vec<CharacterItem>, DbError> {
        let mut items = self.held_items(row.id);
        items.extend(self.bank_items(row.account));
        items.sort_by_key(|i| (i.container, i.slot_number));
        Ok(items)
    }
}

/// Writes `save` into the rows of `account` (the Postgres repository's rules): the removed rows go,
/// the held ones replace or join the stored ones, only a held one stays active.
fn store_premiums(
    stored: &mut Vec<(AccountId, Vec<AccountPremium>)>,
    account: AccountId,
    save: &AccountPremiumSave,
) {
    let index = match stored.iter().position(|(a, _)| *a == account) {
        Some(index) => index,
        None => {
            stored.push((account, Vec::new()));
            stored.len().saturating_sub(1)
        }
    };
    let Some((_, rows)) = stored.get_mut(index) else {
        return;
    };
    let key = |p: &AccountPremium| (p.premium_type, p.active_server);
    rows.retain(|p| !save.removed.contains(&key(p)) && !save.rows.iter().any(|h| key(h) == key(p)));
    for row in rows.iter_mut() {
        row.is_active = false;
    }
    rows.extend(save.rows.iter().copied());
    rows.sort_by_key(key);
}

/// A start item as the item tables store it (item_instance.md: rune columns default to a locked,
/// closed socket; `expires_at` = creation + `expiration_hours`).
fn stored_item(item: &StartItem, created_at: Timestamp) -> Result<CharacterItem, DbError> {
    let expires_at = item
        .expiration_hours
        .map(|hours| {
            created_at
                .checked_add(jiff::SignedDuration::from_hours(i64::from(hours)))
                .map_err(|_| DbError::StoredValue("expires_at"))
        })
        .transpose()?;
    Ok(CharacterItem {
        serial: item.serial,
        item_id: item.item_id,
        container: item.container,
        slot_number: item.slot_number,
        amount: item.amount,
        duration: item.duration,
        remaining_rental_time: 0,
        expires_at,
        item_flag: item.item_flag,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    })
}

fn row_from_new(
    id: CharacterId,
    slot: i16,
    new: &NewCharacter,
    created_at: Timestamp,
) -> CharacterRow {
    CharacterRow {
        id,
        account: new.account,
        slot,
        name: new.name.clone(),
        nation: new.nation,
        race: new.race,
        class: new.class,
        level: new.level,
        experience: new.experience,
        health: new.health,
        mana: new.mana,
        strength: new.strength,
        stamina: new.stamina,
        dexterity: new.dexterity,
        intelligence: new.intelligence,
        charisma: new.charisma,
        stat_points: new.stat_points,
        skill_points: new.skill_points,
        awake_level: 0,
        action_points: new.start.action_points,
        action_points_reset_day: None,
        gold: new.start.gold,
        loyalty: new.start.loyalty,
        loyalty_monthly: new.start.loyalty_monthly,
        loyalty_period: None,
        verify_rank: 0,
        zone_id: new.zone_id,
        channel: None,
        resurrection_gate_name: None,
        position: new.position.as_ivec3(),
        rotation_yaw: new.rotation_yaw,
        appearance: new.appearance.clone(),
        game_total_seconds: 0,
        logged_out_at: None,
        created_at,
        hides_equipment_info: false,
    }
}
