//! The account bank in the simulation (Phase 4 Task 8): the characters of one account, of which one
//! plays at a time, and the bank requests through their handlers.

use super::*;
use ro_game::equipment::WearKind;
use ro_game::item::bank::{bank_request, gold_request};
use ro_protocol::enums::{EBankaServer, ServerEconomyReason};

/// `ServerBankaIslem(Type, BankSlotIndex, TargetSlot, Amount)`.
pub type BankAsk = (EBankaServer, i32, i32, i32);

/// The bank's part of [`Stats`] (Phase 4 Task 8).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BankStats {
    /// Requests planned into an exchange, and those sent while one waited: none may be planned.
    pub planned: usize,
    pub while_pending: usize,
    /// Committed operations: pieces across the owner, of them those that split or merged a stack and
    /// those that carried a use kept in memory; swaps inside the bank; gold.
    pub transfers: usize,
    pub split_or_merged: usize,
    pub carried: usize,
    pub swaps: usize,
    pub gold_moves: usize,
    /// Entries of another character of the account than the last one, and of them those whose bank
    /// another character had changed.
    pub relogs: usize,
    pub inherited: usize,
    /// Items whose time passed in the bank (K191).
    pub expired: usize,
    /// Wears of the weapon in hand, and deposits that took a wear no save had written into the bank.
    pub wears: usize,
    pub worn_deposits: usize,
    /// Transfers of flagged pieces.
    pub flagged: usize,
}

impl AntiDupeSim {
    pub(super) fn account_of(&self, character: CharacterId) -> AccountId {
        self.chars
            .iter()
            .find(|c| c.id == character)
            .map(|c| c.account)
            .unwrap()
    }

    /// The accounts of the characters, each once.
    pub(super) fn accounts(&self) -> BTreeSet<AccountId> {
        self.chars.iter().map(|c| c.account).collect()
    }

    /// The other characters of `who`'s account.
    pub(super) fn mates(&self, who: usize) -> Vec<usize> {
        (0..self.chars.len())
            .filter(|i| *i != who && self.chars[*i].account == self.chars[who].account)
            .collect()
    }

    /// Whether `who` may enter: World loads a character once every job of its account's last player
    /// is done, and never beside another character of the account.
    pub(super) fn account_is_free(&self, who: usize) -> bool {
        !self.stub.unfinished(self.chars[who].id)
            && self.mates(who).into_iter().all(|mate| {
                !self.stub.unfinished(self.chars[mate].id)
                    && !matches!(self.chars[mate].at, At::In { .. })
            })
    }

    /// Counts the entry of another character of the account than the last one.
    pub(super) fn note_relog(&mut self, who: usize, entry: &ro_db::CharacterEntry) {
        let last = self.last_played.insert(self.chars[who].account, who);
        if last.is_some_and(|last| last != who) {
            self.stub.stats.bank.relogs += 1;
            let banked = entry
                .items
                .iter()
                .any(|i| i.container == ro_db::BANK_CONTAINER.0);
            if banked || entry.bank_money > 0 {
                self.stub.stats.bank.inherited += 1;
            }
        }
    }

    /// The character of the first account that plays now; the first one while none does.
    pub fn playing(&self) -> usize {
        (0..self.chars.len())
            .find(|who| self.player(*who).is_some())
            .unwrap_or(0)
    }

    /// The player logs out of `who` and enters with `other`, a character of the same account.
    pub fn relog(&mut self, who: usize, other: usize) {
        assert!(self.mates(who).contains(&other));
        if self.placed(who).is_none() {
            return;
        }
        self.leave(who, LeaveReason::Logout, 0);
        self.chars[who].relog_to = Some(other);
    }

    /// `ServerBankaIslem` of `who` at the banker, through its handler as the inbound seam calls it.
    /// Whether an exchange was planned.
    pub fn bank(
        &mut self,
        who: usize,
        (operation, bank_slot, target_slot, amount): BankAsk,
    ) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let params = pawn::ServerBankaIslemParams {
            npc: Some(self.level_npc(channel, BANKER)),
            banka_server: Some(operation),
            bank_slot_index: Some(bank_slot),
            target_slot: Some(target_slot),
            amount: Some(amount),
        };
        let now = self.clock.now();
        self.at_the_banker(channel, player, |placed, view| {
            bank_request(placed, player, &params, view, now)
        })
    }

    /// `BankaGoldIslemServer` of `who`: type 1 takes `amount` out, type 2 puts it in.
    pub fn bank_gold(&mut self, who: usize, kind: u8, amount: u64) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let params = pawn::BankaGoldIslemServerParams {
            b_type: Some(kind),
            new_gold: Some(amount),
            p_target_npc: Some(self.level_npc(channel, BANKER)),
        };
        let now = self.clock.now();
        self.at_the_banker(channel, player, |placed, view| {
            gold_request(placed, player, &params, view, now)
        })
    }

    /// One landed hit of `damage` by `who`: the weapon in hand wears in memory (K171 (1)).
    pub fn wear(&mut self, who: usize, damage: i32) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let instance = &mut self.channels[channel].instance;
        let Some(limits) = instance.txn_limits(player) else {
            return;
        };
        let Some(placed) = instance.player(player) else {
            return;
        };
        let worn = ro_game::equipment::wear_effect(
            &placed.player,
            player,
            &self.content.items,
            &limits,
            WearKind::Dealt,
            damage,
        );
        if let Some(effect) = worn {
            self.stub.stats.bank.wears += 1;
            instance.apply(&mut vec![effect]);
            self.settle_requests();
        }
    }

    fn at_the_banker(
        &mut self,
        channel: usize,
        player: PlayerId,
        handler: impl Fn(
            &ro_game::instance::InstancePlayer,
            &ro_game::instance::InstanceView<'_>,
        ) -> Vec<Effect>,
    ) -> bool {
        let instance = &mut self.channels[channel].instance;
        let Some(placed) = instance.player(player) else {
            return false;
        };
        let pending = placed.player.has_pending_txn();
        let mut effects = handler(placed, &instance.view());
        let planned = effects
            .iter()
            .any(|effect| matches!(effect, Effect::ItemTxnNoticed { .. }));
        if pending {
            self.stub.stats.bank.while_pending += 1;
            assert!(!planned, "a bank request beside a pending exchange");
        }
        if planned {
            self.stub.stats.bank.planned += 1;
        }
        instance.apply(&mut effects);
        self.settle_requests();
        planned
    }
}

