//! The lucky draw and the spin board between the clan sockets of `ro-social`, the instances and the database (Phase 7
//! Tasks 28 and 30b).
//!
//! **What a player pays for** is carried out by its instance: this desk only hands the request over. What the
//! windows show is read from the database when a window asks; nothing is kept here.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::future::BoxFuture;
use rand::CryptoRng;
use ro_content::Content;
use ro_content::lucky_draw::{COIN_ITEM, EntryChoice, LuckyDraw, LuckyDrawId, PrizeLine};
use ro_db::{EventRunId, LuckyDrawRepo, OpenRound, SoldTicket, SpinRepo};
use ro_game::daily::spin_board::{DaySpins, SpinFailure, SpinInput, SpinPlay, SpinResult};
use ro_game::event::message::{EventInput, LuckyInput};
use ro_game::fair_draw::DrawSeed;
use ro_game::instance::InstanceInput;
use ro_game::world::WorldHandle;
use ro_protocol::enums::EGiveItemType;
use ro_social::lucky::{
    DrawEntry, DrawFacts, JoinChoice, LISTED_PLAYERS, LuckyReply, LuckyRequest, Participant, Prize,
    PrizeItem, REQUEST_EVENT, Requirement, RequirementKind, WinnerEntry,
};
use ro_social::spin::{SpinAnswer, SpinAsk, SpinReward};
use ro_social::{ClanSockets, GameDesk, LuckyAnswer};
use ro_util::{CharacterId, Clock, ItemId};
use tokio::sync::{mpsc, oneshot};

use crate::logging::subsystem;

/// The results of the past a window shows (ours, `guessed`).
const PAST_SPINS: i64 = 50;
/// The shortest time between two reports of one draw to all sockets (ours, `guessed`): many tickets are one report.
const NEWS_CLOCK: Duration = Duration::from_secs(1);

/// The desk.
pub struct Games {
    world: WorldHandle,
    content: Arc<Content>,
    draws: LuckyDrawRepo,
    spins: SpinRepo,
    clock: Arc<dyn Clock>,
    seeds: Mutex<Box<dyn CryptoRng + Send>>,
}

fn small(number: i64) -> u32 {
    u32::try_from(number.max(0)).unwrap_or(u32::MAX)
}

fn prize_items(content: &Content, lines: &[PrizeLine]) -> Vec<PrizeItem> {
    lines
        .iter()
        .map(|line| {
            let duration = content
                .items
                .get(line.item)
                .map_or(0, |def| def.item.duration);
            PrizeItem::new(line.item.0, line.count.get(), duration)
        })
        .collect()
}

fn requirements(draw: &LuckyDraw) -> Vec<Requirement> {
    let gold = (draw.price.gold > 0).then_some(Requirement {
        kind: RequirementKind::Gold,
        item_id: COIN_ITEM.0,
        quantity: draw.price.gold,
    });
    let items = draw.price.items.iter().map(|(item, quantity)| Requirement {
        kind: RequirementKind::Item,
        item_id: item.0,
        quantity: *quantity,
    });
    gold.into_iter().chain(items).collect()
}

/// The entry option of a join (RE E8) as the draw's tables name it: `GOLD` is the Coin, `ITEM` any other item; `None`
/// = the kind does not fit the item.
fn entry_choice(choice: JoinChoice) -> Option<EntryChoice> {
    let item = ItemId(choice.item_id);
    let fits = match choice.kind {
        RequirementKind::Gold => item == COIN_ITEM,
        RequirementKind::Item => item != COIN_ITEM,
    };
    fits.then_some(EntryChoice {
        item,
        quantity: choice.quantity,
    })
}

fn participant(ticket: SoldTicket) -> Participant {
    Participant {
        name: ticket.name,
        character_id: ticket.character.0,
        total: small(ticket.tickets.into()),
    }
}

impl Games {
    /// The desk over World, the content and the database.
    pub fn new(
        world: WorldHandle,
        content: Arc<Content>,
        pool: &ro_db::PgPool,
        clock: Arc<dyn Clock>,
        seeds: Box<dyn CryptoRng + Send>,
    ) -> Self {
        Self {
            world,
            content,
            draws: LuckyDrawRepo::new(pool.clone()),
            spins: SpinRepo::new(pool.clone()),
            clock,
            seeds: Mutex::new(seeds),
        }
    }

