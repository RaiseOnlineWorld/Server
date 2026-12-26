//! Exile Island (K245 (2), Phase 8 Task 19): carries out a GM's order and answers the island's instances
//! (`ro_game::jail`). A player gets there and out again by a zone transfer, as with a GM's `/zc`.
//!
//! **Only a full GM sends anybody there**: the instance and World have looked at the caller's authority, and
//! `ro_db::jail` reads the account's row again and locks it in the transaction of the sentence, through Phase 6's
//! one entry point of punishments (K240 (5), G-P8-70). After every change of a sentence (an order, the arrival, a
//! return, the gate) World reads the player's punishments again (`WorldHandle::punishments_changed`).
//!
//! **A closed island** (P9-292 (b)). Nothing moves a prisoner off the island for want of a channel. A login goes to
//! any open channel of zone 5500 (World's fill-first, whatever channel the player was on); with none open it is
//! refused ("The character's zone is not available.") until one is, and the time does not run meanwhile. A channel
//! that crashed opens again by itself (K274 (3)); the load rule never closes the first channel of a zone (Phase 8
//! Task 25); a channel is never made up where the game-server rows have none (K116). So the island is closed only
//! when its rows are: then the start of the server names how many cannot log in ([`Jail::locked_out`]).

use ro_game::server_zone::ServerZone;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{ContentHandle, Nation};
use ro_db::DbError;
use ro_db::jail::{JailChange, JailRefusal, PgJail};
use ro_game::gm::{GmAction, GmClientCall, GmContext, GmError, GmOutcome};
use ro_game::jail::{self, JAIL_ZONE, JailAsk, JailDesk, JailOrder, RELEASE_ZONE};
use ro_game::world::PeerCharacter;
use ro_util::CharacterId;
use tokio::sync::mpsc;

use crate::gm_panel::{order, tell};
use crate::logging::subsystem;

/// Questions of the instances that wait: one at an entry, one when the client is ready, and clicks at the gate.
const QUEUE: usize = 256;

/// How often the desk looks after the players who were sent and have not arrived. Guessed.
const CHASE_EVERY: Duration = Duration::from_secs(5);
/// So many looks without the player mean that it left the game, and is not just between two maps.
const GONE_AFTER: u8 = 2;

/// A player who was sent to the island and has not arrived.
#[derive(Debug, Clone, Copy)]
struct Absent {
    /// Where it is put.
    position: Vec3,
    /// Looks in a row at which it was not in the game.
    unseen: u8,
}

/// The sentences and the running game.
///
/// **Nobody gets away between the order and the island.** A player who dies, whose move is refused or who pulls the
/// plug in that second is on the list of the absent: the desk moves it as soon as it can be moved, or stores it on the
/// island while it is out of the game. After a restart of the server the list is made again from the database.
#[derive(Debug, Clone)]
pub struct Jail {
    records: PgJail,
    content: ContentHandle,
    /// The server's zone, in which the client is told the times (`ro_game::server_zone`).
    zone: ServerZone,
    /// Never held over an `await`.
    absent: Arc<Mutex<BTreeMap<CharacterId, Absent>>>,
}

fn unavailable(error: &DbError) -> GmError {
    tracing::error!(target: subsystem::DB, %error, "jail: the database gives no answer");
    GmError::Unavailable("the database gives no answer".to_owned())
}

fn now(ctx: &GmContext) -> Result<Timestamp, GmError> {
    Timestamp::from_millisecond(ctx.clock.unix_millis())
        .map_err(|_| GmError::Unavailable("the clock is out of range".to_owned()))
}

impl Jail {
    /// The jail over `records`; `content` knows the island.
    pub fn new(records: PgJail, content: ContentHandle) -> Self {
        Self {
            records,
            content,
            zone: ServerZone::default(),
            absent: Arc::default(),
        }
    }

    /// The jail that tells the times in `zone` (`server_utc_offset_hours`).
    #[must_use]
    pub fn in_zone(self, zone: ServerZone) -> Self {
        Self { zone, ..self }
    }

