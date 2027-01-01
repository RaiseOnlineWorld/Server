//! The dungeon desk (Phase 7 Tasks 10 and 11a): one task of the server that takes the requests of every
//! instance ([`super::port`]), keeps the pool and the open dungeons, and has the keeper of the rooms open,
//! fill, pay and close them. It holds nothing that must survive a stop (K171).
//!
//! What takes time (questions, the database, starting an instance) runs in tasks of its own, so one slow
//! entry holds up nobody else; they report back ([`Done`]).
//!
//! **Twice at once.** A player has one request under way ([`Desk::entering`]); the rest is guarded by the
//! database: one room record per character, one conditional count per account.
//!
//! The event director (Task 5) is not asked: a dungeon that a player opens is no scheduled event (plan D3).

mod clan;
mod door;
mod waiting;
mod watch;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ro_content::event::config::{DungeonEntryRule, EventConfig};
use ro_content::{Content, EventSettingKey as Key, EventSettings};
use ro_db::{DungeonPrices, EndReason};
use ro_protocol::enums::{EDungeonDifficulty, EDungeonType};
use ro_util::{CharacterId, Clock, ItemId, ZoneId};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{mpsc, watch as state};
use tokio::time::MissedTickBehavior;

use self::clan::ClanRun;
pub use self::clan::{CLAN_BOSS, boss_difficulty};
pub use self::door::EntryReader;
use self::door::{Door, Entered, Entry};
use super::entry::{DungeonRefusal, Renewal};
use super::group::{GroupWatch, Groups};
use super::pool::{GroupPool, PoolKey};
use super::port::{ClanRooms, DungeonDesk, DungeonNotice, DungeonRequest};
use super::wire::DungeonLine;
use crate::deadline::lock_until;
use crate::world::event::{LATE_GRACE, OpenedRoom, RoomKeeper};
use crate::world::{PresenceUpdate, RoomKey, WorldHandle};

/// Requests that wait for the desk; an instance that finds it full tells the player.
const QUEUE: usize = 1_024;
/// How often the deadlines are looked at.
const TICK: Duration = Duration::from_secs(1);

/// The dungeons whose own level client 17.0.0 does not ship (`docs/phase-9/re-p9-dungeon-window-zone-level.md`
/// section 2): K316 opens them on a shipped level, `guessed` (R-PROTO-10), content 0550. Dragon's Lair (15500) runs on
/// content's `L_ClanDungeon` until the RE peer names the shared group host (flagged); an official entry settles it
/// (P11-054). Land of Despair (15000) left this list: the official server runs it on `L_SoloDungeon` (NMT_Welcome of the
/// recording of 2026-12-26, content 0940).
pub const ON_A_GUESSED_LEVEL: [ZoneId; 1] = [ZoneId(15_500)];

/// The solo dungeons the server runs on their own levels (Task 11b), by the zone of their event definition: Svaland
/// (`svaland_dungeon`), Land of Despair (its level `L_SoloDungeon` observed on the official server on 2026-12-26,
/// content 0940), the lava dungeon (`lava_dungeon`), the swamp dungeon (`swamp_dungeon`) and Abandoner's Cave
/// (`abandoners_cave_dungeon`). Which dungeon the server can run is what its code can carry, not a value of the data:
/// `event_definition.is_enabled` does not open one by itself (P9-494, registered in `docs/phase-8/guessed-values.md`).
pub const ON_THEIR_OWN_LEVEL: [ZoneId; 5] = [
    ZoneId(8_500),
    ZoneId(15_000),
    ZoneId(16_500),
    ZoneId(17_000),
    ZoneId(17_500),
];

/// The rules of the dungeons. All but the reset hour and the premium rule are guessed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonRules {
    /// The dungeons this server can run. Every other one is refused as closed.
    pub open: BTreeSet<ZoneId>,
    /// The dungeon reset, minutes after midnight UTC: 12:00 in Turkey (K226 (1)).
    pub reset_minute_utc: u16,
    /// Whether entries renew without a premium (official: they do not).
    pub renewal: Renewal,
    /// How long the players stay in a finished dungeon before they go to town (F 16764: 30 s). The room itself
    /// stays open at least [`LATE_GRACE`] for who is late.
    pub linger: Duration,
    /// The zone of the clan boss.
    pub clan_boss: ZoneId,
}

