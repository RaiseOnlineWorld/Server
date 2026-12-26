//! The bingo card of the New Year (Phase 7 Task 29, K309 (1); `docs/phase-7/re-daily.md` 7-23, the RE answers B1
//! to B7 of `docs/phase-9/re-p9-bingo-task29.md`, the official card of 2026-12-22 in
//! `docs/phase-7/new-year-official-20261222.md` section 3).
//!
//! **The card.** Three rows of nine cells; five cells of a row hold a number, four are empty (0). Every number
//! stands in the column of its ten: 1 to 10 in column 1, up to 81 to 90 in column 9. No number is twice on a
//! card. One card per account and bingo event (B5), stored in `game.account_bingo_*` ([`ro_db::BingoWrite`]).
//! How the official server draws it is not known: here each row takes five columns at random and each of them a
//! number of its ten that the card does not hold yet, from a seed of the account and the bingo event, so the
//! card the window shows before the first chip is the one the first chip stores (`guessed`).
//!
//! **A chip** (`Server_RegisterBingoNumberCoupon`, the chip's item id and its inventory slot) is the card's own
//! chip, `content.bingo_event.chip_item_id`: the client's `IsActiveYearBingoCoupon` tests one exact item id
//! (800655000 for 2027), and the chips of older years do not register (`docs/phase-9/re-p9-bingo-coupon-register.md`
//! Q1 to Q3). The client does not say which number it registers, and the chip carries none (Q4; its `Duration`
//! is 100 for every chip, B7): the server chooses, here the first number of the card that is not marked yet, row
//! by row, column by column (`guessed`, the simplest rule). The mark that completes a row gives the row's reward (B4: row n gives reward
//! n) in the same transaction and answers `RET_SUCCESS_AND_GIVE_REWARD_ROW<n>`; any other mark answers
//! `RET_BINGONUM_SET_SUCCESS`.
//!
//! **A draw ticket** (`Server_BuyDrawTicketAfterBingo`) costs the event's gold price; one may be bought per
//! completed row (`guessed`). `DrawTicket` is their count (B2).
//!
//! **The answer** ([`card_answer`]): `Client_GetBingoTicketData` with the card, the step's code and `Status` true
//! for a success, false for a refusal ([`status_of`], P9-128, `guessed`); with no bingo running
//! `RET_DEFAULT_STRUCT_VALUE` and `Status` false (B6).

use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};
use ro_content::Content;
use ro_content::bingo::{BingoEvent, BingoReward};
use ro_db::{BingoCell, BingoWrite, NewBingoCard, StoredBingoCard};
use ro_protocol::enums::{
    EBingoRetCodeFromNodeServer as Code, EGiveItemType, EGoldLossType, EItemDeleteOperationType,
    ItemFlag,
};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{
    BingoEventRowData, BingoEventRowNumberInfo, BingoEventTicketGenerateResultInfo,
    ExchangeRewardItemInfo, SpecificColorInfo,
};
use ro_util::{AccountId, Gold, ItemId};

use crate::item::wire::runes_of;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, Give, ItemTxn, NewItem, Receive, SlotRef,
    TxnAction, TxnId, TxnLimits, TxnRequest, plan,
};
use crate::player::{Player, RuneSlot};

/// Rows of a card (official).
pub const ROWS: usize = 3;
/// Cells of a row, one per column of ten (official).
pub const COLUMNS: usize = 9;
/// Numbers in a row (official).
pub const NUMBERS_PER_ROW: usize = 5;
/// Numbers of one column: its ten.
const PER_COLUMN: usize = 10;
/// The highest number of a card.
const NUMBER_MAX: usize = PER_COLUMN * COLUMNS;

/// The economy reason of a mark: the chip used up (`DeleteOperationUserSelf`, `guessed`: no member names the
/// bingo), the row's reward received (`EGiveItemType::BingoReward`).
const MARK_REASON: EconomyReason = EconomyReason::ItemService {
    gain: EGiveItemType::BingoReward,
    removal: EItemDeleteOperationType::DeleteOperationUserSelf,
    fee: None,
};
/// The economy reason of a draw ticket's price.
const TICKET_REASON: EconomyReason = EconomyReason::Gold(EGoldLossType::BingoDrawTicketCost);