/// The pieces of `items` per item and flag.
fn marked(items: &[CharacterItem]) -> BTreeMap<(i32, i32), i64> {
    let mut pieces = BTreeMap::new();
    for item in items {
        *pieces
            .entry((item.item_id, i32::from(item.item_flag)))
            .or_default() += i64::from(item.amount);
    }
    pieces
}

/// A bank transfer keeps the flag of every piece (no stack joins one that differs): only the uses it
/// carried are missing afterwards.
pub(super) fn same_marks(
    before: &[CharacterItem],
    after: &[CharacterItem],
    record: &ItemTxnRecord,
) {
    let mut expected = marked(before);
    for use_of in &record.carried {
        let item = before.iter().find(|i| i.serial == use_of.serial).unwrap();
        *expected
            .entry((item.item_id, i32::from(item.item_flag)))
            .or_default() -= i64::from(use_of.by);
    }
    expected.retain(|_, n| *n != 0);
    assert_eq!(
        marked(after),
        expected,
        "a bank transfer changed the flag of pieces: {record:?}"
    );
}

/// Counts what the committed `record` did at the bank; `before`: the items stored until then.
pub(super) fn note_bank(stats: &mut BankStats, record: &ItemTxnRecord, before: &[CharacterItem]) {
    if record.bank_gold.is_some() {
        stats.gold_moves += 1;
    }
    if !logged(record, true).is_empty() {
        stats.transfers += 1;
        if !record
            .ops
            .iter()
            .any(|op| matches!(op, ItemOpRecord::Move { .. }))
        {
            stats.split_or_merged += 1;
        }
        if !record.carried.is_empty() {
            stats.carried += 1;
        }
        let stored = |serial: &i64| before.iter().find(|i| i.serial == *serial);
        let is_flagged = |serial| stored(serial).is_some_and(|i| i.item_flag != 0);
        if record.ops.iter().any(|op| match op {
            ItemOpRecord::Move { serial, .. }
            | ItemOpRecord::SetAmount { serial, .. }
            | ItemOpRecord::Delete { serial, .. } => is_flagged(serial),
            _ => false,
        }) {
            stats.flagged += 1;
        }
        if record.ops.iter().any(|op| match op {
            ItemOpRecord::SetDuration { serial, to, .. } => {
                stored(serial).is_some_and(|i| i.duration != *to)
            }
            _ => false,
        }) {
            stats.worn_deposits += 1;
        }
    }
    let bank = ro_db::BANK_CONTAINER.0;
    if !expired_items(record).is_empty() {
        stats.expired += record
            .ops
            .iter()
            .filter(|op| matches!(op, ItemOpRecord::Delete { at, .. } if at.container == bank))
            .count();
    }
    if record.ops.iter().any(|op| match op {
        ItemOpRecord::Move { from, to, .. } => from.container == bank && to.container == bank,
        ItemOpRecord::Swap { a, b } => a.0.container == bank && b.0.container == bank,
        _ => false,
    }) {
        stats.swaps += 1;
    }
}

/// Whether an item row of `reason` moves pieces between a character and its account's bank: they change hands, none is
/// made or destroyed (Phase 4 Task 8).
pub(super) fn is_bank_transfer(reason: i32) -> bool {
    [
        ServerEconomyReason::BankDeposit,
        ServerEconomyReason::BankWithdrawal,
    ]
    .into_iter()
    .any(|bank| i32::from(u16::from(bank)) == reason)
}

/// The pieces the item rows of `record` name: of the rows of a bank transfer when `bank`, else of every
/// other row.
pub(super) fn logged(record: &ItemTxnRecord, bank: bool) -> BTreeMap<ItemId, i64> {
    totals_of(record.log.iter().filter_map(|entry| match entry {
        ro_db::EconomyLogEntry::Item {
            item_id,
            amount,
            reason,
            ..
        } if is_bank_transfer(i32::from(reason.get())) == bank => {
            Some((ItemId(*item_id), i64::from(amount.get())))
        }
        _ => None,
    }))
}