    fn draw(&self, draw: i32) -> Option<&LuckyDraw> {
        self.content.lucky_draws.get(LuckyDrawId(draw))
    }

    fn entry(&self, round: &OpenRound) -> Option<DrawEntry> {
        const MS_PER_S: i64 = 1_000;
        let draw = self.draw(round.draw)?;
        let facts = DrawFacts {
            id: round.run.0,
            lucky_id: round.draw,
            title: draw.title.clone(),
            requirements: requirements(draw),
            rewards: draw
                .prizes
                .iter()
                .map(|lines| Prize {
                    reward: prize_items(&self.content, lines),
                })
                .collect(),
            players: small(round.players),
            minimum_players: draw.minimum_participants,
            maximum_players: draw.maximum_participants,
            maximum_tickets: draw.maximum_tickets_per_player,
        };
        let now = self.clock.unix_millis().div_euclid(MS_PER_S);
        Some(DrawEntry::active(facts, round.ends_at?.as_second(), now))
    }

    async fn open_rounds(&self) -> Vec<OpenRound> {
        self.draws.open_rounds().await.unwrap_or_else(|error| {
            tracing::warn!(target: subsystem::SOCIAL, %error, "running lucky draws not read");
            Vec::new()
        })
    }

    async fn named(&self, run: EventRunId, only_winners: bool, limit: i64) -> Vec<SoldTicket> {
        let rows = self.draws.named_tickets(run, only_winners, limit).await;
        rows.unwrap_or_else(|error| {
            tracing::warn!(target: subsystem::SOCIAL, %error, "tickets of a lucky draw not read");
            Vec::new()
        })
    }

    async fn best(&self, run: EventRunId) -> Vec<Participant> {
        let limit = i64::try_from(LISTED_PLAYERS).unwrap_or(i64::MAX);
        let rows = self.named(run, false, limit).await;
        rows.into_iter().map(participant).collect()
    }

    async fn winners(&self, run: EventRunId) -> Option<LuckyReply> {
        let round = match self.draws.round(run).await {
            Ok(round) => round.filter(|round| round.is_finished)?,
            Err(error) => {
                tracing::warn!(target: subsystem::SOCIAL, %error, "lucky draw not read");
                return None;
            }
        };
        let draw = self.draw(round.draw)?;
        let prize_of = |group: i16| {
            let index = usize::try_from(group).ok()?.checked_sub(1)?;
            draw.prizes.get(index)
        };
        let winners = self
            .named(run, true, i64::MAX)
            .await
            .into_iter()
            .map(|ticket| WinnerEntry {
                deposit: small(ticket.tickets.into()),
                // A player that won several prizes lists all of them (official: several tickets, several prizes).
                rewards: ticket
                    .winning_groups
                    .iter()
                    .filter_map(|group| prize_of(*group))
                    .flat_map(|lines| prize_items(&self.content, lines))
                    .collect(),
                name: ticket.name,
            })
            .collect();
        Some(LuckyReply::Winners {
            winners,
            event: REQUEST_EVENT,
        })
    }

    async fn answer_lucky(&self, by: CharacterId, ask: LuckyRequest) -> Option<LuckyAnswer> {
        let shown = match ask {
            LuckyRequest::Join { id, choice } => return self.join(by, id, choice).await,
            LuckyRequest::List => LuckyReply::List {
                results: self
                    .open_rounds()
                    .await
                    .iter()
                    .filter_map(|round| self.entry(round))
                    .collect(),
                event: REQUEST_EVENT,
            },
            LuckyRequest::Detail { id } => {
                let rounds = self.open_rounds().await;
                let round = rounds.iter().find(|round| round.run.0 == id)?;
                LuckyReply::Detail {
                    results: Box::new(self.entry(round)?),
                    total_ticket: u64::try_from(round.tickets).unwrap_or(0),
                    event: REQUEST_EVENT,
                }
            }
            LuckyRequest::Participants { id } => LuckyReply::Participants {
                results: self.best(EventRunId(id)).await,
                event: REQUEST_EVENT,
            },
            LuckyRequest::Winners { id } => self.winners(EventRunId(id)).await?,
            LuckyRequest::Joined => {
                let mut results = Vec::new();
                for round in self.open_rounds().await {
                    let owned = self.draws.tickets_of(round.run, by).await;
                    if matches!(owned, Ok(Some(_))) {
                        results.extend(self.entry(&round));
                    }
                }
                LuckyReply::Joined {
                    results,
                    event: REQUEST_EVENT,
                }
            }
        };
        Some(LuckyAnswer::Shown(shown))
    }