/// A bingo request of the client, decoded once in the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BingoRpc {
    /// `Server_GetBingoTicketInformation`: the player opens the bingo window.
    Fetch,
    /// `Server_RegisterBingoNumberCoupon`: the chip `item` in the inventory slot `slot`, both as sent.
    Register {
        /// `ItemId`.
        item: i32,
        /// `itemslot`.
        slot: i32,
    },
    /// `Server_BuyDrawTicketAfterBingo`.
    BuyDrawTicket,
}

/// The account's cards, by bingo event (`CharacterEntry::bingo`); the server's copy of the store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BingoCards {
    cards: Vec<StoredBingoCard>,
}

impl BingoCards {
    /// The cards as the database holds them.
    pub fn from_stored(cards: &[StoredBingoCard]) -> Self {
        Self {
            cards: cards.to_vec(),
        }
    }

    /// The card of the bingo event `event`, if the account has one.
    pub fn of(&self, event: i32) -> Option<&StoredBingoCard> {
        self.cards.iter().find(|card| card.event == event)
    }

    /// Apply phase, after the commit: the step `write` is taken.
    pub(crate) fn take(&mut self, write: &BingoWrite) {
        let Some(card) = write.applied_to(&self.cards) else {
            return;
        };
        self.cards.retain(|held| held.event != card.event);
        self.cards.push(card);
    }
}

/// A card: the numbers of each row by column, 0 = empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BingoCard {
    /// Row by row, column by column.
    pub rows: [[u8; COLUMNS]; ROWS],
}

impl BingoCard {
    /// The card of `account` in the bingo event `event` (module documentation): the same for both every time.
    pub fn of(account: AccountId, event: i32) -> Self {
        let seed = account.0.cast_unsigned().rotate_left(32) ^ u64::from(event.cast_unsigned());
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut rows = [[0; COLUMNS]; ROWS];
        let mut used = [false; NUMBER_MAX + 1];
        for row in &mut rows {
            let mut columns: [usize; COLUMNS] = std::array::from_fn(|column| column);
            // The first five of a shuffle are the row's columns.
            for i in 0..NUMBERS_PER_ROW {
                let j = rng.random_range(i..COLUMNS);
                columns.swap(i, j);
            }
            for &column in &columns[..NUMBERS_PER_ROW] {
                let first = column * PER_COLUMN + 1;
                let free: Vec<usize> = (first..first + PER_COLUMN)
                    .filter(|number| !used[*number])
                    .collect();
                // Three rows never use up the ten numbers of one column.
                let Some(&number) = free.get(rng.random_range(0..free.len().max(1))) else {
                    continue;
                };
                used[number] = true;
                row[column] = u8::try_from(number).unwrap_or(0);
            }
        }
        Self { rows }
    }

    /// The card as it is stored by its first chip: the cells with a number.
    pub fn new_card(&self) -> NewBingoCard {
        let mut cells = Vec::new();
        for (row, numbers) in (1_i16..).zip(&self.rows) {
            for (column, number) in (1_i16..).zip(numbers) {
                if *number != 0 {
                    cells.push(BingoCell {
                        row,
                        column,
                        number: i16::from(*number),
                        registered_at: None,
                    });
                }
            }
        }
        NewBingoCard {
            cells,
            rows: i16::try_from(ROWS).unwrap_or(0),
        }
    }

    /// The card as the client sees it before its first chip.
    pub fn stored(&self, event: i32) -> StoredBingoCard {
        StoredBingoCard {
            event,
            draw_tickets: 0,
            cells: self.new_card().cells,
            rewarded: Vec::new(),
        }
    }
}

/// The card of `account` in `event`: the stored one, or the one its first chip will store.
pub fn card_of(cards: &BingoCards, account: AccountId, event: i32) -> StoredBingoCard {
    cards
        .of(event)
        .cloned()
        .unwrap_or_else(|| BingoCard::of(account, event).stored(event))
}

/// The record of a reward of the card.
fn reward(given: &BingoReward) -> ExchangeRewardItemInfo {
    ExchangeRewardItemInfo {
        item_num: given.item.0,
        amount: i32::try_from(given.count).unwrap_or(i32::MAX),
        duration: given.duration,
        remaining_rental_time: 0,
        expiration_time: 0,
        b_flag: given.flag,
        rune_details: runes_of(&[RuneSlot::default(); 4]),
        droprate: given.drop_rate,
    }
}

/// Unix seconds of a mark as the client takes them (B3: an i32 of seconds).
fn seconds(at: jiff::Timestamp) -> i32 {
    i32::try_from(at.as_second()).unwrap_or(i32::MAX)
}

