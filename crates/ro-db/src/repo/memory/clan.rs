//! Clans in memory, with the rules of the Postgres repository ([`crate::repo::clan`]): the same records,
//! whole or not at all, on the characters of a shared [`MemCharacterRepo`] and the box of a shared
//! [`MemMarketRepo`] (the gold of a refund).
//!
//! A record works on a copy of the clans; the character side is the last thing that can fail, then
//! everything is written. The day of the action points is kept here, the character row of the memory
//! repository has none. A queued fault of the character repository is taken as by any other transaction.
//! Differences from Postgres: `content` keys and the item number behind a donated serial are not checked.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use jiff::civil::Date;
use ro_util::{CharacterId, ClanId};

use super::items::{INJECTED_LOST_ANSWER, INJECTED_REFUSAL, TxnFault, write_log};
use super::{Characters, MemCharacterRepo, MemMarketRepo, locked};
use crate::DbError;
use crate::repo::character::{
    CLAN_BANK_CONTAINER, CharacterItem, CharacterRow, EQUIPMENT_CONTAINER,
};
use crate::repo::clan::{
    Balances, BankGate, BankItem, ClanApplicationRow, ClanAuthority, ClanBuildingRow, ClanChange,
    ClanCommitted, ClanCurrency, ClanError, ClanLogEvent, ClanLogRow, ClanMaterialRow,
    ClanMemberRow, ClanNation, ClanRecord, ClanRepo, ClanRow, ClanState, Founding, PointSide,
    Refund, RefundRule, refusal,
};
use crate::repo::economy_log::{EconomyLogEntry, LogCounterpart, LoggedCurrency};
use crate::repo::identity::IdentityChange;
use crate::repo::item::ItemTxnRecord;
use crate::repo::market::ClaimReason;
use crate::repo::pieces::STACK_MISSED;
use crate::repo::points::{CASH_REFUSED, NO_POINT_OWNER, POINTS_REFUSED, PointDelta};
use crate::repo::service::NationMapExit;

#[derive(Debug, Clone, Default)]
struct Clans {
    next_clan: i32,
    next_application: i64,
    /// The living clans; a member's name and level are the character's, read at the load.
    living: BTreeMap<ClanId, ClanState>,
    /// The diaries, disbanded clans included, oldest first.
    log: Vec<(ClanId, ClanLogRow)>,
}

/// Clans in memory.
#[derive(Debug)]
pub struct MemClanRepo {
    characters: Arc<MemCharacterRepo>,
    market: Arc<MemMarketRepo>,
    state: Mutex<Clans>,
}

fn conflict<T>(what: &'static str) -> Result<T, ClanError> {
    Err(ClanError::Conflict(what))
}

/// The points of a character and the Rise Cash of its account after a record.
#[derive(Debug, Clone, Copy)]
struct Points {
    loyalty: i64,
    loyalty_monthly: i64,
    loyalty_period: Option<i64>,
    action_points: i32,
    day: Option<Date>,
    cash: i64,
}

impl Points {
    /// [`crate::repo::points::add`] in memory.
    fn add(&mut self, delta: &PointDelta, in_month: bool) {
        self.loyalty = self.loyalty.saturating_add(delta.battle_points).max(0);
        self.loyalty_monthly = delta.monthly_after(self.loyalty_monthly, self.loyalty_period);
        self.loyalty_period = delta.season_after(self.loyalty_period);
        if !in_month {
            return;
        }
        let (points, day) = delta.action_points_after(self.action_points, self.day);
        self.action_points = points;
        self.day = Some(day);
    }

    /// [`crate::repo::points::take`] in memory.
    fn take(&mut self, side: &PointSide) -> Result<(), ClanError> {
        let change = &side.change;
        let paid = |stored: i64, change: i64, what| {
            stored
                .checked_add(change)
                .filter(|after| *after >= 0)
                .ok_or(ClanError::Conflict(what))
        };
        self.cash = paid(self.cash, change.cash, CASH_REFUSED)?;
        let in_month = side.carried.in_month() || change.action_points != 0;
        self.add(&side.carried, in_month);
        self.loyalty = paid(self.loyalty, change.loyalty, POINTS_REFUSED)?;
        self.loyalty_monthly = paid(self.loyalty_monthly, change.loyalty_monthly, POINTS_REFUSED)?;
        self.action_points = self
            .action_points
            .checked_add(change.action_points)
            .filter(|after| *after >= 0)
            .ok_or(ClanError::Conflict(POINTS_REFUSED))?;
        Ok(())
    }
}

/// What a record changes outside the clans.
#[derive(Default)]
struct Effects {
    committed: ClanCommitted,
    /// The points of one character after the record, with its economy rows and their other side.
    points: Option<(
        CharacterId,
        Points,
        Vec<EconomyLogEntry>,
        Option<LogCounterpart>,
    )>,
    /// Gold for the box of a removed member.
    boxed: Option<(CharacterId, i64)>,
    /// The accounts a clan nation change moves, the end of their logins' pause, and where their characters on the old
    /// nation's maps go (K423 (6)).
    nation: Option<(Vec<IdentityChange>, Timestamp, NationMapExit)>,
}

/// The copy a record works on, beside the characters it reads.
struct Work<'a> {
    clans: Clans,
    repo: &'a MemCharacterRepo,
    characters: &'a Characters,
    at: Timestamp,
}

