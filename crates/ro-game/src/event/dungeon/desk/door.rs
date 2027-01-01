//! The door of the dungeons: who may enter, the way in, and the end of a room ([`super`]). Nothing here is
//! remembered between two calls; every step may be cut off by a stop of the server without a loss, because
//! what costs something is committed with the room record and the next boot releases it.

use std::num::NonZeroU8;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use ro_content::Content;
use ro_content::event::config::{DungeonConfig, DungeonEntryRule, EventConfig};
use ro_content::event::definition::{EventDefinition, RunMode};
use ro_content::event::dungeon::Dungeon;
use ro_content::event::reward::{MatchResult, ResultKey};
use ro_db::{DungeonEntryRepo, EndReason, EnterError, EntryCharge, RoomOpener, UsedEntries};
use ro_protocol::enums::EDungeonType;
use ro_util::{AccountId, CharacterId, Clock, ItemId, ZoneId};
use tokio::sync::oneshot;

use super::DungeonRules;
use crate::daily::count::DayCount;
use crate::event::dungeon::entry::{
    DungeonRefusal, EntryCost, EntryCount, EntryFacts, EntryMember, EntryRefusal, RemainingEntries,
    check_entry,
};
use crate::event::dungeon::group::Groups;
use crate::event::dungeon::port::{
    DungeonInput, DungeonNotice, KeyPayment, MemberFacts, MemberQuestion, RosterMember,
};
use crate::event::dungeon::wire::DungeonLine;
use crate::game_day::{GameDay, game_day};
use crate::instance::InstanceInput;
use crate::reward::choice::{Participant, payments};
use crate::world::event::{
    EnterRoomError, LedgerFuture, OpenedRoom, RoomKeeper, RoomMember, RoomPayment, RoomPlan,
    RoomResult,
};
use crate::world::{HomePlace, RoomEntrant, RoomPlace, WorldHandle};

/// How long an instance may take to say how a player is. It answers within a tick; a longer silence is an
/// instance that stops.
const QUESTION_TIME: Duration = Duration::from_secs(5);
const SECONDS_PER_MINUTE: u64 = 60;

/// Reads the used entries: Postgres in the server, a memory in the tests.
pub trait EntryReader: Send + Sync {
    /// The entries `accounts` used in `zone`; an account that never entered is not in the answer.
    fn used<'a>(
        &'a self,
        accounts: &'a [AccountId],
        zone: ZoneId,
    ) -> LedgerFuture<'a, Result<Vec<UsedEntries>, ro_db::DbError>>;
}

impl EntryReader for DungeonEntryRepo {
    fn used<'a>(
        &'a self,
        accounts: &'a [AccountId],
        zone: ZoneId,
    ) -> LedgerFuture<'a, Result<Vec<UsedEntries>, ro_db::DbError>> {
        Box::pin(DungeonEntryRepo::used(self, accounts, zone))
    }
}

/// What every step needs.
pub(super) struct Door {
    pub world: WorldHandle,
    pub keeper: Arc<RoomKeeper>,
    pub content: Arc<Content>,
    pub entries: Arc<dyn EntryReader>,
    pub groups: Arc<dyn Groups>,
    pub clock: Arc<dyn Clock>,
    /// Draws the rewards of a pool; never locked across an `await`.
    pub rng: Mutex<Box<dyn rand::Rng + Send>>,
    pub rules: DungeonRules,
}

/// A dungeon as the content offers it.
#[derive(Clone, Copy)]
struct Offer<'c> {
    event: &'c EventDefinition,
    config: DungeonConfig,
    dungeon: &'c Dungeon,
}

impl Offer<'_> {
    /// The same dungeon for a player that need not bring a group.
    fn for_one(self) -> Self {
        Self {
            config: DungeonConfig {
                minimum_players: NonZeroU8::MIN,
                ..self.config
            },
            ..self
        }
    }

    /// The difficulty whose levels count. The one of a clan is the strength of its boss, which has no row of its own.
    fn judged_difficulty(&self, entry: &Entry) -> u8 {
        if entry.kind != EDungeonType::Clan {
            return entry.difficulty;
        }
        let mut difficulties = self.dungeon.difficulties.iter();
        difficulties
            .find(|difficulty| difficulty.level_range.is_some())
            .map_or(entry.difficulty, |difficulty| difficulty.index)
    }
}

