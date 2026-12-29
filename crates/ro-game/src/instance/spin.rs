//! The spin board in the instance (Phase 7 Task 28, [`crate::daily::spin_board`]). What the clan socket asks waits for
//! the end of the apply phase; a spin is one item transaction with the price, the prize and the day's count, and it is
//! answered after the commit.
//!
//! A wheel that is on costs coins, experience or battle points and holds items (`ro_content::spin_board` refuses
//! every other one at the boot). Experience and battle points travel in the spin's transaction as its price
//! ([`ro_db::PricePoints`], P9-481); the experience is the one within the level, so a spin never lowers it.

use std::num::NonZeroU16;
use std::sync::Arc;

use jiff::Timestamp;
use ro_content::Content;
use ro_content::spin_board::SpinCurrency;
use ro_db::{PricePoints, RewardWrite, SpinCount};
use ro_util::{CharacterId, Gold};
use tokio::sync::oneshot;

use super::{Instance, InstancePlayer};
use crate::daily::spin_board::{
    SpinFailure, SpinInput, SpinPlay, SpinRefusal, SpinResult, Spinner, check, results,
};
use crate::game_day::{DAILY_RESET_MINUTE_UTC, game_day};
use crate::item::service::admitted;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, ItemTxn, NewItem, Receive, TxnAction,
    TxnError, TxnId, TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::moderation::punishment::Forbidden;
use crate::unit::PlayerId;

/// A spin whose transaction waits for its commit.
#[derive(Debug)]
struct Spinning {
    character: CharacterId,
    wheel: i16,
    result: SpinResult,
    reply: oneshot::Sender<Result<SpinResult, SpinFailure>>,
}

/// The spins of the instance.
#[derive(Debug, Default)]
pub(super) struct Spins {
    inbox: Vec<SpinInput>,
    under_way: Vec<Spinning>,
}

/// The transaction of one spin and what it gives.
fn plan_spin(
    who: &InstancePlayer,
    play: &SpinPlay,
    content: &Content,
    gold_carry_cap: Gold,
    now: Timestamp,
) -> Result<(ItemTxn, SpinResult), SpinFailure> {
    const ONE: NonZeroU16 = NonZeroU16::MIN;
    let player = &who.player;
    let group = content
        .spin_board
        .get(play.wheel)
        .filter(|group| group.is_enabled)
        .ok_or(SpinFailure::Refused(SpinRefusal::NotOffered))?;
    let limits = TxnLimits::for_player(player, gold_carry_cap);
    let carried = player
        .inventory
        .total_weight(&content.items)
        .map_err(|_| SpinFailure::NotDone)?;
    let has_premium = player
        .premiums
        .entries()
        .iter()
        .any(|entry| player.premiums.works_here(entry) && !entry.has_ended(now.as_second()));
    let balance = match group.currency {
        SpinCurrency::Gold => player.gold.0,
        SpinCurrency::BattlePoint => player.loyalty,
        // Not while another price in experience waits (P9-481, plan rule 4).
        SpinCurrency::Experience if player.writes_level_and_experience() => player.exp.0,
        SpinCurrency::Experience | SpinCurrency::RiseCash => 0,
    };
    let spinner = Spinner {
        level: u16::try_from(player.level).unwrap_or(0),
        has_premium,
        balance,
        free_slots: u32::try_from(player.inventory.free_slots(Container::Inventory)).unwrap_or(0),
        free_weight: u64::from(TxnLimits::max_weight_of(player).saturating_sub(carried)),
        gold_room: gold_carry_cap.0.saturating_sub(player.gold.0),
        spun: play.spun,
    };
    let today = game_day(now, DAILY_RESET_MINUTE_UTC);
    let weight_of = |item| u32::try_from(content.items.get(item)?.item.weight).ok();
    let order = check(group, &spinner, ONE, today, weight_of).map_err(SpinFailure::Refused)?;
    let field = results(group, ONE, play.seed)
        .into_iter()
        .next()
        .ok_or(SpinFailure::NotDone)?;
    let own_duration = || content.items.get(field.item).map(|def| def.item.duration);
    let result = SpinResult {
        item: field.item,
        count: field.count.get(),
        duration: field.duration.or_else(own_duration).unwrap_or(0),
    };
    let new = NewItem::plain(result.item, result.count, result.duration);
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(new)],
            give: Vec::new(),
            gold_delta: match order.currency {
                SpinCurrency::Gold => order.price.saturating_neg(),
                _ => 0,
            },
            reason: EconomyReason::SPIN,
            counterpart: Counterpart::None,
        }),
    };
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &limits,
        request,
    )
    .map_err(|error| {
        let is_room = matches!(error, TxnError::NoRoom | TxnError::Overweight);
        tracing::warn!(character_id = player.character.0, %error, "spin refused by the item core");
        if is_room {
            SpinFailure::Refused(SpinRefusal::Room)
        } else {
            SpinFailure::NotDone
        }
    })?;
    let count = SpinCount {
        group_type: group.group_type,
        day: order.count_after.day.0,
        spins: 1,
        limit: group
            .daily_spin_limit
            .map(|limit| i16::try_from(limit).unwrap_or(i16::MAX)),
    };
    let points = |battle_points, experience| PricePoints {
        carried: None,
        battle_points,
        experience,
    };
    let write = match order.currency {
        SpinCurrency::Gold => RewardWrite::Spin(count),
        SpinCurrency::BattlePoint => RewardWrite::Points {
            price: points(order.price, 0),
            spin: Some(count),
        },
        SpinCurrency::Experience => RewardWrite::Points {
            price: points(0, order.price),
            spin: Some(count),
        },
        SpinCurrency::RiseCash => return Err(SpinFailure::Refused(SpinRefusal::NotOffered)),
    };
    Ok((txn.with_reward(write), result))
}