impl DungeonRules {
    /// The numbers of `content.mechanic_setting`, and the solo dungeons: Svaland, Arachne's Den, Darkness Cavern and
    /// Abandoner's Cave. Svaland is built like the caves: 38 slots and a final boss, no waves (Task 11b).
    ///
    /// Kaleb's Dungeon stays closed: its waves run, but how the door to Kaleb opens for the client and what happens to
    /// the crystal the players protect are not known. The clan boss opens through the clan alone ([`CLAN_BOSS`], Task
    /// 11c). Dragon's Lair opens on its guessed level ([`ON_A_GUESSED_LEVEL`], K316); the keys and boxes of its own
    /// level are not known, so its room runs as the level it borrows.
    pub fn of(settings: &EventSettings) -> Self {
        Self {
            open: std::iter::once(CLAN_BOSS)
                .chain(ON_THEIR_OWN_LEVEL)
                .chain(ON_A_GUESSED_LEVEL)
                .collect(),
            reset_minute_utc: u16::try_from(settings.count(Key::EventDungeonResetMinuteUtc))
                .unwrap_or(0),
            renewal: if settings.count(Key::EventDungeonEntryNeedsPremium) == 0 {
                Renewal::Always
            } else {
                Renewal::NeedsPremium
            },
            linger: settings.duration(Key::EventDungeonLingerMs),
            clan_boss: CLAN_BOSS,
        }
    }
}

impl Default for DungeonRules {
    fn default() -> Self {
        Self::of(&EventSettings::seeded())
    }
}

/// What the entries of `content`'s dungeons cost, for the book that takes them (`ro_db::DungeonCharges`).
pub fn dungeon_prices(content: &Content, rules: &DungeonRules) -> DungeonPrices {
    let mut prices = DungeonPrices {
        renewal_needs_premium: rules.renewal == Renewal::NeedsPremium,
        ..DungeonPrices::default()
    };
    for event in content.events.definitions() {
        let (EventConfig::Dungeon(config), Some(zone)) = (&event.config, event.zone) else {
            continue;
        };
        match config.entry {
            DungeonEntryRule::Daily(limit) => {
                prices.daily_limits.insert(zone, i32::from(limit.get()));
            }
            DungeonEntryRule::Key { item_id, .. } => {
                if let Some(key) = item_id.map(ItemId) {
                    let duration = content.items.get(key).map_or(0, |def| def.item.duration);
                    prices.key_durations.insert(key, duration);
                }
            }
        }
    }
    prices
}

/// What the desk needs.
pub struct DungeonDeps {
    /// World.
    pub world: WorldHandle,
    /// The keeper of the rooms.
    pub keeper: Arc<RoomKeeper>,
    /// The content.
    pub content: Arc<Content>,
    /// The used entries.
    pub entries: Arc<dyn EntryReader>,
    /// The parties.
    pub groups: Arc<dyn Groups>,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// Draws the rewards of a pool (R-ARCH-8).
    pub rng: Box<dyn rand::Rng + Send>,
    /// The rules.
    pub rules: DungeonRules,
    /// Where the rooms of the clans are shown.
    pub clan_rooms: state::Sender<ClanRooms>,
}

/// Starts the desk. It ends with World.
pub fn spawn_dungeon_desk(deps: DungeonDeps) -> DungeonDesk {
    let (desk, requests) = mpsc::channel(QUEUE);
    let (done, reports) = mpsc::channel(QUEUE);
    let presence = deps.world.subscribe_presence();
    let rules = deps.rules;
    let desk_task = Desk {
        door: Arc::new(Door {
            world: deps.world,
            keeper: deps.keeper,
            content: deps.content,
            entries: deps.entries,
            groups: deps.groups,
            clock: deps.clock,
            rng: Mutex::new(deps.rng),
            rules,
        }),
        pool: GroupPool::default(),
        entering: BTreeSet::new(),
        rooms: BTreeMap::new(),
        clans: BTreeMap::new(),
        clan_rooms: deps.clan_rooms,
        done,
    };
    tokio::spawn(desk_task.run(requests, reports, presence));
    desk
}

