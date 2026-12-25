//! The Clan Bank (Phase 6 Task 12c, K227 (2), PN 17.0.0): items that stay whole and coins, which can come out
//! again, unlike the materials of the Warehouse ([`super::building`]) and the clan's treasury.
//!
//! | Who | May |
//! |---|---|
//! | every member | open it, put items and coins in while the clan has grade 3 and its premium runs, |
//! | the leader and the assistants | take items and coins out and move a stack inside it (the official log has `MoveItemDenied` beside `TakeItemDenied` and `TakeGoldDenied`, and none for putting in), also after the premium ended (`guessed`) |
//!
//! **One member at a time** ([`super::bank_lock`]): every move needs the own open session.
//!
//! **Slots and pieces.** The client of 17.0.0 answers moves with the types of the personal bank: out, inside,
//! in. So a move names its slot and its pieces, as there (**inferred**): pieces for a slot that holds the same
//! item join it, a part of a stack becomes a stack of its own. Without a slot, pieces join the first stack
//! that has room for all of them, else they take the lowest free slot.
//!
//! Not in: what may not change hands (bound K195 (1), protected K193 (1), of the test shop K59, rented) and
//! what ends by itself (`guessed`), so nothing expires here.
//!
//! The deposit names the item exactly as the member holds it ([`Handing::Exactly`]), with what is left of
//! its uses; a use that comes between refuses it. The record writes that number before the item moves, so a
//! partly used pack comes out as used as it went in.
//!
//! The calls of the client and what it hears: [`super::bank_desk`]. The length of a session is question 4 of
//! `docs/data/official-schema-check.md` section 5.

use jiff::Timestamp;
use ro_db::clan::{BankGate, BankItem, ClanChange, ClanState};
use ro_db::{CLAN_BANK_CONTAINER, CharacterItem};
use ro_protocol::enums::{EClanBankaCloseReason as CloseReason, ServerEconomyReason};
use ro_util::{CharacterId, ItemId, ItemSerial};

use super::bank_desk::{BankContent, BankTopic, BankWord};
use super::premium::has_premium;
use super::rights::{ClanRight, may};
use super::{ClanAnswer, ClanNote, Clans, Judged, alone, member_of};
use crate::item::{Counterpart, EconomyReason, ItemInstance, NewItem, Receive, SlotRef};
use crate::social::actor::Step;
use crate::social::market::stored;
use crate::social::{CharacterSide, Handing, SocialChange, SocialRefusal};
use crate::trade::may_not_be_traded;

/// The slot pieces go to, and the stack that lies there.
type Target<'a> = (i32, Option<&'a CharacterItem>);

impl<R> Clans<R> {
    /// The slots of a bank.
    fn bank_slots(&self) -> i32 {
        self.rules.bank.slots.min(CLAN_BANK_CONTAINER.1)
    }

    /// The clan of `by`, who has the bank open.
    fn at_bank(&self, by: CharacterId, at: Timestamp) -> Result<&ClanState, SocialRefusal> {
        let state = self.own(by)?;
        let open = self.bank_lock.at(state.clan.id, at);
        if open.is_some_and(|open| open.holder == by) {
            Ok(state)
        } else {
            Err(SocialRefusal::BankNotOpen)
        }
    }

    /// Whether the bank of `state` takes something in.
    fn takes_in(&self, state: &ClanState, at: Timestamp) -> bool {
        state.clan.grade >= self.rules.bank.grade && has_premium(state, at)
    }

    /// The bank as `by`, who has it open, sees it.
    pub(super) fn bank_view(&self, by: CharacterId, at: Timestamp) -> Option<ClanAnswer> {
        let state = self.own(by).ok()?;
        let open = self.bank_lock.at(state.clan.id, at)?;
        let rank = member_of(state, by)?.authority;
        Some(ClanAnswer::Bank {
            clan: std::sync::Arc::clone(state),
            can_withdraw: may(rank, ClanRight::BankWithdraw),
            has_premium: has_premium(state, at),
            remaining: at.duration_until(open.until),
        })
    }

