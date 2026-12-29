//! The task of the friends ([`super`]). It never waits for the database: a read or a change runs in a
//! task of its own and comes back as [`Done`].

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use rand::CryptoRng;
use ro_db::{DbError, FriendChange, FriendRepo, FriendRow};
use ro_util::{CharacterId, Clock};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::requests::Requests;
use super::{
    Friend, FriendAnswer, FriendCommand, FriendDeps, FriendHandle, FriendRefusal, FriendRules,
    FriendSocket, Invitation, Message, Reply,
};
use crate::social::roster::{Card, CardNews, Roster, Sighting};

/// How often the task looks for what is due: invitations, characters that left, words held back, reads
/// that failed.
const CLOCK: Duration = Duration::from_secs(1);
/// The commands of one character that wait for its list.
const WAITING_LIMIT: usize = 4;

/// Two characters, the lower number first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pair(CharacterId, CharacterId);

impl Pair {
    fn of(a: CharacterId, b: CharacterId) -> Self {
        Self(a.min(b), a.max(b))
    }
}

/// A change that ended, before the list of who asked was read again.
#[derive(Debug)]
struct Ended {
    by: CharacterId,
    other: CharacterId,
    /// They were to become friends, not to part.
    is_addition: bool,
    is_written: bool,
    reply: Reply,
}

/// What a task of the database brings back.
#[derive(Debug)]
enum Done {
    Read(CharacterId, Result<Vec<FriendRow>, DbError>),
    Changed(Ended),
}

/// The list of a character that plays.
#[derive(Debug, Default)]
struct Held {
    /// `None` until it was read.
    rows: Option<Vec<FriendRow>>,
    is_reading: bool,
    /// Something changed while it was read.
    is_stale: bool,
    /// The last read failed.
    is_behind: bool,
    /// Its friends know that the character came.
    is_announced: bool,
    waiting: Vec<(FriendCommand, Reply)>,
    ended: Vec<Ended>,
    /// The player is told once the list was read.
    is_news: bool,
    told_at: Option<Instant>,
    /// A word was held back ([`FriendRules::word_interval`]).
    is_due: bool,
}

impl Held {
    fn row(&self, other: CharacterId) -> Option<&FriendRow> {
        self.rows.as_ref()?.iter().find(|row| row.friend == other)
    }

    fn has(&self, other: CharacterId) -> bool {
        self.row(other).is_some()
    }

    fn len(&self) -> usize {
        self.rows.as_ref().map_or(0, Vec::len)
    }
}

struct Friends<R> {
    repo: Arc<R>,
    socket: Arc<dyn FriendSocket>,
    clock: Arc<dyn Clock>,
    rng: Box<dyn CryptoRng + Send>,
    rules: FriendRules,
    roster: Roster,
    lists: HashMap<CharacterId, Held>,
    requests: Requests,
    /// The pairs a change runs for.
    running: BTreeSet<Pair>,
    done: mpsc::UnboundedSender<Done>,
    stopping: Vec<oneshot::Sender<()>>,
    is_open: bool,
}

/// Starts the task of the friends. It ends when every handle is gone.
pub fn spawn<R: FriendRepo + 'static>(deps: FriendDeps<R>) -> (FriendHandle, JoinHandle<()>) {
    let (tx, asked) = mpsc::channel(deps.queue.get());
    let (done, ended) = mpsc::unbounded_channel();
    let friends = Friends {
        repo: deps.repo,
        socket: deps.socket,
        clock: deps.clock,
        rng: deps.rng,
        rules: deps.rules,
        roster: Roster::default(),
        lists: HashMap::new(),
        requests: Requests::default(),
        running: BTreeSet::new(),
        done,
        stopping: Vec::new(),
        is_open: true,
    };
    (FriendHandle { tx }, tokio::spawn(friends.run(asked, ended)))
}