/// A dungeon that is open.
struct OpenDungeon {
    room: OpenedRoom,
    difficulty: u8,
    /// The party that opened it; `None` for a single player or a group of the pool.
    group: Option<i32>,
    watch: GroupWatch,
    ends_at: Option<Instant>,
    /// Its result is being paid, or it closes: nothing more is done with it.
    is_over: bool,
}

/// What a task of the desk reports.
enum Done {
    /// An entry ended.
    Entry {
        /// Whose request it was.
        by: CharacterId,
        entry: Entry,
        group: Option<i32>,
        result: Result<Entered, DungeonLine>,
    },
    /// A player, or its party, was looked at for the pool.
    PoolChecked {
        by: CharacterId,
        entry: Entry,
        needed: Result<usize, DungeonLine>,
    },
    /// The request of a player ended without an entry.
    Refused { by: CharacterId, line: DungeonLine },
    /// A member could not be asked into its old party.
    NotAsked { room: RoomKey, who: CharacterId },
    /// The room of a clan was opened, or not.
    ClanOpened {
        by: CharacterId,
        clan: i32,
        entry: Entry,
        result: Result<Entered, DungeonLine>,
    },
    /// A member followed into the room of its clan, or not.
    ClanJoined {
        by: CharacterId,
        clan: i32,
        result: Result<(), DungeonLine>,
    },
    /// A room is closed.
    Closed(RoomKey),
}

struct Desk {
    door: Arc<Door>,
    pool: GroupPool,
    /// Whose request is under way.
    entering: BTreeSet<CharacterId>,
    rooms: BTreeMap<RoomKey, OpenDungeon>,
    /// The boss rooms of the clans.
    clans: BTreeMap<i32, ClanRun>,
    clan_rooms: state::Sender<ClanRooms>,
    done: mpsc::Sender<Done>,
}

/// What `work` reports, or `if_lost` when it panics: the panic is logged and its report given in its place.
async fn reported<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
    if_lost: T,
) -> T {
    match tokio::spawn(work).await {
        Ok(report) => report,
        Err(error) => {
            tracing::error!(%error, "a task of the dungeon desk ended without its report; its request is let go");
            if_lost
        }
    }
}