    /// Hands the request to the instance of the player. What becomes of it the player reads in the game, and every
    /// socket hears of the ticket ([`spread`]).
    async fn join(
        &self,
        by: CharacterId,
        id: i64,
        choice: Option<JoinChoice>,
    ) -> Option<LuckyAnswer> {
        let refused = |text: &str| {
            Some(LuckyAnswer::Line {
                is_success: false,
                text: text.to_owned(),
            })
        };
        // One round sells at a time, so the number is only checked: another one is over.
        if !self.open_rounds().await.iter().any(|r| r.run.0 == id) {
            return refused("This lucky draw sells no tickets any more.");
        }
        // The chosen entry option (RE E8): its kind must fit its item; the event service checks it against the draw.
        let choice = match choice.map(entry_choice) {
            None => None,
            Some(Some(choice)) => Some(choice),
            Some(None) => return refused("This is no entry option of the lucky draw."),
        };
        let input = InstanceInput::Event(EventInput::Lucky(LuckyInput::Ask {
            character: by,
            choice,
        }));
        if self.hand_over(by, input).await {
            None
        } else {
            refused("You are not in the game.")
        }
    }

    async fn hand_over(&self, to: CharacterId, input: InstanceInput) -> bool {
        match self.world.instance_of(to).await {
            Ok(Some(instance)) => instance.tx.send(input).await.is_ok(),
            _ => false,
        }
    }

    fn wheels(&self) -> Vec<(i16, Vec<SpinReward>)> {
        let shown = |item: ro_util::ItemId, count, duration: Option<i32>| SpinReward {
            item: item.0,
            count,
            duration: duration.unwrap_or_else(|| self.own_duration(item)),
            expires: 0,
            rental: 0,
            flag: 0,
        };
        self.content
            .spin_board
            .offered()
            .map(|wheel| {
                let fields = wheel.items.iter();
                let pool = fields.map(|field| shown(field.item, field.count.get(), field.duration));
                (wheel.group_type, pool.collect())
            })
            .collect()
    }

    fn own_duration(&self, item: ro_util::ItemId) -> i32 {
        self.content
            .items
            .get(item)
            .map_or(0, |def| def.item.duration)
    }

    async fn answer_spin(&self, by: CharacterId, ask: SpinAsk) -> Option<SpinAnswer> {
        match ask {
            SpinAsk::Games => Some(SpinAnswer::Games(self.wheels())),
            SpinAsk::Balance => {
                let (reply, coins) = oneshot::channel();
                let input = SpinInput::Balance {
                    character: by,
                    reply,
                };
                self.hand_over(by, InstanceInput::Spin(Box::new(input)))
                    .await;
                coins.await.ok().map(SpinAnswer::Balance)
            }
            SpinAsk::Play { wheel } => Some(match self.spin(by, wheel).await {
                Ok(won) => SpinAnswer::Won(SpinReward {
                    item: won.item.0,
                    count: won.count,
                    duration: won.duration,
                    expires: 0,
                    rental: 0,
                    flag: 0,
                }),
                Err(failure) => SpinAnswer::Refused(failure.text().to_owned()),
            }),
            SpinAsk::History { .. } => {
                let reason = i16::from(u8::from(EGiveItemType::SpinBoardEvent));
                match self.spins.past(by, reason, PAST_SPINS).await {
                    Ok(rows) => Some(SpinAnswer::History(
                        rows.into_iter()
                            .map(|row| SpinReward {
                                item: row.item_id,
                                count: small(row.amount.into()),
                                duration: self.own_duration(ro_util::ItemId(row.item_id)),
                                expires: 0,
                                rental: 0,
                                flag: 0,
                            })
                            .collect(),
                    )),
                    Err(error) => {
                        tracing::warn!(target: subsystem::SOCIAL, %error, "past spins not read");
                        None
                    }
                }
            }
        }
    }