    pub(super) fn bank_open(
        &self,
        by: CharacterId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.own(by)?;
        let clan = state.clan.id;
        if let Some(open) = self.bank_lock.at(clan, at)
            && open.holder != by
        {
            let holder = member_of(state, open.holder);
            return Ok(Step::Answer(ClanAnswer::BankInUse {
                by: open.holder,
                name: holder.map_or_else(String::new, |holder| holder.name.clone()),
            }));
        }
        // A bank that takes nothing in opens for what still lies there.
        let is_empty = state.bank.is_empty() && state.clan.balances.bank_gold == 0;
        if is_empty && state.clan.grade < self.rules.bank.grade {
            return Err(SocialRefusal::GradeTooLow);
        }
        if is_empty && !has_premium(state, at) {
            return Err(SocialRefusal::BankClosed);
        }
        // The holder who opens it once more keeps its time.
        let until = match self.bank_lock.at(clan, at) {
            Some(open) => open.until,
            None => at
                .checked_add(self.rules.bank.session)
                .map_err(|_| SocialRefusal::Invalid)?,
        };
        Ok(Step::Remember {
            note: ClanNote::BankOpened {
                clan,
                holder: by,
                until,
                had_premium: has_premium(state, at),
                at,
            },
        })
    }

    pub(super) fn end_bank_sessions(&self, at: Timestamp) -> Judged {
        let ended: Vec<(CharacterId, CloseReason)> = self
            .bank_lock
            .sessions()
            .filter_map(|(clan, open)| {
                let has_lost_premium = || {
                    let state = self.clans.get(&clan);
                    open.had_premium && state.is_some_and(|state| !has_premium(state, at))
                };
                let reason = if open.until <= at {
                    CloseReason::SessionExpired
                } else if has_lost_premium() {
                    CloseReason::PremiumExpired
                } else {
                    return None;
                };
                Some((open.holder, reason))
            })
            .collect();
        if ended.is_empty() {
            Step::Answer(ClanAnswer::Done)
        } else {
            Step::Remember {
                note: ClanNote::BankEnded { ended },
            }
        }
    }

    /// What the window of `by` hears of `answer` to its request `topic`.
    pub(super) fn bank_word(
        &self,
        by: CharacterId,
        topic: BankTopic,
        answer: &ClanAnswer,
    ) -> Option<BankWord> {
        let content = |state: &ClanState| BankContent {
            rows: state.bank.clone(),
            coins: state.clan.balances.bank_gold,
        };
        Some(match (topic, answer) {
            (_, ClanAnswer::BankInUse { name, .. }) => BankWord::InUse(name.clone()),
            (BankTopic::Look, ClanAnswer::Bank { clan, .. }) => BankWord::Looked(content(clan)),
            (
                _,
                ClanAnswer::Bank {
                    clan,
                    can_withdraw,
                    has_premium,
                    remaining,
                },
            ) => BankWord::Opened {
                content: content(clan),
                can_withdraw: *can_withdraw,
                has_premium: *has_premium,
                remaining_s: i32::try_from(remaining.as_secs()).unwrap_or(i32::MAX),
            },
            // The change is in memory by now.
            (BankTopic::Operation, _) => BankWord::Done(content(self.own(by).ok()?)),
            _ => return None,
        })
    }

    fn stack_limit(&self, item: ItemId) -> Option<u32> {
        self.content.items.get(item)?.stack_limit()
    }

    /// Whether `count` pieces of `item` fit onto the stack `held` of the bank.
    fn joins(&self, held: &CharacterItem, item: &ItemInstance, count: u32) -> bool {
        let Ok(there) = ItemInstance::from_stored(held) else {
            return false;
        };
        let sum = there.amount.checked_add(count);
        there.stacks_with(item)
            && sum
                .zip(self.stack_limit(item.item))
                .is_some_and(|(sum, limit)| sum <= limit)
    }