impl Desk {
    async fn run(
        mut self,
        mut requests: mpsc::Receiver<DungeonRequest>,
        mut reports: mpsc::Receiver<Done>,
        mut presence: tokio::sync::broadcast::Receiver<PresenceUpdate>,
    ) {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                request = requests.recv() => match request {
                    Some(request) => self.request(request).await,
                    None => break,
                },
                // The desk holds a sender itself: this never ends.
                Some(done) = reports.recv() => self.done(done).await,
                update = presence.recv() => match update {
                    Ok(update) => self.presence(update).await,
                    Err(RecvError::Lagged(lost)) => {
                        tracing::warn!(lost, "dungeon desk missed who came and went; the pool is looked at again");
                        self.sweep_pool().await;
                    }
                    Err(RecvError::Closed) => break,
                },
                _ = tick.tick() => {
                    self.tick().await;
                    self.publish_clans();
                }
            }
        }
        tracing::debug!("dungeon desk ended");
    }

    fn now(&self) -> Instant {
        self.door.clock.now()
    }

    /// Runs `work` beside the desk and has its report come back. When the work panics, `if_lost` comes back in
    /// its place (P9-286): a clan is never left at "starting", a player never left with a request under way.
    fn spawn(&self, work: impl Future<Output = Done> + Send + 'static, if_lost: Done) {
        let done = self.done.clone();
        tokio::spawn(async move {
            let report = reported(work, if_lost).await;
            // The desk is gone only when the server stops.
            let _ = done.send(report).await;
        });
    }

    async fn line(&self, character: CharacterId, line: DungeonLine) {
        self.door.tell(character, DungeonNotice::Line(line)).await;
    }

    async fn request(&mut self, request: DungeonRequest) {
        match request {
            DungeonRequest::Remaining {
                by,
                account,
                has_premium,
                zone,
            } => {
                let door = Arc::clone(&self.door);
                tokio::spawn(async move {
                    if let Some(answer) = door.remaining(account, has_premium, zone).await {
                        door.tell(by, DungeonNotice::Remaining(answer)).await;
                    }
                });
            }
            DungeonRequest::Enter {
                by,
                zone,
                kind,
                difficulty,
            } => self.enter(by, zone, kind, difficulty).await,
            DungeonRequest::Pool {
                by,
                zone,
                difficulty,
            } => self.join_pool(by, zone, difficulty).await,
            DungeonRequest::Reset { by } => self.reset(by).await,
            DungeonRequest::Finished { room } => self.finish(room),
            DungeonRequest::Group(change) => self.group_changed(&change).await,
            DungeonRequest::Clan { by, clan, step } => self.clan_asked(by, clan, step).await,
        }
    }

    /// Marks a request of `by` as under way; `false` = one is.
    async fn begin(&mut self, by: CharacterId) -> bool {
        let is_new = self.entering.insert(by);
        if !is_new {
            self.line(by, DungeonLine::Busy).await;
        }
        is_new
    }

    async fn enter(
        &mut self,
        by: CharacterId,
        zone: ZoneId,
        kind: EDungeonType,
        difficulty: EDungeonDifficulty,
    ) {
        if !self.begin(by).await {
            return;
        }
        let door = Arc::clone(&self.door);
        // Of whoever waits in the pool now; a party member may be one.
        let waiting: BTreeSet<CharacterId> = self.pool.waiting().collect();
        let if_lost = Done::Refused {
            by,
            line: DungeonLine::Failed,
        };
        self.spawn(
            async move {
                let (group, characters) = match group_of(&door, by, kind).await {
                    Ok(found) => found,
                    Err(line) => return Done::Refused { by, line },
                };
                let entry = Entry {
                    zone,
                    kind,
                    difficulty: u8::from(difficulty),
                    registered: characters
                        .iter()
                        .copied()
                        .filter(|character| waiting.contains(character))
                        .collect(),
                    characters,
                };
                let result = door.enter(&entry).await;
                Done::Entry {
                    by,
                    entry,
                    group,
                    result,
                }
            },
            if_lost,
        );
    }

    async fn join_pool(&mut self, by: CharacterId, zone: ZoneId, difficulty: EDungeonDifficulty) {
        let difficulty = u8::from(difficulty);
        if self.pool.key_of(by) == Some(PoolKey { zone, difficulty }) {
            // The second request leaves it: the client has no other way out.
            self.leave_pool(by).await;
            return;
        }
        if !self.begin(by).await {
            return;
        }
        let door = Arc::clone(&self.door);
        let waiting: BTreeSet<CharacterId> = self.pool.waiting().collect();
        let if_lost = Done::Refused {
            by,
            line: DungeonLine::Failed,
        };
        self.spawn(
            async move {
                let kind = EDungeonType::Group;
                // A player without a party waits alone.
                let characters = match group_of(&door, by, kind).await {
                    Ok((_, characters)) => characters,
                    Err(line) => return Done::Refused { by, line },
                };
                let entry = Entry {
                    zone,
                    kind,
                    difficulty,
                    registered: characters
                        .iter()
                        .copied()
                        .filter(|character| waiting.contains(character))
                        .collect(),
                    characters,
                };
                let needed = door.pool_size(&entry).await;
                Done::PoolChecked { by, entry, needed }
            },
            if_lost,
        );
    }

    /// Closes the old room of the party of `by`, so that nobody is led back into it.
    async fn reset(&mut self, by: CharacterId) {
        let Some(group) = self.door.groups.of(by).await else {
            self.line(by, DungeonLine::NoParty).await;
            return;
        };
        if group.leader != by {
            self.line(by, DungeonLine::NotLeader).await;
            return;
        }
        let old = self
            .rooms
            .values()
            .find(|open| open.group == Some(group.id) && !open.is_over)
            .map(|open| open.room);
        let Some(room) = old else {
            self.line(by, DungeonLine::NothingToReset).await;
            return;
        };
        // World counts a member without a connection too: it may still come back.
        let is_empty = self.door.world.rooms().await.is_ok_and(|views| {
            views
                .iter()
                .all(|view| view.run != room.run || view.members == 0)
        });
        if !is_empty {
            self.line(by, DungeonLine::GroupInside).await;
            return;
        }
        self.close(room.key, EndReason::Stopped);
        self.line(by, DungeonLine::Reset).await;
    }

    /// Closes an open room without paying.
    fn close(&mut self, key: RoomKey, reason: EndReason) {
        let Some(open) = self.rooms.get_mut(&key).filter(|open| !open.is_over) else {
            return;
        };
        open.is_over = true;
        let run = open.room.run;
        let door = Arc::clone(&self.door);
        // A close that panics lets the desk forget the room all the same; the next boot closes its record.
        self.spawn(
            async move {
                door.keeper.close(run, reason).await;
                Done::Closed(key)
            },
            Done::Closed(key),
        );
    }

    /// The final boss of a room is dead: pay, wait, close.
    fn finish(&mut self, key: RoomKey) {
        let Some(open) = self.rooms.get_mut(&key).filter(|open| !open.is_over) else {
            tracing::debug!(?key, "a room finished that is not open or is over");
            return;
        };
        open.is_over = true;
        let (room, difficulty) = (open.room, open.difficulty);
        let door = Arc::clone(&self.door);
        self.spawn(
            async move {
                if let Some(inside) = door.finish(room, difficulty).await {
                    tokio::time::sleep(door.rules.linger).await;
                    // Who is late may still come back for its reward ([`LATE_GRACE`]): the room waits for it,
                    // the players inside go to town now.
                    if let Some(rest) = LATE_GRACE
                        .checked_sub(door.rules.linger)
                        .filter(|rest| !rest.is_zero())
                    {
                        door.send_to_town(room, &inside).await;
                        tokio::time::sleep(rest).await;
                    }
                }
                door.keeper.close(room.run, EndReason::Completed).await;
                Done::Closed(key)
            },
            Done::Closed(key),
        );
    }

    async fn done(&mut self, done: Done) {
        match done {
            Done::Refused { by, line } => {
                self.entering.remove(&by);
                self.line(by, line).await;
            }
            Done::Entry {
                by,
                entry,
                group,
                result,
            } => {
                self.entering.remove(&by);
                self.entered(by, entry, group, result).await;
            }
            Done::PoolChecked { by, entry, needed } => {
                self.entering.remove(&by);
                match needed {
                    Ok(needed) => self.pool_checked(by, entry, needed).await,
                    Err(line) => self.line(by, line).await,
                }
            }
            Done::NotAsked { room, who } => {
                let now = self.now();
                let action = self
                    .rooms
                    .get_mut(&room)
                    .and_then(|open| open.watch.not_asked(who, now));
                self.act(room, action.into_iter().collect()).await;
            }
            Done::ClanOpened {
                by,
                clan,
                entry,
                result,
            } => {
                self.entering.remove(&by);
                self.clan_opened(by, clan, entry, result).await;
            }
            Done::ClanJoined { by, clan, result } => {
                self.entering.remove(&by);
                self.clan_joined(by, clan, result).await;
            }
            Done::Closed(key) => {
                self.rooms.remove(&key);
            }
        }
    }

    async fn entered(
        &mut self,
        by: CharacterId,
        entry: Entry,
        group: Option<i32>,
        result: Result<Entered, DungeonLine>,
    ) {
        match result {
            Ok(entered) => {
                let now = self.now();
                self.rooms.insert(
                    entered.room.key,
                    OpenDungeon {
                        room: entered.room,
                        difficulty: entry.difficulty,
                        group,
                        watch: GroupWatch::default(),
                        ends_at: entered.length.map(|length| lock_until(now, length)),
                        is_over: false,
                    },
                );
            }
            // A group of the pool has nobody who asked: everybody is told.
            Err(line) if group.is_none() && entry.characters.len() > 1 => {
                for character in entry.characters {
                    self.line(character, line).await;
                }
            }
            Err(line) => self.line(by, line).await,
        }
    }
}