    async fn spin(&self, by: CharacterId, wheel: i16) -> Result<SpinResult, SpinFailure> {
        let spun = match self.spins.last_day(by, wheel).await {
            Ok(day) => day.map_or_else(DaySpins::default, |(day, count)| DaySpins {
                day: ro_game::game_day::GameDay(day),
                count: u16::try_from(count).unwrap_or(0),
            }),
            Err(error) => {
                tracing::warn!(target: subsystem::SOCIAL, %error, "spins of a player not read");
                return Err(SpinFailure::NotDone);
            }
        };
        let seed = {
            let mut seeds = self.seeds.lock().unwrap_or_else(PoisonError::into_inner);
            DrawSeed::draw(&mut **seeds)
        };
        let (reply, answer) = oneshot::channel();
        let play = SpinPlay {
            character: by,
            wheel,
            spun,
            seed,
            reply,
        };
        let input = InstanceInput::Spin(Box::new(SpinInput::Play(play)));
        if !self.hand_over(by, input).await {
            return Err(SpinFailure::Busy);
        }
        // Dropped when the player left before the commit: a paid prize is in its bag at the next login.
        answer.await.unwrap_or(Err(SpinFailure::Busy))
    }

    /// The report of a sold ticket for every socket; `None` = the round sells no more.
    async fn sold(&self, run: EventRunId) -> Option<LuckyReply> {
        let rounds = self.open_rounds().await;
        let round = rounds.iter().find(|round| round.run == run)?;
        Some(LuckyReply::LuckyJoined {
            max_joiner: self.draw(round.draw)?.maximum_participants,
            active_lucky_id: run.0,
            current_joiner: small(round.players),
            results: self.best(run).await,
            event: REQUEST_EVENT,
        })
    }
}

/// [`Games`] as the clan sockets ask it.
pub struct GamesDesk(pub Arc<Games>);

impl GameDesk for GamesDesk {
    fn lucky(&self, by: i64, ask: LuckyRequest) -> BoxFuture<'static, Option<LuckyAnswer>> {
        let games = Arc::clone(&self.0);
        Box::pin(async move { games.answer_lucky(CharacterId(by), ask).await })
    }

    fn spin(&self, by: i64, ask: SpinAsk) -> BoxFuture<'static, Option<SpinAnswer>> {
        let games = Arc::clone(&self.0);
        Box::pin(async move { games.answer_spin(CharacterId(by), ask).await })
    }
}

/// Tells every clan socket of the draws whose tickets changed, each at most once a second. Ends with the event
/// service.
pub async fn spread(
    games: Arc<Games>,
    sockets: ClanSockets,
    mut news: mpsc::UnboundedReceiver<EventRunId>,
) {
    while let Some(first) = news.recv().await {
        tokio::time::sleep(NEWS_CLOCK).await;
        let mut runs = std::collections::BTreeSet::from([first]);
        while let Ok(run) = news.try_recv() {
            runs.insert(run);
        }
        for run in runs {
            if let Some(report) = games.sold(run).await {
                sockets.lucky_news(&report);
            }
        }
    }
}

#[cfg(test)]
mod entry_choice_tests {
    use super::*;

    /// RE E8: `GOLD` names the Coin, `ITEM` any other item; a kind that does not fit its item is no option.
    #[test]
    fn the_kind_of_a_choice_has_to_fit_its_item() {
        let choice = |kind, item_id| JoinChoice {
            kind,
            item_id,
            quantity: 50,
        };
        assert_eq!(
            entry_choice(choice(RequirementKind::Item, 508_210_007)),
            Some(EntryChoice {
                item: ItemId(508_210_007),
                quantity: 50
            })
        );
        assert_eq!(
            entry_choice(choice(RequirementKind::Gold, COIN_ITEM.0)),
            Some(EntryChoice {
                item: COIN_ITEM,
                quantity: 50
            })
        );
        assert_eq!(
            entry_choice(choice(RequirementKind::Gold, 508_210_007)),
            None
        );
        assert_eq!(
            entry_choice(choice(RequirementKind::Item, COIN_ITEM.0)),
            None
        );
    }
}