impl Work<'_> {
    fn living(&self, character: CharacterId) -> Option<&CharacterRow> {
        self.characters
            .rows
            .iter()
            .find(|(row, gone)| row.id == character && !*gone)
            .map(|(row, _)| row)
    }

    fn points(&self, character: CharacterId) -> Result<Points, ClanError> {
        let row = self
            .living(character)
            .ok_or(ClanError::Conflict(NO_POINT_OWNER))?;
        Ok(Points {
            loyalty: row.loyalty,
            loyalty_monthly: row.loyalty_monthly,
            loyalty_period: row.loyalty_period,
            action_points: row.action_points,
            day: row.action_points_reset_day,
            cash: self.repo.accounts.cash(row.account).unwrap_or(0),
        })
    }

    fn clan(&mut self, id: ClanId) -> Result<&mut ClanState, ClanError> {
        self.clans
            .living
            .get_mut(&id)
            .ok_or(ClanError::Conflict(refusal::NO_CLAN))
    }

    fn in_a_clan(&self, character: CharacterId) -> bool {
        self.clans
            .living
            .values()
            .flat_map(|state| &state.members)
            .any(|member| member.character == character)
    }

    fn write(
        &mut self,
        clan: ClanId,
        character: Option<CharacterId>,
        event: ClanLogEvent,
        money: Option<(Option<ClanCurrency>, Option<i32>, i64, i64)>,
    ) {
        let id = i64::try_from(self.clans.log.len())
            .unwrap_or(i64::MAX)
            .saturating_add(1);
        let row = ClanLogRow {
            id,
            character,
            event,
            currency: money.and_then(|(currency, ..)| currency),
            item_id: money.and_then(|(_, item, ..)| item),
            delta: money.map(|(_, _, delta, _)| delta),
            balance_after: money.map(|(.., after)| after),
            happened_at: self.at,
        };
        self.clans.log.push((clan, row));
    }

    fn move_balances(
        &mut self,
        clan: ClanId,
        who: CharacterId,
        event: ClanLogEvent,
        delta: Balances,
    ) -> Result<(), ClanError> {
        let state = self.clan(clan)?;
        let after = state
            .clan
            .balances
            .map(|currency, held| {
                held.checked_add(delta.get(currency))
                    .filter(|after| *after >= 0)
            })
            .ok_or(ClanError::Conflict(refusal::BALANCE_REFUSED))?;
        state.clan.balances = after;
        for currency in ClanCurrency::ALL {
            let changed = delta.get(currency);
            if changed != 0 {
                let money = (Some(currency), None, changed, after.get(currency));
                self.write(clan, Some(who), event, Some(money));
            }
        }
        Ok(())
    }

    fn pay(
        &mut self,
        clan: ClanId,
        by: CharacterId,
        event: ClanLogEvent,
        price: Balances,
    ) -> Result<(), ClanError> {
        self.clan(clan)?;
        if price == Balances::default() {
            self.write(clan, Some(by), event, None);
            return Ok(());
        }
        let delta = price
            .map(|_, amount| amount.checked_neg())
            .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
        self.move_balances(clan, by, event, delta)
    }

    /// Puts pieces of a material into the Warehouse; what it holds of it then.
    fn store(
        &mut self,
        clan: ClanId,
        who: CharacterId,
        event: ClanLogEvent,
        (item_id, amount): (i32, i32),
        kind_limit: i64,
    ) -> Result<i64, ClanError> {
        let materials = &mut self.clan(clan)?.materials;
        let kinds = i64::try_from(materials.len()).unwrap_or(i64::MAX);
        let amount = i64::from(amount);
        let after = match materials.iter_mut().find(|m| m.item_id == item_id) {
            Some(held) => {
                held.amount = held.amount.saturating_add(amount);
                held.amount
            }
            None if kinds < kind_limit => {
                materials.push(ClanMaterialRow { item_id, amount });
                materials.sort_by_key(|m| m.item_id);
                amount
            }
            None => return conflict(refusal::MATERIALS),
        };
        let money = (None, Some(item_id), amount, after);
        self.write(clan, Some(who), event, Some(money));
        Ok(after)
    }

    /// Takes materials out of the Warehouse; a kind goes with its last piece.
    fn use_materials(
        &mut self,
        clan: ClanId,
        by: CharacterId,
        event: ClanLogEvent,
        materials: &[(i32, i32)],
    ) -> Result<(), ClanError> {
        for (item_id, amount) in materials {
            let amount = i64::from(*amount);
            let held = &mut self.clan(clan)?.materials;
            let left = held
                .iter_mut()
                .find(|m| m.item_id == *item_id && m.amount >= amount)
                .map(|m| {
                    m.amount = m.amount.saturating_sub(amount);
                    m.amount
                })
                .ok_or(ClanError::Conflict(refusal::MATERIALS))?;
            held.retain(|m| m.amount > 0);
            let money = (None, Some(*item_id), amount.saturating_neg(), left);
            self.write(clan, Some(by), event, Some(money));
        }
        Ok(())
    }

    fn insert_member(
        &mut self,
        clan: ClanId,
        character: CharacterId,
        authority: ClanAuthority,
    ) -> Result<(), ClanError> {
        if self.in_a_clan(character) {
            return conflict(refusal::HAS_CLAN);
        }
        let joined_at = self.at;
        let state = self.clan(clan)?;
        state.members.push(ClanMemberRow {
            character,
            authority,
            joined_at,
            donated: Balances::default(),
            // Read from the character at the load.
            name: String::new(),
            class: 0,
            level: 0,
            awake_level: 0,
            logged_out_at: None,
        });
        state.members.sort_by_key(|member| member.character);
        for state in self.clans.living.values_mut() {
            state.applications.retain(|a| a.character != character);
        }
        Ok(())
    }

    /// Takes the member out, who is not the leader.
    fn remove_member(
        &mut self,
        clan: ClanId,
        member: CharacterId,
    ) -> Result<ClanMemberRow, ClanError> {
        let members = &mut self.clan(clan)?.members;
        let index = members
            .iter()
            .position(|m| m.character == member && m.authority != ClanAuthority::Leader)
            .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
        Ok(members.remove(index))
    }

    fn member(
        &mut self,
        clan: ClanId,
        member: CharacterId,
    ) -> Result<&mut ClanMemberRow, ClanError> {
        self.clan(clan)?
            .members
            .iter_mut()
            .find(|m| m.character == member)
            .ok_or(ClanError::Conflict(refusal::NO_MEMBER))
    }

    fn name_free(&self, name: &str, but: Option<ClanId>) -> Result<(), ClanError> {
        // A waiting name is taken as a shown one is (K392).
        let taken = self.clans.living.iter().any(|(id, state)| {
            Some(*id) != but
                && (state.clan.name.eq_ignore_ascii_case(name)
                    || state
                        .clan
                        .pending_name
                        .as_ref()
                        .is_some_and(|pending| pending.eq_ignore_ascii_case(name)))
        });
        if taken {
            Err(ClanError::NameTaken)
        } else {
            Ok(())
        }
    }

    fn found(&mut self, founding: &Founding) -> Result<ClanId, ClanError> {
        let nation = self
            .living(founding.leader)
            .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?
            .nation;
        self.name_free(&founding.name, None)?;
        if !(3..=21).contains(&founding.name.chars().count()) {
            return Err(DbError::StoredValue("name").into());
        }
        self.clans.next_clan = self.clans.next_clan.saturating_add(1);
        let id = ClanId(self.clans.next_clan);
        let clan = ClanRow {
            id,
            name: founding.name.clone(),
            nation,
            type_flag: founding.type_flag,
            grade: founding.grade,
            notice: String::new(),
            recruitment: founding.recruitment.clone(),
            symbol: founding.symbol,
            leader: founding.leader,
            cape_id: None,
            alliance_parent: None,
            alliance_left_at: None,
            balances: Balances::default(),
            premium_ends_at: None,
            is_premium_nation_change_used: false,
            created_at: self.at,
            name_changed_at: None,
            pending_name: None,
            pending_name_at: None,
        };
        let state = ClanState {
            clan,
            members: Vec::new(),
            applications: Vec::new(),
            buildings: Vec::new(),
            materials: Vec::new(),
            bank: Vec::new(),
        };
        self.clans.living.insert(id, state);
        self.insert_member(id, founding.leader, ClanAuthority::Leader)?;
        self.write(id, Some(founding.leader), ClanLogEvent::Founded, None);
        Ok(id)
    }

    fn kick(
        &mut self,
        clan: ClanId,
        member: CharacterId,
        rule: &RefundRule,
    ) -> Result<Effects, ClanError> {
        let mut points = self.points(member)?;
        let held = self.clan(clan)?.clan.balances;
        let donated = self.remove_member(clan, member)?.donated;
        // K411 (9): the work is thrown away with the refusal, as every refusal of a record.
        if !RefundRule::covers(donated, held) {
            return conflict(refusal::KICK_UNCOVERED);
        }
        self.write(clan, Some(member), ClanLogEvent::Kicked, None);
        let paid = rule
            .refund(donated, held)
            .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
        let taken = paid
            .map(|_, amount| amount.checked_neg())
            .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
        self.move_balances(clan, member, ClanLogEvent::Refunded, taken)?;
        let delta = PointDelta {
            battle_points: paid.battle_points,
            action_points: i32::try_from(paid.action_points).unwrap_or(i32::MAX),
            ..PointDelta::none(rule.period)
        };
        points.add(&delta, delta.in_month());
        points.cash = points.cash.saturating_add(paid.cash);
        let log = [
            (LoggedCurrency::Cash, paid.cash),
            (LoggedCurrency::ActionPoints, paid.action_points),
        ]
        .into_iter()
        .filter_map(|(currency, amount)| {
            Some(EconomyLogEntry::Currency {
                currency,
                delta: std::num::NonZeroI64::new(amount)?,
                reason: rule.reason,
            })
        })
        .collect();
        Ok(Effects {
            committed: ClanCommitted {
                refund: Some(Refund {
                    paid,
                    battle_points: points.loyalty,
                    action_points: points.action_points,
                }),
                ..ClanCommitted::default()
            },
            points: Some((member, points, log, Some(rule.counterpart))),
            boxed: (paid.gold > 0).then_some((member, paid.gold)),
            nation: None,
        })
    }

    fn form_alliance(
        &mut self,
        parent: ClanId,
        child: ClanId,
        left_before: Timestamp,
    ) -> Result<(), ClanError> {
        let nations = (
            self.clan(parent)?.clan.nation,
            self.clan(child)?.clan.nation,
        );
        let bound = self.clans.living.values().any(|state| {
            let clan = &state.clan;
            let one_of_them = clan.id == parent || clan.id == child;
            clan.alliance_parent
                .is_some_and(|p| p == parent || p == child || one_of_them)
                || (one_of_them && clan.alliance_left_at.is_some_and(|left| left > left_before))
        });
        if bound || nations.0 != nations.1 {
            return conflict(refusal::ALLIANCE);
        }
        self.clan(child)?.clan.alliance_parent = Some(parent);
        for clan in [parent, child] {
            self.write(clan, None, ClanLogEvent::AllianceFormed, None);
        }
        Ok(())
    }

    fn disband(&mut self, clan: ClanId, leader: CharacterId) -> Result<(), ClanError> {
        let state = self.clan(clan)?;
        let (held, leads) = (state.clan.balances, state.clan.leader == leader);
        let allied = state.clan.alliance_parent.is_some()
            || self
                .clans
                .living
                .values()
                .any(|other| other.clan.alliance_parent == Some(clan));
        if allied {
            return conflict(refusal::ALLIANCE);
        }
        if !self.clan(clan)?.bank.is_empty() || held.bank_gold != 0 {
            return conflict(refusal::BANK);
        }
        // K273 (4), P9-418: as Postgres.
        if held.gold != 0 {
            return conflict(refusal::TREASURY);
        }
        if !leads {
            return conflict(refusal::NO_MEMBER);
        }
        let lost = held
            .map(|_, amount| amount.checked_neg())
            .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
        self.move_balances(clan, leader, ClanLogEvent::Disbanded, lost)?;
        self.write(clan, Some(leader), ClanLogEvent::Disbanded, None);
        self.clans.living.remove(&clan);
        Ok(())
    }

    /// Whether the bank of `clan` takes something in now.
    fn bank_takes(&mut self, clan: ClanId, minimum_grade: i16) -> Result<(), ClanError> {
        let at = self.at;
        let row = &self.clan(clan)?.clan;
        if row.premium_ends_at.is_some_and(|end| end > at) && row.grade >= minimum_grade {
            Ok(())
        } else {
            conflict(refusal::BANK)
        }
    }

    /// The clan's side of [`crate::repo::clan`]'s `item_bank`: the item comes from the member's bags as they
    /// are stored, with the duration the record names.
    fn bank_deposit(
        &mut self,
        (clan, member): (ClanId, CharacterId),
        source: i64,
        (item, held_there): (BankItem, i32),
        gate: BankGate,
    ) -> Result<(), ClanError> {
        self.member(clan, member)?;
        let held = self.characters.held.iter().find(|(who, _)| *who == member);
        let stored = held
            .and_then(|(_, items)| items.iter().find(|i| i.serial == source))
            .filter(|i| i.item_id == item.item_id && i.expires_at.is_none() && !i.is_test_shop_item)
            .cloned()
            .ok_or(ClanError::Conflict(STACK_MISSED))?;
        self.bank_takes(clan, gate.minimum_grade)?;
        let bank = &mut self.clan(clan)?.bank;
        match bank.iter_mut().find(|i| i.slot_number == item.slot) {
            None if held_there == 0 => bank.push(CharacterItem {
                serial: item.serial,
                container: CLAN_BANK_CONTAINER.0,
                slot_number: item.slot,
                amount: item.amount,
                duration: gate.duration,
                ..stored
            }),
            Some(there)
                if (there.serial, there.item_id, there.amount)
                    == (item.serial, item.item_id, held_there) =>
            {
                there.amount = there.amount.saturating_add(item.amount);
            }
            _ => return conflict(STACK_MISSED),
        }
        bank.sort_by_key(|i| i.slot_number);
        self.tell_bank(clan, member, ClanLogEvent::ItemDeposited, item)
    }

    /// Refused unless `by` may take something out.
    fn may_take(&mut self, clan: ClanId, by: CharacterId) -> Result<(), ClanError> {
        if self.member(clan, by)?.authority == ClanAuthority::Member {
            return conflict(refusal::NO_MEMBER);
        }
        Ok(())
    }

    fn bank_withdraw(
        &mut self,
        clan: ClanId,
        by: CharacterId,
        (item, held): (BankItem, i32),
    ) -> Result<(), ClanError> {
        self.may_take(clan, by)?;
        let bank = &mut self.clan(clan)?.bank;
        let index = bank
            .iter()
            .position(|i| {
                (i.serial, i.item_id, i.amount, i.slot_number)
                    == (item.serial, item.item_id, held, item.slot)
            })
            .ok_or(ClanError::Conflict(STACK_MISSED))?;
        if item.amount == held {
            bank.remove(index);
        } else if let Some(there) = bank.get_mut(index) {
            there.amount = there.amount.saturating_sub(item.amount);
        }
        self.tell_bank(clan, by, ClanLogEvent::ItemWithdrawn, item)
    }

    fn bank_move(
        &mut self,
        (clan, by): (ClanId, CharacterId),
        item: BankItem,
        to: i32,
        other: Option<i64>,
    ) -> Result<(), ClanError> {
        // As Postgres: the leader and the assistants alone (P9-418).
        self.may_take(clan, by)?;
        let bank = &mut self.clan(clan)?.bank;
        let there = bank.iter().find(|i| i.slot_number == to).map(|i| i.serial);
        let is_here = bank
            .iter()
            .any(|i| (i.serial, i.slot_number) == (item.serial, item.slot));
        if there != other || !is_here {
            return conflict(STACK_MISSED);
        }
        for held in bank.iter_mut() {
            if held.serial == item.serial {
                held.slot_number = to;
            } else if Some(held.serial) == other {
                held.slot_number = item.slot;
            }
        }
        bank.sort_by_key(|i| i.slot_number);
        Ok(())
    }

    fn bank_coins(
        &mut self,
        (clan, by): (ClanId, CharacterId),
        delta: i64,
        held_before: i64,
        minimum_grade: i16,
    ) -> Result<(), ClanError> {
        self.member(clan, by)?;
        if self.clan(clan)?.clan.balances.bank_gold != held_before {
            return conflict(refusal::STALE);
        }
        let event = if delta > 0 {
            self.bank_takes(clan, minimum_grade)?;
            ClanLogEvent::CoinsDeposited
        } else {
            self.may_take(clan, by)?;
            ClanLogEvent::CoinsWithdrawn
        };
        let delta = Balances::of(ClanCurrency::BankGold, delta);
        self.move_balances(clan, by, event, delta)
    }

    fn tell_bank(
        &mut self,
        clan: ClanId,
        who: CharacterId,
        event: ClanLogEvent,
        item: BankItem,
    ) -> Result<(), ClanError> {
        let bank = self.clan(clan)?.bank.iter();
        let same = bank.filter(|i| i.item_id == item.item_id);
        let held: i64 = same.map(|i| i64::from(i.amount)).sum();
        let pieces = i64::from(item.amount);
        let delta = if event == ClanLogEvent::ItemDeposited {
            pieces
        } else {
            pieces.saturating_neg()
        };
        let money = (None, Some(item.item_id), delta, held);
        self.write(clan, Some(who), event, Some(money));
        Ok(())
    }

    /// [`crate::repo::clan::nation`] in memory: the checks and the clan here, the accounts by [`MemClanRepo`] after
    /// every other check.
    fn nation(&mut self, change: &ClanNation) -> Result<Effects, ClanError> {
        let at = self.at;
        let clan = change.clan;
        let state = self.clan(clan)?;
        let members: Vec<CharacterId> = state.members.iter().map(|m| m.character).collect();
        let row = &state.clan;
        let is_free =
            row.premium_ends_at.is_some_and(|end| end > at) && !row.is_premium_nation_change_used;
        if row.nation != change.from || (change.free && !is_free) {
            return conflict(refusal::STALE);
        }
        let is_allied = state.clan.alliance_parent.is_some()
            || self
                .clans
                .living
                .values()
                .any(|other| other.clan.alliance_parent == Some(clan));
        if is_allied {
            return conflict(refusal::ALLIANCE);
        }
        let mut accounts: Vec<ro_util::AccountId> = members
            .iter()
            .filter_map(|member| self.living(*member).map(|row| row.account))
            .collect();
        accounts.sort_by_key(|account| account.0);
        accounts.dedup();
        let characters: Vec<&CharacterRow> = self
            .characters
            .rows
            .iter()
            .filter(|(row, gone)| !*gone && accounts.contains(&row.account))
            .map(|(row, _)| row)
            .collect();
        let wears = |who: CharacterId| {
            self.characters.held.iter().any(|(owner, items)| {
                *owner == who && items.iter().any(|i| i.container == EQUIPMENT_CONTAINER)
            })
        };
        let elsewhere = |who: CharacterId| {
            self.clans.living.values().any(|other| {
                other.clan.id != clan && other.members.iter().any(|m| m.character == who)
            })
        };
        let quests = |who: CharacterId| {
            self.characters.quests.get(&who).is_some_and(|rows| {
                rows.values()
                    .any(|q| !q.completed && q.expires_at.is_none_or(|end| end > at))
            })
        };
        if characters.iter().any(|row| wears(row.id)) {
            return conflict(refusal::NATION_WORN);
        }
        if characters.iter().any(|row| elsewhere(row.id)) {
            return conflict(refusal::NATION_OTHER_CLAN);
        }
        if characters.iter().any(|row| quests(row.id)) {
            return conflict(refusal::NATION_QUESTS);
        }
        // Deleted characters move with their account too (the database's foreign keys bind them).
        let without_counterpart = self.characters.rows.iter().any(|(row, _)| {
            accounts.contains(&row.account) && !change.races.iter().any(|m| m.from == row.race)
        });
        if without_counterpart {
            return conflict(refusal::NATION_NO_COUNTERPART);
        }
        if accounts
            .iter()
            .any(|account| self.repo.accounts.cash(*account).is_none())
        {
            return Err(DbError::NoSuchRow("account").into());
        }
        self.pay(clan, change.by, ClanLogEvent::NationChanged, change.price)?;
        let row = &mut self.clan(clan)?.clan;
        row.nation = change.to;
        row.is_premium_nation_change_used |= change.free;
        let moved = accounts
            .into_iter()
            .map(|account| IdentityChange::Nation {
                account,
                nation: change.to,
                races: change.races.clone(),
                trees: change.trees.clone(),
            })
            .collect();
        Ok(Effects {
            nation: Some((moved, change.logins_paused_until, change.exit.clone())),
            ..Effects::default()
        })
    }

    fn change(&mut self, change: &ClanChange) -> Result<Effects, ClanError> {
        let at = self.at;
        match change {
            ClanChange::Found(founding) => {
                let mut effects = Effects::default();
                effects.committed.founded = Some(self.found(founding)?);
                return Ok(effects);
            }
            ClanChange::Kick {
                clan,
                member,
                refund,
            } => return self.kick(*clan, *member, refund),
            ClanChange::Rename {
                clan,
                from,
                to,
                by,
                price,
                shows_at,
            } => {
                self.clan(*clan)?;
                self.name_free(to, Some(*clan))?;
                let state = self.clan(*clan)?;
                if state.clan.name != *from || state.clan.pending_name.is_some() {
                    return conflict(refusal::STALE);
                }
                state.clan.pending_name = Some(to.clone());
                state.clan.pending_name_at = Some(*shows_at);
                self.pay(*clan, *by, ClanLogEvent::Renamed, *price)?;
            }
            ClanChange::ShowName { clan, from, to } => {
                let state = self.clan(*clan)?;
                let row = &mut state.clan;
                let is_due = row.pending_name_at.is_some_and(|due| due <= at);
                if row.name != *from || row.pending_name.as_ref() != Some(to) || !is_due {
                    return conflict(refusal::STALE);
                }
                row.name.clone_from(to);
                row.pending_name = None;
                row.pending_name_at = None;
                row.name_changed_at = Some(at);
                self.write(*clan, None, ClanLogEvent::NameShown, None);
            }
            ClanChange::Nation(change) => return self.nation(change),
            ClanChange::Notice { clan, notice } => {
                self.clan(*clan)?.clan.notice.clone_from(notice);
            }
            ClanChange::Recruit { clan, recruitment } => {
                self.clan(*clan)?.clan.recruitment.clone_from(recruitment);
            }
            ClanChange::Apply {
                clan,
                character,
                replaces,
            } => {
                if self.living(*character).is_none() || self.in_a_clan(*character) {
                    return conflict(refusal::HAS_CLAN);
                }
                let id = self.clans.next_application.saturating_add(1);
                let state = self.clan(*clan)?;
                if state.applications.iter().any(|a| a.character == *character) {
                    return conflict(refusal::NO_APPLICATION);
                }
                // K357 (7), P9-426: as Postgres, the oldest goes in the same commit.
                if let Some(oldest) = replaces {
                    let before = state.applications.len();
                    state.applications.retain(|a| a.character != *oldest);
                    if state.applications.len() == before {
                        return conflict(refusal::NO_APPLICATION);
                    }
                }
                state.applications.push(ClanApplicationRow {
                    id,
                    character: *character,
                    created_at: at,
                });
                self.clans.next_application = id;
                let mut effects = Effects::default();
                effects.committed.application = Some(id);
                return Ok(effects);
            }
            ClanChange::DropApplication { clan, character } => {
                let applications = &mut self.clan(*clan)?.applications;
                let before = applications.len();
                applications.retain(|a| a.character != *character);
                if applications.len() == before {
                    return conflict(refusal::NO_APPLICATION);
                }
            }
            ClanChange::Join {
                clan,
                character,
                member_limit,
            } => {
                let nation = self.living(*character).map(|row| row.nation);
                let state = self.clan(*clan)?;
                let members = i64::try_from(state.members.len()).unwrap_or(i64::MAX);
                if nation != Some(state.clan.nation) || members >= *member_limit {
                    return conflict(refusal::CANNOT_JOIN);
                }
                self.insert_member(*clan, *character, ClanAuthority::Member)?;
                self.write(*clan, Some(*character), ClanLogEvent::Joined, None);
            }
            ClanChange::Leave { clan, member } => {
                self.remove_member(*clan, *member)?;
                self.write(*clan, Some(*member), ClanLogEvent::Left, None);
            }
            ClanChange::Assistant {
                clan,
                member,
                appoint,
                limit,
            } => {
                let (rank, plain) = (ClanAuthority::Assistant, ClanAuthority::Member);
                let (from, to, event) = if *appoint {
                    (plain, rank, ClanLogEvent::AssistantAppointed)
                } else {
                    (rank, plain, ClanLogEvent::AssistantDismissed)
                };
                let row = self.member(*clan, *member)?;
                if row.authority != from {
                    return conflict(refusal::NO_MEMBER);
                }
                row.authority = to;
                let members = &self.clan(*clan)?.members;
                let assistants = members.iter().filter(|m| m.authority == rank).count();
                if *appoint && i64::try_from(assistants).unwrap_or(i64::MAX) > *limit {
                    return conflict(refusal::ASSISTANTS);
                }
                self.write(*clan, Some(*member), event, None);
            }
            ClanChange::Leader { clan, from, to } => {
                let rank = self.member(*clan, *to)?.authority;
                let old = self.member(*clan, *from)?;
                if old.authority != ClanAuthority::Leader {
                    return conflict(refusal::NO_MEMBER);
                }
                old.authority = rank;
                self.member(*clan, *to)?.authority = ClanAuthority::Leader;
                self.clan(*clan)?.clan.leader = *to;
                self.write(*clan, Some(*to), ClanLogEvent::LeaderChanged, None);
            }
            ClanChange::Disband { clan, leader } => self.disband(*clan, *leader)?,
            ClanChange::Donate {
                clan,
                member,
                currency,
                amount,
                donated_before,
            } => {
                let row = self.member(*clan, *member)?;
                let total = amount.checked_add(*donated_before);
                let total = total.filter(|_| row.donated.get(*currency) == *donated_before);
                let total = total.ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
                row.donated = row.donated.with(*currency, total);
                let delta = Balances::of(*currency, *amount);
                self.move_balances(*clan, *member, ClanLogEvent::Donated, delta)?;
            }
            ClanChange::DonateMaterial {
                clan,
                member,
                item_id,
                amount,
                kind_limit,
            } => {
                self.member(*clan, *member)?;
                let event = ClanLogEvent::MaterialDonated;
                self.store(*clan, *member, event, (*item_id, *amount), *kind_limit)?;
            }
            ClanChange::BuyMaterial {
                clan,
                by,
                item_id,
                amount,
                held_before,
                price,
                kind_limit,
            } => {
                let event = ClanLogEvent::MaterialBought;
                self.pay(*clan, *by, event, *price)?;
                let after = self.store(*clan, *by, event, (*item_id, *amount), *kind_limit)?;
                if after.checked_sub(i64::from(*amount)) != Some(*held_before) {
                    return conflict(refusal::STALE);
                }
            }
            ClanChange::DestroyMaterial {
                clan,
                by,
                item_id,
                held,
            } => {
                let lying = self
                    .clan(*clan)?
                    .materials
                    .iter()
                    .find(|m| m.item_id == *item_id);
                let lying = lying.ok_or(ClanError::Conflict(refusal::MATERIALS))?.amount;
                let all = i32::try_from(*held)
                    .ok()
                    .filter(|_| lying == *held)
                    .ok_or(ClanError::Conflict(refusal::STALE))?;
                let event = ClanLogEvent::MaterialDestroyed;
                self.use_materials(*clan, *by, event, &[(*item_id, all)])?;
            }
            ClanChange::BankDeposit {
                clan,
                member,
                source,
                item,
                held,
                gate,
            } => self.bank_deposit((*clan, *member), *source, (*item, *held), *gate)?,
            ClanChange::BankWithdraw {
                clan,
                by,
                item,
                held,
            } => self.bank_withdraw(*clan, *by, (*item, *held))?,
            ClanChange::BankMove {
                clan,
                by,
                item,
                to,
                other,
            } => self.bank_move((*clan, *by), *item, *to, *other)?,
            ClanChange::SpeedUp {
                clan,
                by,
                building_id,
                item_id,
                from,
                to,
                seconds,
            } => {
                self.use_materials(*clan, *by, ClanLogEvent::SpedUp, &[(*item_id, 1)])?;
                let mut buildings = self.clan(*clan)?.buildings.iter_mut();
                let built = buildings
                    .find(|b| b.building_id == *building_id && b.upgrade_ends_at == Some(*from))
                    .ok_or(ClanError::Conflict(refusal::STALE))?;
                built.upgrade_ends_at = Some(*to);
                built.sped_up_seconds = built.sped_up_seconds.saturating_add(*seconds);
            }
            ClanChange::BankCoins {
                clan,
                by,
                delta,
                held_before,
                minimum_grade,
            } => self.bank_coins((*clan, *by), *delta, *held_before, *minimum_grade)?,
            ClanChange::Cape {
                clan,
                by,
                from,
                to,
                price,
            } => {
                self.pay(*clan, *by, ClanLogEvent::CapeBought, *price)?;
                let row = &mut self.clan(*clan)?.clan;
                if row.cape_id != *from || row.cape_id == Some(*to) {
                    return conflict(refusal::STALE);
                }
                row.cape_id = Some(*to);
            }
            ClanChange::StartUpgrade {
                clan,
                by,
                building_id,
                from_level,
                price,
                materials,
                ends_at,
                total_seconds,
            } => {
                let event = ClanLogEvent::UpgradeStarted;
                self.pay(*clan, *by, event, *price)?;
                self.use_materials(*clan, *by, event, materials)?;
                let buildings = &mut self.clan(*clan)?.buildings;
                match buildings.iter_mut().find(|b| b.building_id == *building_id) {
                    None if *from_level == 0 => {
                        buildings.push(ClanBuildingRow {
                            building_id: *building_id,
                            level: 0,
                            upgrade_ends_at: Some(*ends_at),
                            sped_up_seconds: 0,
                            upgrade_total_seconds: Some(*total_seconds),
                            bonus_uses: 0,
                            bonus_ends_at: None,
                            bonus_available_at: None,
                        });
                        buildings.sort_by_key(|b| b.building_id);
                    }
                    Some(built)
                        if *from_level > 0
                            && built.level == *from_level
                            && built.upgrade_ends_at.is_none() =>
                    {
                        built.upgrade_ends_at = Some(*ends_at);
                        built.upgrade_total_seconds = Some(*total_seconds);
                    }
                    _ => return conflict(refusal::STALE),
                }
            }
            ClanChange::FinishUpgrade {
                clan,
                building_id,
                from_level,
                grade,
            } => {
                let state = self.clan(*clan)?;
                let built = state
                    .buildings
                    .iter_mut()
                    .find(|b| {
                        b.building_id == *building_id
                            && b.level == *from_level
                            && b.upgrade_ends_at.is_some_and(|end| end <= at)
                    })
                    .ok_or(ClanError::Conflict(refusal::STALE))?;
                built.level = built.level.saturating_add(1);
                built.upgrade_ends_at = None;
                built.sped_up_seconds = 0;
                built.upgrade_total_seconds = None;
                if let Some(grade) = grade {
                    state.clan.grade = *grade;
                }
                self.write(*clan, None, ClanLogEvent::UpgradeFinished, None);
            }
            ClanChange::ActivateBonus {
                clan,
                by,
                building_id,
                uses_before,
                maximum_uses,
                ends_at,
                available_at,
            } => {
                let built = self
                    .clan(*clan)?
                    .buildings
                    .iter_mut()
                    .find(|b| {
                        b.building_id == *building_id
                            && b.level > 0
                            && b.bonus_uses == *uses_before
                            && b.bonus_uses < *maximum_uses
                            && b.bonus_available_at.is_none_or(|from| from <= at)
                    })
                    .ok_or(ClanError::Conflict(refusal::STALE))?;
                built.bonus_uses = built.bonus_uses.saturating_add(1);
                built.bonus_ends_at = Some(*ends_at);
                built.bonus_available_at = Some(*available_at);
                self.write(*clan, Some(*by), ClanLogEvent::BonusActivated, None);
            }
            ClanChange::Repair {
                clan,
                by,
                building_id,
                uses_before,
                materials,
            } => {
                let event = ClanLogEvent::Repaired;
                self.write(*clan, Some(*by), event, None);
                self.use_materials(*clan, *by, event, materials)?;
                let built = self
                    .clan(*clan)?
                    .buildings
                    .iter_mut()
                    .find(|b| b.building_id == *building_id && b.bonus_uses == *uses_before)
                    .ok_or(ClanError::Conflict(refusal::STALE))?;
                built.bonus_uses = 0;
            }
            ClanChange::Premium {
                clan,
                by,
                from,
                until,
                price,
            } => {
                self.pay(*clan, *by, ClanLogEvent::PremiumBought, *price)?;
                let row = &mut self.clan(*clan)?.clan;
                if row.premium_ends_at != *from {
                    return conflict(refusal::STALE);
                }
                row.is_premium_nation_change_used &= from.is_some_and(|end| end > at);
                row.premium_ends_at = Some(*until);
            }
            ClanChange::FormAlliance {
                parent,
                child,
                left_before,
            } => self.form_alliance(*parent, *child, *left_before)?,
            ClanChange::EndAlliance { parent, child } => {
                self.clan(*parent)?;
                let row = &mut self.clan(*child)?.clan;
                if row.alliance_parent != Some(*parent) {
                    return conflict(refusal::ALLIANCE);
                }
                row.alliance_parent = None;
                for clan in [*parent, *child] {
                    self.clan(clan)?.clan.alliance_left_at = Some(at);
                    self.write(clan, None, ClanLogEvent::AllianceEnded, None);
                }
            }
        }
        Ok(Effects::default())
    }
}