/// The party that enters with `by`, and everybody who does. Alone for a solo dungeon and for a player
/// without a party.
async fn group_of(
    door: &Door,
    by: CharacterId,
    kind: EDungeonType,
) -> Result<(Option<i32>, Vec<CharacterId>), DungeonLine> {
    let group = match kind {
        EDungeonType::Solo => None,
        EDungeonType::Group => door.groups.of(by).await,
        // A clan's room is opened through the clan ([`clan`]); no dungeon takes a raid.
        EDungeonType::Clan | EDungeonType::Raid => {
            return Err(DungeonLine::Refused(DungeonRefusal::Kind));
        }
    };
    let Some(group) = group else {
        return Ok((None, vec![by]));
    };
    if group.leader != by {
        return Err(DungeonLine::NotLeader);
    }
    let mut characters = vec![by];
    characters.extend(group.members.into_iter().filter(|member| *member != by));
    Ok((Some(group.id), characters))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic, reason = "test code")]

    use super::reported;
    use super::{CLAN_BOSS, DungeonRules, ON_A_GUESSED_LEVEL, ON_THEIR_OWN_LEVEL};
    use ro_util::ZoneId;

    /// P9-494: the dungeons the server runs are its named lists (registered), and nothing else: Kaleb's Dungeon
    /// (9000) stays closed.
    #[test]
    fn the_open_dungeons_are_the_named_lists() {
        let rules = DungeonRules::default();
        let open: Vec<i32> = rules.open.iter().map(|zone| zone.0).collect();
        assert_eq!(open, [8_000, 8_500, 15_000, 15_500, 16_500, 17_000, 17_500]);
        assert_eq!(rules.clan_boss, CLAN_BOSS);
        assert_eq!(
            ON_THEIR_OWN_LEVEL.len() + ON_A_GUESSED_LEVEL.len() + 1,
            open.len()
        );
        assert!(!rules.open.contains(&ZoneId(9_000)), "Kaleb's Dungeon");
    }

    /// K316: Dragon's Lair (15500), whose own level the client does not ship, opens on its guessed level
    /// (`docs/phase-9/re-p9-dungeon-window-zone-level.md` section 2, content 0550). P11-054: Land of Despair (15000) runs
    /// on the level the official server names (content 0940), so it is no longer a guess.
    #[test]
    fn a_dungeon_without_a_cooked_level_opens_on_its_guessed_level() {
        let rules = DungeonRules::default();
        assert_eq!(
            ON_A_GUESSED_LEVEL.map(|zone| zone.0),
            [15_500],
            "vacuum guard"
        );
        for zone in ON_A_GUESSED_LEVEL {
            assert!(rules.open.contains(&zone), "{zone:?}");
        }
        assert!(ON_THEIR_OWN_LEVEL.contains(&ZoneId(15_000)));
        assert!(
            rules.open.contains(&ZoneId(15_000)),
            "Land of Despair stays open"
        );
    }

    /// P9-286: a task that panics gives its stand-in report, so the desk lets its request go.
    #[tokio::test]
    async fn a_panicking_task_still_reports() {
        assert_eq!(reported(async { 3 }, 7).await, 3);
        assert_eq!(reported(async { panic!("lost") }, 7).await, 7);
    }
}
