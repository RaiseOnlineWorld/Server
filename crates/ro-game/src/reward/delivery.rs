//! The item transactions of rewards, planned and started by the player's instance.
//!
//! - [`plan_delivery`]: as many waiting lines as fit now. What does not fit stays where it is.
//! - [`plan_claim`]: an online player takes the reward of an event. What does not fit into the bag, and
//!   what a save delivers, is written as waiting in the same transaction, so a full bag never loses a reward
//!   and never stops the claim.
//!
//! An item is made when it is delivered: its time starts then, and its binding is the one the reward was
//! stored with. An end that is a fixed date and has passed meanwhile stays that date; the sweep of ended
//! items takes the item away and logs it, like any other.

use jiff::{SignedDuration, Timestamp};
use ro_content::ItemTable;
use ro_db::{
    EventKey, PendingReward, RewardBasis, RewardContent, RewardItem, RewardLineRow, RewardSource,
    RewardWrite,
};
use ro_protocol::enums::{EGiveItemType, EGoldLossType, ItemFlag};
use ro_util::Gold;

use crate::item::{
    Counterpart, EconomyReason, Exchange, ItemTxn, NewItem, Receive, TxnAction, TxnError, TxnId,
    TxnLimits, TxnRequest, plan,
};
use crate::player::Player;

/// `expiration_time` below this counts minutes from the receipt, from it on it is a Unix time
/// (`content.event_completion_reward`, decision of 14g).
const FIRST_UNIX_TIME: i32 = 10_000_000;

/// The reason of a reward in the economy log: the client's own enums name each source.
pub fn reason_of(source: RewardSource) -> EconomyReason {
    let (gain, gold) = match source {
        RewardSource::LuckyDraw => (
            EGiveItemType::LuckyDrawWinner,
            EGoldLossType::LuckyDrawWinner,
        ),
        RewardSource::LuckyDrawRefund => (
            EGiveItemType::LuckyDrawCancelled,
            EGoldLossType::LuckyDrawCancelled,
        ),
        RewardSource::Bingo => (EGiveItemType::BingoReward, EGoldLossType::EventReward),
        RewardSource::EventRoom
        | RewardSource::EventRun
        | RewardSource::Ranking
        | RewardSource::CollectionRace
        | RewardSource::EntryKey => (EGiveItemType::EventReward, EGoldLossType::EventReward),
    };
    EconomyReason::Reward { gain, gold }
}

/// The item of a line, made at `now`.
fn new_item(item: &RewardItem, now: Timestamp) -> Option<NewItem> {
    let expires_at = match item.expiration_time {
        0 => None,
        minutes if minutes < FIRST_UNIX_TIME => Some(
            now.checked_add(SignedDuration::from_mins(i64::from(minutes)))
                .ok()?,
        ),
        seconds => Some(Timestamp::from_second(i64::from(seconds)).ok()?),
    };
    Some(NewItem {
        flag: ItemFlag::try_from(u8::try_from(item.flag).ok()?).ok()?,
        expires_at,
        remaining_rental_time: item.remaining_rental_time,
        ..NewItem::plain(item.item, u32::try_from(item.count).ok()?, item.duration)
    })
}

/// Whether a line was refused because the player has no room for it now, or can never be given.
fn is_for_later(error: TxnError) -> bool {
    matches!(
        error,
        TxnError::NoRoom | TxnError::Overweight | TxnError::GoldCap | TxnError::SlotLocked(_)
    )
}

/// What became of a line.
enum Tried {
    Taken,
    Later,
    Never(String),
}

/// A transaction that grows line by line; each line is judged beside the ones taken before it.
struct Growing<'a> {
    player: &'a Player,
    items: &'a ItemTable,
    limits: TxnLimits,
    now: Timestamp,
    reason: EconomyReason,
    receive: Vec<Receive>,
    gold: i64,
    planned: Option<ItemTxn>,
}

impl<'a> Growing<'a> {
    fn new(
        player: &'a Player,
        items: &'a ItemTable,
        gold_carry_cap: Gold,
        now: Timestamp,
        reason: EconomyReason,
    ) -> Self {
        Self {
            player,
            items,
            limits: TxnLimits::for_player(player, gold_carry_cap),
            now,
            reason,
            receive: Vec::new(),
            gold: 0,
            planned: None,
        }
    }