impl Instance {
    /// Input phase: kept for [`Self::serve_spins`].
    pub(super) fn keep_spin_input(&mut self, input: SpinInput) {
        self.spins.inbox.push(input);
    }

    /// End of the apply phase: the answers of finished spins, then the new requests.
    pub(super) fn serve_spins(&mut self) {
        self.answer_spins();
        for input in std::mem::take(&mut self.spins.inbox) {
            match input {
                SpinInput::Balance { character, reply } => {
                    let gold = self
                        .player_id(character)
                        .and_then(|id| self.players.get(id))
                        .map(|placed| placed.player.gold.0);
                    if let Some(gold) = gold {
                        let _ = reply.send(gold);
                    }
                }
                SpinInput::Play(play) => self.start_spin(play),
            }
        }
    }

    fn start_spin(&mut self, play: SpinPlay) {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let now =
            Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH);
        let Some(id) = self.player_id(play.character) else {
            return;
        };
        if self.is_refused(id, Forbidden::Spin) {
            let _ = play.reply.send(Err(SpinFailure::Forbidden));
            return;
        }
        let is_waiting = self
            .spins
            .under_way
            .iter()
            .any(|spin| spin.character == play.character);
        let planned = match self.players.get(id) {
            Some(who)
                if !is_waiting
                    && who.player.room.is_none()
                    && admitted(who, self.tick_at).is_ok() =>
            {
                plan_spin(who, &play, &content, cap, now)
            }
            _ => Err(SpinFailure::Busy),
        };
        let failure = match planned {
            Ok((txn, result)) => {
                if self.start_noticed_txn(id, txn, TxnNotice::Changed) {
                    self.spins.under_way.push(Spinning {
                        character: play.character,
                        wheel: play.wheel,
                        result,
                        reply: play.reply,
                    });
                    return;
                }
                SpinFailure::NotDone
            }
            Err(failure) => failure,
        };
        let _ = play.reply.send(Err(failure));
    }

    fn is_spin_pending(&self, id: PlayerId, wheel: i16) -> bool {
        self.players.get(id).is_some_and(|placed| {
            placed.player.pending_txns().iter().any(|pending| {
                pending
                    .txn
                    .reward()
                    .and_then(RewardWrite::spin)
                    .is_some_and(|spin| spin.group_type == wheel)
            })
        })
    }

    fn answer_spins(&mut self) {
        for spin in std::mem::take(&mut self.spins.under_way) {
            // Who left gets no answer: the prize, if it was paid, is in the bag of the next login.
            let Some(id) = self.player_id(spin.character) else {
                continue;
            };
            if self.is_spin_pending(id, spin.wheel) {
                self.spins.under_way.push(spin);
                continue;
            }
            let is_paid = self
                .players
                .get_mut(id)
                .is_some_and(|placed| placed.player.rewards.take_spin(spin.wheel));
            let answer = if is_paid {
                Ok(spin.result)
            } else {
                Err(SpinFailure::NotDone)
            };
            let _ = spin.reply.send(answer);
        }
    }
}