    /// Where `count` pieces of `item` go in the bank of `state`: into `wished`, or where there is room.
    fn target<'a>(
        &self,
        state: &'a ClanState,
        item: &ItemInstance,
        count: u32,
        wished: Option<i32>,
    ) -> Result<Target<'a>, SocialRefusal> {
        let slots = self.bank_slots();
        let in_slot = |slot: i32| state.bank.iter().find(|held| held.slot_number == slot);
        if let Some(slot) = wished {
            if !(0..slots).contains(&slot) {
                return Err(SocialRefusal::Invalid);
            }
            return match in_slot(slot) {
                None => Ok((slot, None)),
                Some(held) if self.joins(held, item, count) => Ok((slot, Some(held))),
                Some(_) => Err(SocialRefusal::BankSlotTaken),
            };
        }
        let mut held = state.bank.iter();
        if let Some(held) = held.find(|held| self.joins(held, item, count)) {
            return Ok((held.slot_number, Some(held)));
        }
        let free = (0..slots).find(|slot| in_slot(*slot).is_none());
        Ok((free.ok_or(SocialRefusal::BankFull)?, None))
    }

    pub(super) fn bank_deposit(
        &self,
        by: CharacterId,
        item: ItemInstance,
        count: u32,
        wished: Option<i32>,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.at_bank(by, at)?;
        if !self.takes_in(state, at) {
            return Err(SocialRefusal::BankClosed);
        }
        if may_not_be_traded(&item).is_some() || item.expires_at.is_some() {
            return Err(SocialRefusal::Untradeable);
        }
        if count == 0 {
            return Err(SocialRefusal::Invalid);
        }
        if count > item.amount {
            return Err(SocialRefusal::NotEnoughItems);
        }
        let amount = i32::try_from(count).map_err(|_| SocialRefusal::Invalid)?;
        let (slot, there) = self.target(state, &item, count, wished)?;
        let (serial, held) = match there {
            Some(there) => (there.serial, there.amount),
            None if count == item.amount => (item.serial.0, 0),
            None => (self.draw_serial()?, 0),
        };
        let pieces = held.checked_add(amount).ok_or(SocialRefusal::Invalid)?;
        let lies = match there {
            Some(there) => CharacterItem {
                amount: pieces,
                ..there.clone()
            },
            None => stored(&item, serial, pieces, CLAN_BANK_CONTAINER.0, slot)
                .ok_or(SocialRefusal::Invalid)?,
        };
        let clan = state.clan.id;
        let change = ClanChange::BankDeposit {
            clan,
            member: by,
            source: item.serial.0,
            item: BankItem {
                serial,
                item_id: item.item.0,
                amount,
                slot,
            },
            held,
            gate: BankGate {
                minimum_grade: self.rules.bank.grade,
                duration: item.duration,
            },
        };
        Ok(Step::Pay {
            side: CharacterSide {
                gold_delta: 0,
                give: Handing::Exactly { item, count },
                receive: Vec::new(),
                reason: EconomyReason::Server(ServerEconomyReason::ClanBankDeposit),
                counterpart: Counterpart::Clan(Some(clan)),
            },
            change: SocialChange::Clan(change),
            note: ClanNote::Banked {
                clan,
                item: Box::new(lies),
            },
        })
    }

    /// The stack `serial` in the slot `slot`: a view that is older than the bank names another one.
    fn banked(
        state: &ClanState,
        slot: i32,
        serial: ItemSerial,
    ) -> Result<&CharacterItem, SocialRefusal> {
        let mut bank = state.bank.iter();
        bank.find(|held| (held.slot_number, held.serial) == (slot, serial.0))
            .ok_or(SocialRefusal::NoBankItem)
    }

    pub(super) fn bank_withdraw(
        &self,
        by: CharacterId,
        (slot, serial): (i32, ItemSerial),
        (count, into): (u32, Option<SlotRef>),
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        self.with_right(by, ClanRight::BankWithdraw)?;
        let state = self.at_bank(by, at)?;
        let row = Self::banked(state, slot, serial)?;
        let held = ItemInstance::from_stored(row).map_err(|_| SocialRefusal::Invalid)?;
        if count == 0 {
            return Err(SocialRefusal::Invalid);
        }
        if count > held.amount {
            return Err(SocialRefusal::NotEnoughItems);
        }
        // Whole, under its own serial, into a free slot; a part joins a stack of the bag or becomes one. The
        // slot the client named comes first when it takes them.
        let part = || NewItem {
            amount: count,
            ..NewItem::from(held)
        };
        let receive = match (count == held.amount, into) {
            (true, None) => Receive::Existing(held),
            (true, Some(to)) => Receive::ExistingAt(held, to),
            (false, None) => Receive::New(part()),
            (false, Some(to)) => Receive::NewAt(part(), to),
        };
        let clan = state.clan.id;
        let change = ClanChange::BankWithdraw {
            clan,
            by,
            item: BankItem {
                serial: row.serial,
                item_id: row.item_id,
                amount: i32::try_from(count).map_err(|_| SocialRefusal::Invalid)?,
                slot,
            },
            held: row.amount,
        };
        Ok(Step::Pay {
            side: CharacterSide {
                gold_delta: 0,
                give: Handing::Nothing,
                receive: vec![receive],
                reason: EconomyReason::Server(ServerEconomyReason::ClanBankWithdrawal),
                counterpart: Counterpart::Clan(Some(clan)),
            },
            change: SocialChange::Clan(change.clone()),
            note: ClanNote::Change { change, at },
        })
    }

    pub(super) fn bank_move(
        &self,
        by: CharacterId,
        (slot, serial): (i32, ItemSerial),
        to: i32,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        self.with_right(by, ClanRight::BankWithdraw)?;
        let state = self.at_bank(by, at)?;
        let row = Self::banked(state, slot, serial)?;
        if slot == to || !(0..self.bank_slots()).contains(&to) {
            return Err(SocialRefusal::Invalid);
        }
        let other = state.bank.iter().find(|held| held.slot_number == to);
        let change = ClanChange::BankMove {
            clan: state.clan.id,
            by,
            item: BankItem {
                serial: row.serial,
                item_id: row.item_id,
                amount: row.amount,
                slot,
            },
            to,
            other: other.map(|held| held.serial),
        };
        Ok(alone(change, at))
    }

    /// `delta` coins go in, or come out below 0.
    pub(super) fn bank_coins(
        &self,
        by: CharacterId,
        delta: i64,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.at_bank(by, at)?;
        let held = state.clan.balances.bank_gold;
        let after = held.checked_add(delta).ok_or(SocialRefusal::Invalid)?;
        let reason = match delta {
            0 => return Err(SocialRefusal::Invalid),
            1.. => {
                if !self.takes_in(state, at) {
                    return Err(SocialRefusal::BankClosed);
                }
                if after > self.rules.bank.coins_max {
                    return Err(SocialRefusal::BankFull);
                }
                ServerEconomyReason::ClanBankDeposit
            }
            _ => {
                self.with_right(by, ClanRight::BankWithdraw)?;
                if after < 0 {
                    return Err(SocialRefusal::BankTooPoor);
                }
                ServerEconomyReason::ClanBankWithdrawal
            }
        };
        let clan = state.clan.id;
        let change = ClanChange::BankCoins {
            clan,
            by,
            delta,
            held_before: held,
            minimum_grade: self.rules.bank.grade,
        };
        Ok(Step::Pay {
            side: CharacterSide {
                gold_delta: delta.checked_neg().ok_or(SocialRefusal::Invalid)?,
                give: Handing::Nothing,
                receive: Vec::new(),
                reason: EconomyReason::Server(reason),
                counterpart: Counterpart::Clan(Some(clan)),
            },
            change: SocialChange::Clan(change.clone()),
            note: ClanNote::Change { change, at },
        })
    }

    /// A number for a part of a stack.
    fn draw_serial(&self) -> Result<i64, SocialRefusal> {
        let serials = self.serials.as_ref().ok_or(SocialRefusal::NotYet)?;
        Ok(serials.borrow_mut().draw().0)
    }
}