    /// Adds an item or gold; every other content is the caller's.
    fn add(&mut self, content: &RewardContent) -> Tried {
        let mut receive = self.receive.clone();
        let mut gold = self.gold;
        match content {
            RewardContent::Item(item) => match new_item(item, self.now) {
                Some(new) => receive.push(Receive::New(new)),
                None => return Tried::Never("a stored value is out of range".to_owned()),
            },
            RewardContent::Gold(amount) => match gold.checked_add(*amount) {
                Some(sum) => gold = sum,
                None => return Tried::Later,
            },
            _ => return Tried::Later,
        }
        let request = TxnRequest {
            id: TxnId::DRAFT,
            character: self.player.character,
            action: TxnAction::Exchange(Exchange {
                receive: receive.clone(),
                give: Vec::new(),
                gold_delta: gold,
                reason: self.reason,
                counterpart: Counterpart::None,
            }),
        };
        match plan(
            &self.player.inventory,
            self.player.gold,
            self.items,
            &self.limits,
            request,
        ) {
            Ok(txn) => {
                self.receive = receive;
                self.gold = gold;
                self.planned = Some(txn);
                Tried::Taken
            }
            Err(error) if is_for_later(error) => Tried::Later,
            Err(error) => Tried::Never(error.to_string()),
        }
    }

    fn finish(self, write: RewardWrite) -> ItemTxn {
        self.planned
            .unwrap_or_else(|| {
                ItemTxn::without_items(self.player.character, 0, self.reason, Counterpart::None)
            })
            .with_reward(write)
    }
}

/// What [`plan_delivery`] found.
#[derive(Debug, Default)]
pub struct Delivery {
    /// The transaction and the lines it delivers; `None` = nothing fits now.
    pub start: Option<(ItemTxn, Vec<i64>)>,
    /// Lines that cannot be given to anybody: an item the content no longer has, a value out of range. They
    /// stay in the database for the operator.
    pub broken: Vec<i64>,
}

/// Plans the delivery of the lines of `waiting` that fit `player` now. One transaction holds the lines of
/// one source, because the economy log names it; the others follow in the next one.
pub fn plan_delivery(
    player: &Player,
    waiting: &[PendingReward],
    items: &ItemTable,
    gold_carry_cap: Gold,
    now: Timestamp,
) -> Delivery {
    let mut delivery = Delivery::default();
    let mut growing: Option<Growing<'_>> = None;
    let mut rows = Vec::new();
    let mut action_points: i32 = 0;
    for line in waiting {
        if line.content.is_settled_by_a_save() {
            continue;
        }
        let reason = reason_of(line.source);
        if growing.as_ref().is_some_and(|g| g.reason != reason) {
            continue;
        }
        let mut trial = match growing.take() {
            Some(growing) => growing,
            None => Growing::new(player, items, gold_carry_cap, now, reason),
        };
        let tried = if let RewardContent::ActionPoints(points) = line.content {
            let sum = action_points.checked_add(points);
            match sum.filter(|sum| player.action_points.checked_add(*sum).is_some()) {
                Some(sum) => {
                    action_points = sum;
                    Tried::Taken
                }
                None => Tried::Later,
            }
        } else {
            trial.add(&line.content)
        };
        match tried {
            Tried::Taken => rows.push(line.id),
            Tried::Later => {}
            Tried::Never(error) => {
                tracing::error!(
                    character_id = player.character.0,
                    pending_reward_id = line.id,
                    error,
                    "a waiting reward cannot be delivered; it stays in the database"
                );
                delivery.broken.push(line.id);
            }
        }
        // A source none of whose lines fits does not hold back the others.
        if !rows.is_empty() {
            growing = Some(trial);
        }
    }
    if let Some(growing) = growing {
        let write = RewardWrite::Deliver {
            rows: rows.clone(),
            action_points,
        };
        delivery.start = Some((growing.finish(write), rows));
    }
    delivery
}

/// Plans that `player` takes the reward `lines` of the event `key` (module documentation). The database
/// refuses it when the reward was paid before, by this way or by the server's own write.
pub fn plan_claim(
    player: &Player,
    key: EventKey,
    basis: RewardBasis,
    lines: &[RewardLineRow],
    items: &ItemTable,
    gold_carry_cap: Gold,
    now: Timestamp,
) -> ItemTxn {
    let reason = reason_of(key.source().0);
    let mut growing = Growing::new(player, items, gold_carry_cap, now, reason);
    let mut waiting = Vec::new();
    for line in lines {
        // A line that can never be given is kept too: it is promised, and the operator finds it there.
        if !matches!(growing.add(&line.content), Tried::Taken) {
            waiting.push(*line);
        }
    }
    growing.finish(RewardWrite::Claim {
        key,
        basis,
        waiting,
    })
}