    fn absent(&self) -> MutexGuard<'_, BTreeMap<CharacterId, Absent>> {
        self.absent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Carries out the order of the full GM `caller`; whom it was about is noted in `target`.
    pub(crate) async fn carry_out(
        &self,
        ctx: &GmContext,
        caller: &PeerCharacter,
        order: JailOrder,
        target: &mut Option<PeerCharacter>,
    ) -> Result<GmOutcome, GmError> {
        let Some(player) = ctx.world.playing_by_name(&order.player).await? else {
            return Err(GmError::UnknownName(order.player));
        };
        *target = Some(player.clone());
        let character = player.character;
        let is_there = player.zone == JAIL_ZONE;
        let place = match order.term {
            Some(_) if !is_there => Some(self.place(ctx, player.nation).await?),
            _ => None,
        };
        let change = JailChange {
            gm: caller.account,
            account: player.account,
            character,
            minutes: order.term.map(jail::JailTerm::minutes),
            at: now(ctx)?,
        };
        self.records
            .change(&change)
            .await
            .map_err(|e| unavailable(&e))?
            .map_err(|refusal| match refusal {
                JailRefusal::NotAGm => GmError::NotAGm,
                other => GmError::Jail(other),
            })?;
        told_world(ctx, player.account).await;
        let name = &player.name;
        let Some(term) = order.term else {
            self.absent().remove(&character);
            if is_there {
                ctx.transfer.transfer(character, RELEASE_ZONE, None).await?;
            }
            return Ok(GmOutcome::Text(format!("{name} is free.")));
        };
        let minutes = term.minutes();
        let Some(position) = place else {
            self.tell_time(ctx, character).await;
            return Ok(GmOutcome::Text(format!(
                "{name} stays on Exile Island for {minutes} minutes from now on."
            )));
        };
        self.absent().insert(
            character,
            Absent {
                position,
                unseen: 0,
            },
        );
        let text = match self.send(ctx, character, position).await {
            Ok(()) => format!("{name} goes to Exile Island for {minutes} minutes."),
            Err(why) => format!(
                "{name} goes to Exile Island for {minutes} minutes as soon as it can be moved ({why})."
            ),
        };
        Ok(GmOutcome::Text(text))
    }