/// Row `row` (1 to 3) as the client takes it: nine cells, an empty one 0.
fn row_of(card: &StoredBingoCard, row: i16) -> BingoEventRowData {
    let numbers = (1..=i16::try_from(COLUMNS).unwrap_or(0))
        .map(|column| {
            card.cells
                .iter()
                .find(|cell| cell.row == row && cell.column == column)
                .map_or(
                    BingoEventRowNumberInfo {
                        number: 0,
                        register_time: 0,
                    },
                    |cell| BingoEventRowNumberInfo {
                        number: i32::from(cell.number),
                        register_time: cell.registered_at.map_or(0, seconds),
                    },
                )
        })
        .collect();
    let reward_time = card
        .rewarded
        .iter()
        .find(|(rewarded, _)| *rewarded == row)
        .map_or(0, |(_, at)| seconds(*at));
    BingoEventRowData {
        numbers,
        reward_time,
    }
}

fn empty_row() -> BingoEventRowData {
    BingoEventRowData {
        numbers: Vec::new(),
        reward_time: 0,
    }
}

/// `Client_GetBingoTicketData` with `card` of the running `event` and the step's `code`.
pub fn card_answer(
    event: &BingoEvent,
    card: &StoredBingoCard,
    code: Code,
) -> social::ClientGetBingoTicketDataParams {
    let [r, g, b] = event.background;
    social::ClientGetBingoTicketDataParams {
        bingo_result_info: Some(BingoEventTicketGenerateResultInfo {
            row1: row_of(card, 1),
            row2: row_of(card, 2),
            row3: row_of(card, 3),
            ticket_bg_color: SpecificColorInfo { r, g, b },
            status: status_of(code),
            ret_code: u8::from(code),
            rewards: event.all_rewards().map(reward).collect(),
            draw_ticket: card.draw_tickets,
        }),
    }
}

/// `Status` beside `code`: the answer's overall success flag (P9-128, `re-c2-p9-128-bingo-coupon.md`), true for a
/// fetch, a mark, a row reward and a bought draw ticket, false for every refusal (`guessed`: the native handler's
/// branch on it is not read).
pub fn status_of(code: Code) -> bool {
    matches!(
        code,
        Code::RetFetchDataSuccess
            | Code::RetBingonumSetSuccess
            | Code::RetSuccessAndGiveRewardRow1
            | Code::RetSuccessAndGiveRewardRow2
            | Code::RetSuccessAndGiveRewardRow3
            | Code::RetBuyDrawTicketStatusSuccess
    )
}

/// The answer without a running bingo (B6).
pub fn closed_answer() -> social::ClientGetBingoTicketDataParams {
    social::ClientGetBingoTicketDataParams {
        bingo_result_info: Some(BingoEventTicketGenerateResultInfo {
            row1: empty_row(),
            row2: empty_row(),
            row3: empty_row(),
            ticket_bg_color: SpecificColorInfo {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            },
            status: false,
            ret_code: u8::from(Code::RetDefaultStructValue),
            rewards: Vec::new(),
            draw_ticket: 0,
        }),
    }
}

/// The code of a step whose transaction was refused after it was planned with `code`.
pub fn failure_of(code: Code) -> Code {
    match code {
        Code::RetBuyDrawTicketStatusSuccess => Code::RetBuyDrawTicketStatusFailed,
        _ => Code::RetBingonumSetFailed,
    }
}

/// The success code of a mark that completes `row`, or of a plain mark.
fn mark_code(rewarded_row: Option<i16>) -> Code {
    match rewarded_row {
        Some(1) => Code::RetSuccessAndGiveRewardRow1,
        Some(2) => Code::RetSuccessAndGiveRewardRow2,
        Some(3) => Code::RetSuccessAndGiveRewardRow3,
        _ => Code::RetBingonumSetSuccess,
    }
}

/// The chip of the request: the inventory slot `slot` holds the item `item`, the card's own chip, not locked.
fn chip_at(player: &Player, event: &BingoEvent, item: i32, slot: i32) -> Option<SlotRef> {
    let at = u16::try_from(slot)
        .ok()
        .and_then(|index| SlotRef::new(Container::Inventory, index))?;
    let held = player.inventory.get(at)?;
    let is_chip = held.item == ItemId(item) && held.item == event.chip;
    (is_chip && !player.inventory.is_locked(at)).then_some(at)
}