impl MemClanRepo {
    /// Clans of `characters`, whose refunds of gold go into the boxes of `market`.
    pub fn new(characters: Arc<MemCharacterRepo>, market: Arc<MemMarketRepo>) -> Self {
        Self {
            characters,
            market,
            state: Mutex::new(Clans::default()),
        }
    }

    fn apply_now(&self, record: &ClanRecord) -> Result<ClanCommitted, ClanError> {
        if !record.is_valid() {
            return conflict(refusal::NO_CHANGE);
        }
        let mut clans = locked(&self.state);
        let mut characters = locked(&self.characters.state);
        let mut work = Work {
            clans: clans.clone(),
            repo: &self.characters,
            characters: &characters,
            at: record.at,
        };
        let mut effects = work.change(&record.change)?;
        if let Some(side) = &record.points {
            let mut points = work.points(side.character)?;
            points.take(side)?;
            effects.points = Some((side.character, points, side.log.clone(), side.counterpart));
        }
        let changed = work.clans;
        // The last thing that can fail; it checks everything before it changes anything.
        if let Some(side) = &record.character_side {
            self.characters.apply_in(&mut characters, side)?;
        }
        if let Some((moved, until, exit)) = &effects.nation {
            // Checked by the work above; a failure here undoes the characters it changed.
            let before = characters.clone();
            for change in moved {
                let accounts = &self.characters.accounts;
                if let Err(error) =
                    MemCharacterRepo::change_identity_in(accounts, &mut characters, change)
                {
                    *characters = before;
                    tracing::error!(%error, "a checked clan nation change failed in memory");
                    return conflict(refusal::NATION_NO_COUNTERPART);
                }
            }
            for change in moved {
                if let IdentityChange::Nation { account, .. } = change {
                    self.characters.accounts.pause_login(*account, *until);
                    super::items::leave_nation_maps(&mut characters, *account, exit);
                }
            }
        }
        if let Some((character, points, log, counterpart)) = effects.points {
            if let Some((row, _)) = characters.rows.iter_mut().find(|(r, _)| r.id == character) {
                row.loyalty = points.loyalty;
                row.loyalty_monthly = points.loyalty_monthly;
                row.loyalty_period = points.loyalty_period;
                row.action_points = points.action_points;
                row.action_points_reset_day = points.day;
                self.characters.accounts.set_cash(row.account, points.cash);
            }
            let rows = ItemTxnRecord {
                character,
                carried: Vec::new(),
                ops: Vec::new(),
                gold: None,
                bank_gold: None,
                seal_password: None,
                awake: None,
                animal: None,
                helper: None,
                service: None,
                log,
                counterpart,
                occurred_at: record.at,
                shop_order: None,
                reward: None,
                sign_in: None,
                bingo: None,
                skill_unlock: None,
                quest: None,
                recovery: None,
                broken_pool: None,
            };
            write_log(&mut characters.economy_log, &rows);
        }
        *clans = changed;
        // The market locks its own state before the characters'.
        drop(characters);
        if let Some((member, gold)) = effects.boxed {
            let reason = ClaimReason::ClanRefund;
            self.market.add_gold(member, reason, gold, record.at);
        }
        Ok(effects.committed)
    }