/// A group on its way into a dungeon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    pub zone: ZoneId,
    pub kind: EDungeonType,
    pub difficulty: u8,
    /// The players, the leader first.
    pub characters: Vec<CharacterId>,
    /// Those of them that wait in the pool.
    pub registered: Vec<CharacterId>,
}

/// A group whose members may all enter.
struct Judged {
    members: Vec<(CharacterId, MemberFacts)>,
    price: Price,
}

#[derive(Clone, Copy)]
enum Price {
    Free,
    Count(GameDay),
    Key(ItemId),
}

/// A dungeon that was opened and entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entered {
    pub room: OpenedRoom,
    /// How long it stays open.
    pub length: Option<Duration>,
}

fn stored(entries: &[UsedEntries], account: AccountId) -> EntryCount {
    EntryCount(
        entries
            .iter()
            .find(|used| used.account == account)
            .map(|used| DayCount {
                day: GameDay(used.day),
                count: u32::try_from(used.count).unwrap_or(0),
            }),
    )
}

impl Door {
    fn today(&self) -> GameDay {
        let now =
            Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH);
        game_day(now, self.rules.reset_minute_utc)
    }

    /// The dungeon of `zone`; `None` for a zone without one, or one the server cannot run yet.
    fn offer(&self, zone: ZoneId) -> Option<Offer<'_>> {
        if !self.rules.open.contains(&zone) {
            return None;
        }
        let dungeon = self.content.dungeons.dungeon(zone)?;
        self.content
            .events
            .definitions()
            .filter(|event| event.zone == Some(zone) && event.run_mode == RunMode::Instance)
            .find_map(|event| match &event.config {
                EventConfig::Dungeon(config) => Some(Offer {
                    event,
                    config: *config,
                    dungeon,
                }),
                _ => None,
            })
    }

    /// Tells `character` something, wherever it plays. A player that is gone, or whose instance is
    /// overloaded, is not told.
    pub(super) async fn tell(&self, character: CharacterId, notice: DungeonNotice) {
        if let Ok(Some(instance)) = self.world.instance_of(character).await {
            let _ = instance.try_submit(InstanceInput::Dungeon(Box::new(DungeonInput::Tell {
                character,
                notice,
            })));
        }
    }

    /// How `character` is; `None` = it is not in the game.
    async fn ask(&self, character: CharacterId, key: Option<ItemId>) -> Option<MemberFacts> {
        let instance = self.world.instance_of(character).await.ok().flatten()?;
        let (reply, answer) = oneshot::channel();
        let question = DungeonInput::Ask(MemberQuestion {
            character,
            key,
            reply,
        });
        instance
            .tx
            .send(InstanceInput::Dungeon(Box::new(question)))
            .await
            .ok()?;
        tokio::time::timeout(QUESTION_TIME, answer).await.ok()?.ok()
    }

    /// The entries `account` has left in `zone`, for the dungeon window; `None` = nothing is told (a key
    /// dungeon, or the database does not answer).
    pub(super) async fn remaining(
        &self,
        account: AccountId,
        has_premium: bool,
        zone: ZoneId,
    ) -> Option<(bool, u32)> {
        let Some(offer) = self.offer(zone) else {
            return RemainingEntries::UnknownDungeon.answer();
        };
        let used = match self.entries.used(&[account], zone).await {
            Ok(used) => used,
            Err(error) => {
                tracing::warn!(account_id = account.0, %error, "used dungeon entries not read");
                return None;
            }
        };
        let used = stored(&used, account).used(self.today(), has_premium, self.rules.renewal);
        RemainingEntries::of(Some(&offer.config.entry), used).answer()
    }

    /// The fewest players of `zone`; `None` = it is closed.
    pub(super) fn fewest(&self, zone: ZoneId) -> Option<u32> {
        let offer = self.offer(zone).filter(|offer| offer.event.is_enabled)?;
        Some(u32::from(offer.config.minimum_players.get()))
    }

    /// How many players a group of the pool for `zone` needs, once every one of `entry` may enter.
    ///
    /// # Errors
    /// The line for the player.
    pub(super) async fn pool_size(&self, entry: &Entry) -> Result<usize, DungeonLine> {
        let offer = self
            .offer(entry.zone)
            .ok_or(DungeonLine::Refused(DungeonRefusal::Closed))?;
        self.judge(&offer.for_one(), entry).await?;
        Ok(usize::from(offer.config.minimum_players.get()))
    }

    /// Asks after everybody and checks the group.
    async fn judge(&self, offer: &Offer<'_>, entry: &Entry) -> Result<Judged, DungeonLine> {
        let key = match offer.config.entry {
            DungeonEntryRule::Key { item_id, .. } => item_id.map(ItemId),
            DungeonEntryRule::Daily(_) => None,
        };
        let mut facts = Vec::with_capacity(entry.characters.len());
        for character in &entry.characters {
            facts.push((*character, self.ask(*character, key).await));
        }
        // A game master alone may look at a dungeon its rule keeps it out of: one whose key nobody can have yet, or
        // one that takes a group (Dragon's Lair: 8, PN 4.0.0). It counts nothing (`guessed`, GM tooling, P11-109: the
        // live read of the level's gate and elevator needs a way in).
        let is_lone_game_master =
            matches!(facts.as_slice(), [(_, Some(only))] if only.is_game_master);
        let keeps_one_out = matches!(
            offer.config.entry,
            DungeonEntryRule::Key { item_id: None, .. }
        ) || offer.config.minimum_players > NonZeroU8::MIN;
        let is_visit = is_lone_game_master && keeps_one_out;
        let config = if is_visit {
            DungeonConfig {
                entry: DungeonEntryRule::Daily(NonZeroU8::MAX),
                minimum_players: NonZeroU8::MIN,
            }
        } else {
            offer.config
        };
        let accounts: Vec<AccountId> = facts
            .iter()
            .filter_map(|(_, facts)| facts.as_ref().map(|facts| facts.account))
            .collect();
        let used = self
            .entries
            .used(&accounts, entry.zone)
            .await
            .map_err(|error| {
                tracing::warn!(zone_id = entry.zone.0, %error, "used dungeon entries not read");
                DungeonLine::Failed
            })?;
        let members: Vec<EntryMember> = facts
            .iter()
            .map(|(character, facts)| EntryMember {
                character: *character,
                // An offline member is refused before its account is looked at.
                account: facts.as_ref().map_or(AccountId(0), |f| f.account),
                is_online: facts.is_some(),
                level: facts.as_ref().map_or(0, |f| f.level),
                is_alive: facts.as_ref().is_some_and(|f| f.is_alive),
                is_trading: facts.as_ref().is_some_and(|f| f.is_busy),
                is_in_duel: facts.as_ref().is_some_and(|f| f.is_in_duel),
                is_in_room: facts.as_ref().is_some_and(|f| f.is_in_room),
                is_registered: entry.registered.contains(character)
                    || facts.as_ref().is_some_and(|f| f.is_registered),
                is_punished: facts.as_ref().is_some_and(|f| match entry.kind {
                    EDungeonType::Solo => f.is_solo_punished,
                    EDungeonType::Group | EDungeonType::Clan | EDungeonType::Raid => {
                        f.is_group_punished
                    }
                }),
                has_premium: facts.as_ref().is_some_and(|f| f.has_premium),
                entries: facts
                    .as_ref()
                    .map_or(EntryCount(None), |f| stored(&used, f.account)),
                keys: facts.as_ref().map_or(0, |f| f.keys),
            })
            .collect();
        let today = self.today();
        let cost = check_entry(
            Some(offer.dungeon),
            offer.judged_difficulty(entry),
            &EntryFacts {
                kind: entry.kind,
                is_enabled: offer.event.is_enabled,
                config,
                members: &members,
                today,
                renewal: self.rules.renewal,
            },
        )
        .map_err(DungeonLine::Refused)?;
        Ok(Judged {
            members: facts
                .into_iter()
                .filter_map(|(character, facts)| Some((character, facts?)))
                .collect(),
            price: match cost {
                _ if is_visit => Price::Free,
                EntryCost::DailyEntry { .. } => Price::Count(today),
                EntryCost::Key(key) => Price::Key(key),
            },
        })
    }

    /// The whole way in: checked, opened, paid, moved. On an error nobody was moved, nothing is paid, and
    /// the room is closed.
    ///
    /// # Errors
    /// The line for whoever asked.
    pub(super) async fn enter(&self, entry: &Entry) -> Result<Entered, DungeonLine> {
        let offer = self
            .offer(entry.zone)
            .ok_or(DungeonLine::Refused(DungeonRefusal::Closed))?;
        // The leader of a clan enters alone; the others follow ([`Self::follow`]).
        let is_clan = entry.kind == EDungeonType::Clan;
        let offer = if is_clan { offer.for_one() } else { offer };
        let judged = self.judge(&offer, entry).await?;
        let members = self.entrants(&offer, &judged)?;
        let length = offer
            .event
            .duration_minutes
            .map(|minutes| Duration::from_secs(u64::from(minutes) * SECONDS_PER_MINUTE));
        let plan = RoomPlan {
            event: offer.event.id,
            room_type: RoomPlan::room_type_of(&self.content, entry.zone),
            occurrence: None,
            zone: entry.zone,
            level_path: offer.event.level_path.clone(),
            difficulty: Some(entry.difficulty),
            opened_by: RoomOpener::Player,
            capacity: if is_clan {
                offer.dungeon.maximum_players(entry.kind)
            } else {
                u32::try_from(members.len()).unwrap_or(u32::MAX)
            },
            roster: roster_of(&judged),
            away_limit: None,
            duration: length,
        };
        let room = self.keeper.open(plan).await.map_err(|error| {
            tracing::warn!(zone_id = entry.zone.0, %error, "dungeon not opened");
            DungeonLine::Failed
        })?;
        let entered = match judged.price {
            Price::Key(key) => self.enter_with_key(room, key, members).await,
            Price::Free | Price::Count(_) => self
                .keeper
                .enter(room, members)
                .await
                .map_err(|error| line_of(&error)),
        };
        if let Err(line) = entered {
            // Gives back whatever is still paid, too.
            self.keeper.close(room.run, EndReason::Cancelled).await;
            return Err(line);
        }
        Ok(Entered { room, length })
    }

    /// The way into a room that is open already, for a member of its clan.
    ///
    /// # Errors
    /// The line for whoever asked; nothing is paid then.
    pub(super) async fn follow(&self, room: OpenedRoom, entry: &Entry) -> Result<(), DungeonLine> {
        let offer = self
            .offer(entry.zone)
            .ok_or(DungeonLine::Refused(DungeonRefusal::Closed))?
            .for_one();
        let judged = self.judge(&offer, entry).await?;
        let members = self.entrants(&offer, &judged)?;
        self.keeper
            .enter(room, members)
            .await
            .map_err(|error| line_of(&error))
    }

    /// The members with their places in the room and at home.
    fn entrants(&self, offer: &Offer<'_>, judged: &Judged) -> Result<Vec<RoomMember>, DungeonLine> {
        let zones = &self.content.zones;
        let level = offer.event.level_path.as_deref().unwrap_or_default();
        judged
            .members
            .iter()
            .map(|(character, facts)| {
                let start = zones
                    .start_point(level, facts.nation)
                    .or_else(|| zones.start_points(level).first())
                    .ok_or_else(|| {
                        tracing::error!(level_path = level, "dungeon level without a start point");
                        DungeonLine::Failed
                    })?;
                let fallback = self
                    .content
                    .classes
                    .starts()
                    .find(|row| row.race == facts.race && row.nation == facts.nation)
                    .map(|row| HomePlace {
                        zone: row.zone_id,
                        channel: None,
                        place: RoomPlace {
                            position: row.location_cm,
                            rotation_yaw: row.rotation_yaw_deg,
                        },
                    });
                Ok(RoomMember {
                    entrant: RoomEntrant {
                        character: *character,
                        team: None,
                        start: RoomPlace {
                            position: start.location_cm,
                            rotation_yaw: start.rotation_yaw_deg,
                        },
                        fallback,
                    },
                    charge: match judged.price {
                        Price::Free => EntryCharge::Free,
                        Price::Count(day) => EntryCharge::Count { day: day.0 },
                        Price::Key(item) => EntryCharge::Item { item, count: 1 },
                    },
                })
            })
            .collect()
    }

    /// The entry of one player with a key: its own item transaction takes the key and writes the room
    /// record, then World moves it.
    async fn enter_with_key(
        &self,
        room: OpenedRoom,
        key: ItemId,
        members: Vec<RoomMember>,
    ) -> Result<(), DungeonLine> {
        let [only] = members.as_slice() else {
            // Several bags are several transactions: a group could not pay as one.
            tracing::error!(room_run = room.run.0, "a key dungeon takes one player only");
            return Err(DungeonLine::Refused(DungeonRefusal::Kind));
        };
        let character = only.entrant.character;
        let instance = self
            .world
            .instance_of(character)
            .await
            .ok()
            .flatten()
            .ok_or(DungeonLine::Failed)?;
        let (reply, paid) = oneshot::channel();
        let payment = DungeonInput::PayKey(KeyPayment {
            character,
            key,
            entry: self.keeper.batch(room, &members),
            reply,
        });
        instance
            .tx
            .send(InstanceInput::Dungeon(Box::new(payment)))
            .await
            .map_err(|_| DungeonLine::Failed)?;
        match paid.await {
            Ok(true) => self
                .keeper
                .enter_paid(room, members)
                .await
                .map_err(|error| line_of(&error)),
            // Refused: the key is in the bag.
            Ok(false) => Err(DungeonLine::Failed),
            // The player left, or the answer of the database was lost. If the record is there the key comes
            // back; if it is written later still, the end of the room gives it back or it is refused.
            Err(_) => {
                self.keeper.release(room.run, character).await;
                Err(DungeonLine::Failed)
            }
        }
    }

    /// The final boss is dead: settles and pays the room. Returns who was inside, the players sent to town after
    /// [`DungeonRules::linger`]; `None` = it had ended before.
    pub(super) async fn finish(
        &self,
        room: OpenedRoom,
        difficulty: u8,
    ) -> Option<Vec<CharacterId>> {
        let roll = self.keeper.settle(room.run).await?;
        let everybody = |characters: &[CharacterId], is_inside: bool| {
            characters
                .iter()
                .map(|character| Participant {
                    character: *character,
                    reached: ResultKey::Match {
                        result: MatchResult::Win,
                        gift_group: None,
                        difficulty: Some(difficulty),
                        gear_score: 0,
                    },
                    place: None,
                    team: None,
                    is_inside,
                    draws_from_pool: true,
                })
                .collect::<Vec<_>>()
        };
        let mut participants = everybody(&roll.inside, true);
        participants.extend(everybody(&roll.late, false));
        let paid = {
            let mut rng = self.rng.lock().unwrap_or_else(PoisonError::into_inner);
            payments(
                &self.content.events,
                &self.content.items,
                room.event,
                &participants,
                &mut **rng,
            )
        };
        let payment = self
            .keeper
            .pay(room.run, &roll, RoomResult::default(), paid)
            .await;
        let line = match payment {
            RoomPayment::Paid(_) => DungeonLine::Finished(self.rules.linger.as_secs()),
            // The database refused the end for good (P9-484): the run is not shown as paid.
            RoomPayment::Unpaid => DungeonLine::Failed,
        };
        for character in &roll.inside {
            self.tell(*character, DungeonNotice::Line(line)).await;
        }
        Some(roll.inside)
    }

    /// The players who were inside at the end go to town (F 16764: within 30 s of the boss). One who left or
    /// lost its connection meanwhile is not there any more; the room itself stays for the late ones.
    pub(super) async fn send_to_town(&self, room: OpenedRoom, inside: &[CharacterId]) {
        for character in inside {
            if let Err(refusal) = self.world.leave_this_room(room.run, *character).await {
                tracing::debug!(
                    character_id = character.0,
                    %refusal,
                    "a player of a finished dungeon is not sent to town"
                );
            }
        }
    }
}

fn roster_of(judged: &Judged) -> Vec<RosterMember> {
    judged
        .members
        .iter()
        .map(|(character, facts)| RosterMember {
            character: *character,
            name: facts.name.clone(),
            level: facts.level,
            class: facts.class,
            race: facts.race,
            nation: facts.nation,
            clan: facts.clan.clone(),
        })
        .collect()
}

/// What a player reads when the records or World refused the entry.
fn line_of(error: &EnterRoomError) -> DungeonLine {
    let member = |character: CharacterId, why: EntryRefusal| {
        DungeonLine::Refused(DungeonRefusal::Member { character, why })
    };
    match error {
        EnterRoomError::Record(EnterError::NotPaid(character)) => {
            member(*character, EntryRefusal::NoEntries)
        }
        EnterRoomError::Record(EnterError::AlreadyInRoom(character)) => {
            member(*character, EntryRefusal::Room)
        }
        _ => {
            tracing::info!(%error, "dungeon not entered");
            DungeonLine::Failed
        }
    }
}