    /// How many characters cannot log in because no channel of the island is served (`serves_island` false): those
    /// stored there and those sent there. 0 when it is served.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn locked_out(&self, serves_island: bool) -> Result<i64, DbError> {
        if serves_island {
            return Ok(0);
        }
        self.records.held(JAIL_ZONE).await
    }

    /// Where a player of `nation` is put; refused, before anything is written, while the island is closed.
    async fn place(&self, ctx: &GmContext, nation: i32) -> Result<Vec3, GmError> {
        let channels = ctx.world.channel_loads().await?;
        if !channels.iter().any(|c| c.entry.key.zone == JAIL_ZONE) {
            return Err(GmError::NotServed("no channel of Exile Island is open"));
        }
        self.start(nation).ok_or(GmError::NotServed(
            "Exile Island has no place for this nation",
        ))
    }

    fn start(&self, nation: i32) -> Option<Vec3> {
        let nation = Nation::try_from(u8::try_from(nation).ok()?).ok()?;
        jail::arrival(&self.content.snapshot(), nation)
    }

    async fn send(
        &self,
        ctx: &GmContext,
        character: CharacterId,
        position: Vec3,
    ) -> Result<(), GmError> {
        ctx.transfer
            .transfer(character, JAIL_ZONE, Some(position))
            .await
    }

    /// After a start of the server: who was sent and has not arrived. Whether the database answered.
    async fn recall(&self) -> bool {
        match self.records.absent(JAIL_ZONE).await {
            Ok(rows) => {
                for (character, nation) in rows {
                    let Some(position) = self.start(nation) else {
                        tracing::error!(
                            character_id = character.0,
                            "jail: no place on the island for a player who was sent there"
                        );
                        continue;
                    };
                    tracing::info!(
                        character_id = character.0,
                        "jail: a player who was sent has not arrived"
                    );
                    self.absent().entry(character).or_insert(Absent {
                        position,
                        unseen: 0,
                    });
                }
                true
            }
            Err(error) => {
                tracing::error!(target: subsystem::DB, %error, "jail: the open sentences are not read; tried again");
                false
            }
        }
    }

    /// Looks after everybody who has not arrived.
    async fn chase(&self, ctx: &GmContext) {
        let absent: Vec<(CharacterId, Absent)> =
            self.absent().iter().map(|(c, a)| (*c, *a)).collect();
        for (character, who) in absent {
            let playing = match ctx.world.playing_character(character).await {
                Ok(playing) => playing,
                Err(error) => {
                    tracing::error!(%error, "jail: World is gone");
                    return;
                }
            };
            match playing {
                Some(player) if player.zone == JAIL_ZONE => self.arrived(ctx, character).await,
                Some(_) => {
                    self.note_unseen(character, 0);
                    // A GM may have let it out since the list was read.
                    if !self.absent().contains_key(&character) {
                        continue;
                    }
                    if let Err(why) = self.send(ctx, character, who.position).await {
                        tracing::debug!(
                            character_id = character.0,
                            kind = why.kind(),
                            "jail: not moved yet"
                        );
                    }
                }
                // Stored once; it stays on the list until it arrives, because an entry may have been under way.
                None if who.unseen < GONE_AFTER => {
                    let unseen = who.unseen.saturating_add(1);
                    if unseen == GONE_AFTER && !self.store(character, who.position).await {
                        continue;
                    }
                    self.note_unseen(character, unseen);
                }
                None => {}
            }
        }
    }

    fn note_unseen(&self, character: CharacterId, unseen: u8) {
        if let Some(who) = self.absent().get_mut(&character) {
            who.unseen = unseen;
        }
    }

    /// Stores a player who is out of the game on the island; whether the database did.
    async fn store(&self, character: CharacterId, position: Vec3) -> bool {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the position is stored in whole cm; a start point of a level is far inside an i32"
        )]
        let whole = position.to_array().map(|cm| cm as i32);
        match self.records.bring_in(character, JAIL_ZONE, whole).await {
            Ok(()) => {
                tracing::info!(
                    character_id = character.0,
                    "jail: a player who left the game on the way is stored on the island"
                );
                true
            }
            Err(error) => {
                tracing::error!(target: subsystem::DB, character_id = character.0, %error, "jail: a player is not stored on the island; tried again");
                false
            }
        }
    }

    /// The player is there: its time begins now.
    async fn arrived(&self, ctx: &GmContext, character: CharacterId) {
        let Ok(now) = now(ctx) else {
            return;
        };
        match self.records.begin(character, now).await {
            Ok(()) => {
                self.absent().remove(&character);
                self.told_world_of(ctx, character).await;
            }
            // It stays on the list and is looked at again.
            Err(error) => {
                tracing::error!(target: subsystem::DB, character_id = character.0, %error, "jail: the begin of a sentence is not written");
            }
        }
    }

    /// Tells the player how long it stays; one without a sentence (a GM, or one whose time is over) that the
    /// gate is open.
    async fn tell_time(&self, ctx: &GmContext, character: CharacterId) {
        let (Ok(now), sentence) = (now(ctx), self.records.sentence(character).await) else {
            return;
        };
        let sentence = match sentence {
            Ok(sentence) => sentence,
            Err(error) => {
                tracing::error!(target: subsystem::DB, character_id = character.0, %error, "jail: a sentence is not read; the player is not told");
                return;
            }
        };
        let left = sentence.map_or(0, |s| jail::minutes_left(s.ends_at, now));
        if let Some(sentence) = sentence.filter(|_| left > 0) {
            let call = GmClientCall::Jailed(Box::new(jail::notice(
                sentence.starts_at,
                sentence.ends_at,
                self.zone,
            )));
            order(ctx, character, GmAction::Tell { character, call }).await;
        }
        tell(ctx, character, jail::line(left)).await;
    }

    async fn answer(&self, ctx: &GmContext, ask: JailAsk) {
        match ask {
            JailAsk::Entered {
                character,
                logged_out_at,
            } => {
                if self.absent().contains_key(&character) {
                    self.arrived(ctx, character).await;
                    return;
                }
                let (Some(left), Ok(now)) = (logged_out_at, now(ctx)) else {
                    return;
                };
                match self.records.resume(character, left, now).await {
                    Ok(()) => self.told_world_of(ctx, character).await,
                    Err(error) => {
                        tracing::error!(target: subsystem::DB, character_id = character.0, %error, "jail: the time away counts as served");
                    }
                }
            }
            JailAsk::Ready(character) => self.tell_time(ctx, character).await,
            JailAsk::AtTheGate(character) => self.at_the_gate(ctx, character).await,
        }
    }

    async fn at_the_gate(&self, ctx: &GmContext, character: CharacterId) {
        let Ok(now) = now(ctx) else {
            return;
        };
        let left = match self.records.sentence(character).await {
            Ok(sentence) => sentence.map_or(0, |s| jail::minutes_left(s.ends_at, now)),
            Err(error) => {
                tracing::error!(target: subsystem::DB, character_id = character.0, %error, "jail: the gate stays closed");
                let text = "The gate cannot be opened now. Try again in a moment.";
                tell(ctx, character, text.to_owned()).await;
                return;
            }
        };
        if left > 0 {
            tell(ctx, character, jail::line(left)).await;
            return;
        }
        match ctx.transfer.transfer(character, RELEASE_ZONE, None).await {
            Ok(()) => {
                tracing::info!(
                    character_id = character.0,
                    "a player leaves Exile Island by the gate"
                );
                // Should this move come to nothing after all, the gate stays open for the player.
                match self.records.release(character, now).await {
                    Ok(()) => self.told_world_of(ctx, character).await,
                    Err(error) => {
                        tracing::error!(target: subsystem::DB, character_id = character.0, %error, "jail: a served sentence is not closed");
                    }
                }
            }
            Err(error) => {
                tracing::warn!(
                    character_id = character.0,
                    kind = error.kind(),
                    "jail: a player who may leave is not let out"
                );
                let text = "The gate cannot be opened now. Try again in a moment.";
                tell(ctx, character, text.to_owned()).await;
            }
        }
    }
}