/// The cell the next chip marks: the first number not marked, row by row, column by column (`guessed`).
pub fn next_cell(card: &StoredBingoCard) -> Option<BingoCell> {
    let mut cells: Vec<&BingoCell> = card.cells.iter().collect();
    cells.sort_by_key(|cell| (cell.row, cell.column));
    cells
        .into_iter()
        .find(|cell| cell.registered_at.is_none())
        .copied()
}

/// A planned step: its transaction and the code it answers with once committed.
#[derive(Debug)]
pub struct BingoStep {
    /// The transaction.
    pub txn: ItemTxn,
    /// The code once committed.
    pub code: Code,
    /// The signed change of gold.
    pub delta: Gold,
}

/// Plans the chip `item` in `slot` for `player`'s card of the running `event` at `now`.
///
/// # Errors
/// `RET_BINGONUM_SET_FAILED`: not a chip, the card is full, the reward does not fit.
pub fn plan_register(
    player: &Player,
    event: &BingoEvent,
    (item, slot): (i32, i32),
    content: &Content,
    gold_carry_cap: Gold,
    now: jiff::Timestamp,
) -> Result<BingoStep, Code> {
    let failed = Code::RetBingonumSetFailed;
    let at = chip_at(player, event, item, slot).ok_or(failed)?;
    let stored = player.bingo.of(event.id);
    let card = card_of(&player.bingo, player.account, event.id);
    let cell = next_cell(&card).ok_or(failed)?;
    let is_last_of_row = card
        .cells
        .iter()
        .filter(|other| other.row == cell.row && other.column != cell.column)
        .all(|other| other.registered_at.is_some());
    let is_given = card.rewarded.iter().any(|(row, _)| *row == cell.row);
    let rewarded_row = (is_last_of_row && !is_given).then_some(cell.row);
    let mut receive = Vec::new();
    for given in rewarded_row.map_or(&[][..], |row| event.rewards_of(row)) {
        let flag = ItemFlag::try_from(given.flag).map_err(|_| failed)?;
        receive.push(Receive::New(NewItem {
            flag,
            ..NewItem::plain(given.item, given.count, given.duration)
        }));
    }
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive,
            give: vec![Give { at, count: 1 }],
            gold_delta: 0,
            reason: MARK_REASON,
            counterpart: Counterpart::None,
        }),
    };
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, gold_carry_cap),
        request,
    )
    .map_err(|error| {
        tracing::debug!(character_id = player.character.0, %error, "bingo chip refused");
        failed
    })?;
    let new_card = stored
        .is_none()
        .then(|| BingoCard::of(player.account, event.id).new_card());
    Ok(BingoStep {
        txn: txn.with_bingo(BingoWrite::Mark {
            event: event.id,
            new_card,
            row: cell.row,
            column: cell.column,
            rewarded_row,
            at: now,
        }),
        code: mark_code(rewarded_row),
        delta: Gold(0),
    })
}

/// Plans a draw ticket for `player`'s card of the running `event`.
///
/// # Errors
/// `RET_BUY_DRAW_TICKET_STATUS_ERRORED` without a stored card, `..._NOT_COMPLETED_ROW` without a completed row,
/// `..._ALREADY_BUYED` with a ticket for every completed row, `..._FAILED` without the gold.
pub fn plan_buy(
    player: &Player,
    event: &BingoEvent,
    content: &Content,
    gold_carry_cap: Gold,
) -> Result<BingoStep, Code> {
    let card = player
        .bingo
        .of(event.id)
        .ok_or(Code::RetBuyDrawTicketStatusErrored)?;
    if card.completed_rows() == 0 {
        return Err(Code::RetBuyDrawTicketNotCompletedRow);
    }
    if card.draw_tickets >= card.completed_rows() {
        return Err(Code::RetBuyDrawTicketAlreadyBuyed);
    }
    let price = event.draw_ticket_price;
    if player.gold.0 < price.0 {
        return Err(Code::RetBuyDrawTicketStatusFailed);
    }
    let delta = Gold(price.0.saturating_neg());
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give: Vec::new(),
            gold_delta: delta.0,
            reason: TICKET_REASON,
            counterpart: Counterpart::None,
        }),
    };
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, gold_carry_cap),
        request,
    )
    .map_err(|error| {
        tracing::debug!(character_id = player.character.0, %error, "bingo draw ticket refused");
        Code::RetBuyDrawTicketStatusFailed
    })?;
    Ok(BingoStep {
        txn: txn.with_bingo(BingoWrite::BuyDrawTicket { event: event.id }),
        code: Code::RetBuyDrawTicketStatusSuccess,
        delta,
    })
}

#[cfg(test)]
mod tests;