    /// The living clans with their members' present names and levels.
    fn rows(&self) -> Vec<ClanState> {
        let clans = locked(&self.state);
        let characters = locked(&self.characters.state);
        let mut states: Vec<ClanState> = clans.living.values().cloned().collect();
        for member in states.iter_mut().flat_map(|state| &mut state.members) {
            let row = characters
                .rows
                .iter()
                .find(|(row, _)| row.id == member.character);
            if let Some((row, _)) = row {
                member.name.clone_from(&row.name);
                member.class = row.class;
                member.level = row.level;
                member.awake_level = row.awake_level;
                member.logged_out_at = row.logged_out_at;
            }
        }
        states
    }
}

impl ClanRepo for MemClanRepo {
    fn load_all(&self) -> impl Future<Output = Result<Vec<ClanState>, DbError>> + Send {
        std::future::ready(Ok(self.rows()))
    }

    fn read(&self, id: ClanId) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send {
        let found = self.rows().into_iter().find(|state| state.clan.id == id);
        std::future::ready(Ok(found))
    }

    fn clan_of(
        &self,
        member: CharacterId,
    ) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send {
        let found = self
            .rows()
            .into_iter()
            .find(|state| state.members.iter().any(|m| m.character == member));
        std::future::ready(Ok(found))
    }

    fn log(
        &self,
        id: ClanId,
        before: Option<i64>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<ClanLogRow>, DbError>> + Send {
        let rows = locked(&self.state)
            .log
            .iter()
            .rev()
            .filter(|(clan, row)| *clan == id && before.is_none_or(|before| row.id < before))
            .map(|(_, row)| *row)
            .take(usize::try_from(limit).unwrap_or(0))
            .collect();
        std::future::ready(Ok(rows))
    }

    fn commit(
        &self,
        record: &ClanRecord,
    ) -> impl Future<Output = Result<ClanCommitted, ClanError>> + Send {
        let fault = locked(&self.characters.state).faults.pop_front();
        let result = match fault {
            None => self.apply_now(record),
            Some(TxnFault::Refuse) => conflict(INJECTED_REFUSAL),
            Some(TxnFault::LoseAnswer) => {
                // Whatever the record did, its answer does not arrive.
                let _ = self.apply_now(record);
                Err(ClanError::OutcomeUnknown(DbError::Connect(
                    INJECTED_LOST_ANSWER.to_owned(),
                )))
            }
        };
        std::future::ready(result)
    }
}