impl<R: FriendRepo + 'static> Friends<R> {
    async fn run(
        mut self,
        mut asked: mpsc::Receiver<Message>,
        mut ended: mpsc::UnboundedReceiver<Done>,
    ) {
        let mut clock = tokio::time::interval(CLOCK);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                // `self` holds a sender, so it never closes.
                Some(done) = ended.recv() => self.on_done(done),
                _ = clock.tick() => self.on_clock(),
                message = asked.recv() => match message {
                    Some(message) => self.on_message(message),
                    None => break,
                },
            }
            if self.running.is_empty() {
                for done in self.stopping.drain(..) {
                    let _ = done.send(());
                }
            }
        }
    }

    fn on_message(&mut self, message: Message) {
        match message {
            Message::Ask(by, command, reply) => self.on_command(by, command, reply),
            Message::Card(card) => self.on_card(card),
            Message::Sighting(sighting) => self.on_sighting(sighting),
            Message::Stop(done) => {
                self.is_open = false;
                self.stopping.push(done);
            }
        }
    }

    fn on_done(&mut self, done: Done) {
        match done {
            Done::Read(of, rows) => self.on_read(of, rows),
            Done::Changed(ended) => self.on_changed(ended),
        }
    }

    // ------------------------------------------------------------ who plays

    fn on_card(&mut self, card: Card) {
        let character = card.character;
        match self.roster.take_card(card) {
            CardNews::Came => self.came(character),
            CardNews::Changed => self.tell_friends_of(character),
            CardNews::Same => {}
        }
    }

    fn on_sighting(&mut self, sighting: Sighting) {
        let now = self.clock.now();
        for character in self.roster.sight(sighting, now) {
            self.came(character);
        }
    }

    fn came(&mut self, character: CharacterId) {
        self.lists.entry(character).or_default();
        self.read(character);
    }

    fn on_clock(&mut self) {
        let now = self.clock.now();
        self.requests.sweep(now);
        for (character, card) in self.roster.sweep(now) {
            self.left(character, card);
        }
        let behind: Vec<CharacterId> = self.held_that(|held| held.is_behind && !held.is_reading);
        for character in behind {
            self.read(character);
        }
        for character in self.held_that(|held| held.is_due) {
            self.tell(character);
        }
    }

    fn held_that(&self, is_it: impl Fn(&Held) -> bool) -> Vec<CharacterId> {
        self.lists
            .iter()
            .filter(|(_, held)| is_it(held))
            .map(|(character, _)| *character)
            .collect()
    }

    /// `character` left the game: its list goes, and its friends see it leave, with what its card showed
    /// last.
    fn left(&mut self, character: CharacterId, card: Option<Card>) {
        if let Some(held) = self.lists.remove(&character) {
            for (_, reply) in held.waiting {
                let _ = reply.send(Err(FriendRefusal::NotPlaying));
            }
            for ended in held.ended {
                answer(ended, None);
            }
        }
        for friend in self.held_that(|held| held.has(character)) {
            let row = self
                .lists
                .get_mut(&friend)
                .and_then(|held| held.rows.as_mut())
                .and_then(|rows| rows.iter_mut().find(|row| row.friend == character));
            if let (Some(row), Some(card)) = (row, &card) {
                row.name.clone_from(&card.name);
                row.level = card.level;
                row.class = i32::from(card.class);
            }
            self.tell(friend);
        }
    }

    fn tell_friends_of(&mut self, character: CharacterId) {
        for friend in self.held_that(|held| held.has(character)) {
            self.tell(friend);
        }
    }

    /// Tells the player that its list changed, now or when its last word is old enough.
    fn tell(&mut self, character: CharacterId) {
        let now = self.clock.now();
        let interval = self.rules.word_interval;
        let Some(held) = self.lists.get_mut(&character) else {
            return;
        };
        let is_early = held
            .told_at
            .is_some_and(|at| now.saturating_duration_since(at) < interval);
        held.is_due = is_early;
        if !is_early {
            held.told_at = Some(now);
            self.socket.list_changed(character);
        }
    }

    // ------------------------------------------------------------ the lists

    /// Reads the list of `character` again, once no change of it runs any more.
    fn read(&mut self, character: CharacterId) {
        let Some(held) = self.lists.get_mut(&character) else {
            return;
        };
        if held.is_reading {
            held.is_stale = true;
            return;
        }
        held.is_reading = true;
        let repo = Arc::clone(&self.repo);
        let done = self.done.clone();
        let reading = tokio::spawn(async move { repo.load_settled(character).await });
        tokio::spawn(async move {
            let rows = reading
                .await
                .unwrap_or(Err(DbError::NoSuchRow("friend list of a failed read")));
            let _ = done.send(Done::Read(character, rows));
        });
    }

    fn on_read(&mut self, of: CharacterId, rows: Result<Vec<FriendRow>, DbError>) {
        let Some(held) = self.lists.get_mut(&of) else {
            return;
        };
        held.is_reading = false;
        if std::mem::take(&mut held.is_stale) {
            self.read(of);
            return;
        }
        match rows {
            Ok(rows) => {
                held.rows = Some(rows);
                held.is_behind = false;
            }
            Err(error) => {
                tracing::error!(character_id = of.0, %error, "friend list not read yet");
                held.is_behind = true;
            }
        }
        let is_known = !held.is_behind;
        let is_news = std::mem::take(&mut held.is_news);
        let is_arrival = is_known && !std::mem::replace(&mut held.is_announced, true);
        for ended in std::mem::take(&mut held.ended) {
            let row = is_known.then(|| held.row(ended.other));
            answer(ended, row);
        }
        for (command, reply) in std::mem::take(&mut held.waiting) {
            if is_known {
                self.run_command(of, command, reply);
            } else {
                let _ = reply.send(Err(FriendRefusal::Failed));
            }
        }
        if is_arrival {
            self.tell_friends_of(of);
        }
        if is_news {
            self.tell(of);
        }
    }

    /// The list of `of`, with what the friends' cards show now.
    fn list(&self, of: CharacterId) -> Vec<Friend> {
        let rows = self.lists.get(&of).and_then(|held| held.rows.as_deref());
        rows.unwrap_or_default()
            .iter()
            .map(|row| {
                let card = self.roster.card(row.friend);
                Friend {
                    character: row.friend,
                    name: card.map_or_else(|| row.name.clone(), |card| card.name.clone()),
                    level: card.map_or(row.level, |card| card.level),
                    class: card.map_or(row.class, |card| i32::from(card.class)),
                    is_online: self.roster.get(row.friend).is_some(),
                    since: row.created_at,
                }
            })
            .collect()
    }

    // ------------------------------------------------------------ the commands

    fn on_command(&mut self, by: CharacterId, command: FriendCommand, reply: Reply) {
        let refusal = if !self.is_open {
            FriendRefusal::Closing
        } else {
            match self.lists.get_mut(&by) {
                None => FriendRefusal::NotPlaying,
                // A list read again after a change waits for that read: the other side of an accepted invitation
                // asks for its list right after the answer and must see the friend (e2e_social restart, batch17).
                Some(held) if held.rows.is_some() && !held.is_reading => {
                    self.run_command(by, command, reply);
                    return;
                }
                Some(held) if held.waiting.len() < WAITING_LIMIT => {
                    held.waiting.push((command, reply));
                    return;
                }
                Some(_) => FriendRefusal::Busy,
            }
        };
        let _ = reply.send(Err(refusal));
    }

    /// Carries out a command of a character whose list is known.
    fn run_command(&mut self, by: CharacterId, command: FriendCommand, reply: Reply) {
        let result = match command {
            FriendCommand::List => Ok(FriendAnswer::List(self.list(by))),
            FriendCommand::Invite(name) => match self.invite(by, &name) {
                Ok(Invited::Shown) => Ok(FriendAnswer::Asked),
                Ok(Invited::Mutual(other)) => {
                    self.change(by, other, true, reply);
                    return;
                }
                Err(reason) => Err(reason),
            },
            FriendCommand::Accept(hash) => match self.accept(by, &hash) {
                Ok(other) => {
                    self.change(by, other, true, reply);
                    return;
                }
                Err(reason) => Err(reason),
            },
            FriendCommand::Remove(other) => {
                if self.lists.get(&by).is_some_and(|held| held.has(other)) {
                    self.change(by, other, false, reply);
                    return;
                }
                Err(FriendRefusal::NotFriends)
            }
        };
        if let Err(reason) = &result {
            tracing::debug!(character_id = by.0, %reason, "friend command refused");
        }
        // The asker may have given up.
        let _ = reply.send(result);
    }

    fn invite(&mut self, by: CharacterId, name: &str) -> Result<Invited, FriendRefusal> {
        let now = self.clock.now();
        let own = self.roster.card(by).ok_or(FriendRefusal::NotPlaying)?;
        let other = self
            .roster
            .named(name.trim())
            .ok_or(FriendRefusal::NotOnline)?;
        let to = other.character;
        if to == by {
            return Err(FriendRefusal::Yourself);
        }
        if !self.rules.across_nations && own.nation != other.nation {
            return Err(FriendRefusal::OtherNation);
        }
        let limit = self.rules.list_limit;
        let list = self.lists.get(&by).ok_or(FriendRefusal::NotPlaying)?;
        if list.has(to) {
            return Err(FriendRefusal::AlreadyFriends);
        }
        if list.len() >= limit {
            return Err(FriendRefusal::ListFull);
        }
        if self.lists.get(&to).is_some_and(|held| held.len() >= limit) {
            return Err(FriendRefusal::TheirListFull);
        }
        if self.running.contains(&Pair::of(by, to)) {
            return Err(FriendRefusal::Busy);
        }
        // Both asked: that is an answer.
        if self.requests.waits(to, by, now) {
            return Ok(Invited::Mutual(to));
        }
        if self.requests.waits(by, to, now) {
            return Err(FriendRefusal::StillWaiting);
        }
        if self.requests.sent_by(by) >= self.rules.sent_limit {
            return Err(FriendRefusal::TooManySent);
        }
        if self.requests.waiting_for(to) >= self.rules.waiting_limit {
            return Err(FriendRefusal::TooManyWaiting);
        }
        let invitation = Invitation {
            name: own.name.clone(),
            hash: new_hash(self.rng.as_mut()),
        };
        if !self.socket.invite(to, &invitation) {
            return Err(FriendRefusal::NotOnline);
        }
        let lifetime = self.rules.invitation_lifetime;
        self.requests.open(invitation.hash, by, to, now, lifetime);
        Ok(Invited::Shown)
    }

    /// The one who asked, whether it still plays or not. The invitation stays until the change starts
    /// (`change` ends it), so a refusal here or a busy pair keeps it (P9-432).
    fn accept(&mut self, by: CharacterId, hash: &str) -> Result<CharacterId, FriendRefusal> {
        let now = self.clock.now();
        let open = self
            .requests
            .find(hash, by, now)
            .ok_or(FriendRefusal::NoInvitation)?;
        let list = self.lists.get(&by).ok_or(FriendRefusal::NotPlaying)?;
        if !list.has(open.from) && list.len() >= self.rules.list_limit {
            return Err(FriendRefusal::ListFull);
        }
        Ok(open.from)
    }

    /// Writes that the two are friends now, or strangers.
    fn change(&mut self, by: CharacterId, other: CharacterId, is_addition: bool, reply: Reply) {
        let pair = Pair::of(by, other);
        let Ok(at) = Timestamp::from_millisecond(self.clock.unix_millis()) else {
            tracing::error!("wall clock out of range: friend change refused");
            let _ = reply.send(Err(FriendRefusal::Failed));
            return;
        };
        if !self.running.insert(pair) {
            let _ = reply.send(Err(FriendRefusal::Busy));
            return;
        }
        self.requests.end_between(by, other);
        let change = if is_addition {
            FriendChange::Add {
                a: by,
                b: other,
                limit: i64::try_from(self.rules.list_limit).unwrap_or(i64::MAX),
                at,
            }
        } else {
            FriendChange::Remove { a: by, b: other }
        };
        let repo = Arc::clone(&self.repo);
        let done = self.done.clone();
        let writing = tokio::spawn(async move { repo.commit(change).await });
        tokio::spawn(async move {
            let is_written = match writing.await {
                Ok(Ok(())) => true,
                // The rows decide what is answered (module documentation of `friend`).
                Ok(Err(error)) => {
                    tracing::warn!(character_id = by.0, %error, "friend change not confirmed");
                    false
                }
                Err(error) => {
                    tracing::error!(character_id = by.0, %error, "friend change failed");
                    false
                }
            };
            let _ = done.send(Done::Changed(Ended {
                by,
                other,
                is_addition,
                is_written,
                reply,
            }));
        });
    }

    fn on_changed(&mut self, ended: Ended) {
        let (by, other) = (ended.by, ended.other);
        self.running.remove(&Pair::of(by, other));
        if let Some(held) = self.lists.get_mut(&other) {
            held.is_news = true;
        }
        self.read(other);
        match self.lists.get_mut(&by) {
            Some(held) => held.ended.push(ended),
            None => answer(ended, None),
        }
        self.read(by);
    }
}

/// What an invitation came to.
enum Invited {
    /// The player sees it.
    Shown,
    /// The player had asked too.
    Mutual(CharacterId),
}

/// Answers who asked for a change. `row`: the other's row in its list now, if there is one; `None` when
/// nobody could read the list.
fn answer(ended: Ended, row: Option<Option<&FriendRow>>) {
    let is_done = match row {
        Some(row) => row.is_some() == ended.is_addition,
        None => ended.is_written,
    };
    let result = match (is_done, row) {
        (true, _) if !ended.is_addition => Ok(FriendAnswer::Removed),
        (true, row) => Ok(FriendAnswer::Added {
            name: row
                .flatten()
                .map_or_else(String::new, |row| row.name.clone()),
        }),
        (false, Some(_)) => Err(FriendRefusal::Failed),
        (false, None) => Err(FriendRefusal::Unknown),
    };
    let _ = ended.reply.send(result);
}

/// 128 random bits as hex digits.
fn new_hash(rng: &mut (dyn CryptoRng + Send)) -> String {
    let mut bytes = [0_u8; 16];
    rng.fill_bytes(&mut bytes);
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing into a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}