/// Tells World that a sentence of `account` changed (G-P8-70): it reads the punishments once, so the player in
/// the game holds the row as it stands. A sentence stands in the database whatever World answers; World's
/// next reading (an entry) has it.
async fn told_world(ctx: &GmContext, account: ro_util::AccountId) {
    if let Err(error) = ctx.world.punishments_changed(account).await {
        tracing::warn!(account_id = account.0, %error, "jail: World does not know the sentence yet");
    }
}

impl Jail {
    /// [`told_world`] for the account of `character`, if it is in the game; one that is not reads its punishments
    /// at its next entry.
    async fn told_world_of(&self, ctx: &GmContext, character: CharacterId) {
        if let Ok(Some(player)) = ctx.world.playing_character(character).await {
            told_world(ctx, player.account).await;
        }
    }
}

/// Starts the desk the island's instances ask. One question after the other: an entry is written before the
/// player is told of it.
pub fn spawn_jail_desk(ctx: GmContext, jail: Jail) -> JailDesk {
    spawn_jail_desk_every(ctx, jail, CHASE_EVERY)
}

/// [`spawn_jail_desk`] that looks after the absent `every` so often (tests).
pub fn spawn_jail_desk_every(ctx: GmContext, jail: Jail, every: Duration) -> JailDesk {
    let (tx, mut rx) = mpsc::channel(QUEUE);
    tokio::spawn(async move {
        // Before the first question: an entry of somebody who was still on the way is an arrival.
        let mut is_known = jail.recall().await;
        let mut look = tokio::time::interval(every);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                ask = rx.recv() => match ask {
                    Some(ask) => jail.answer(&ctx, ask).await,
                    None => break,
                },
                _ = look.tick() => {
                    if !is_known {
                        is_known = jail.recall().await;
                    }
                    jail.chase(&ctx).await;
                }
            }
        }
    });
    tx
}
