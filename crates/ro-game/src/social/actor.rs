//! The task of an owner ([`super`]): one loop for clans, friends, listings and whatever else has one
//! owner. The rules are the [`Owner`]'s; this file keeps the promises of the module documentation.
//!
//! **A command** names the objects it changes ([`Owner::keys`]). It is judged on memory when they are
//! free ([`Owner::judge`]) and becomes an answer, a change the owner writes by itself, or a payment. The
//! database works in tasks of its own, so a slow commit holds its objects and nothing else.
//!
//! **After a commit** the owner changes its memory ([`Owner::committed`]), players hear it, and who asked
//! gets the answer. Memory never runs ahead of the database.
//!
//! **After an unknown outcome**, or a refusal memory did not foresee, the objects are frozen and read
//! again ([`Owner::read`]), once a second until the database answers. The read must see how the lost
//! commit ended: the repository takes the lock the record held first. A fence in the character's
//! persistence queue would not show that; it is not needed either, because every change of an object
//! comes from this task.
//!
//! **A reload** of the content (Phase 8 Task 22) reaches an owner that follows a
//! [`ro_content::ContentHandle`] before the next message it handles ([`Owner::take_content`]).
//!
//! **At the end** ([`Handle::stop`]) the task refuses new commands, waits for the running steps, then
//! answers. The caller stops the owners before the instances and the persistence writer.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Debug;
use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use ro_db::DbError;
use ro_util::{CharacterId, Clock};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Interval, MissedTickBehavior};

use super::clan::bank_desk::BankTopic;
use super::desk::{Admitted, Desk, Waiting};
use super::{
    AskId, Asker, CharacterSide, PaymentEnd, PaymentOutcome, PointPayment, PointPrice, Port,
    Projection, Receipt, RequestId, Route, SocialChange, SocialCommit, SocialCommitted,
    SocialEvent, SocialInput, SocialPayment, SocialRefusal, SocialUpdate, Ticket,
};

/// How often lost projections are sent again and failed reads tried again, while there are any.
const REPAIR_CLOCK: Duration = Duration::from_secs(1);

/// A read under way.
pub type Reading<T> = Pin<Box<dyn Future<Output = Result<T, DbError>> + Send + 'static>>;

/// What a command comes to.
#[derive(Debug)]
pub enum Step<A, N> {
    /// Nothing changes.
    Answer(A),
    /// The owner writes the change by itself.
    Commit {
        /// The change.
        change: SocialChange,
        /// What [`Owner::committed`] needs to follow it.
        note: N,
    },
    /// The character who asks takes part.
    Pay {
        /// Its side.
        side: CharacterSide,
        /// The change.
        change: SocialChange,
        /// What [`Owner::committed`] needs to follow it.
        note: N,
    },
    /// The character who asks pays points.
    PayPoints {
        /// What it pays.
        price: PointPrice,
        /// The change.
        change: SocialChange,
        /// What [`Owner::committed`] needs to follow it.
        note: N,
    },
    /// Nothing is written: only memory changes, at once ([`Owner::committed`] with
    /// [`SocialCommitted::Nothing`]).
    Remember {
        /// What [`Owner::committed`] needs to follow it.
        note: N,
    },
    /// Another service changed the command's objects in the database: they are read again. The answer comes
    /// at once.
    Reread(A),
}

/// What a request of a player's client was about, where an answer needs to say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Topic {
    /// Anything: a refusal is a line of the chat window, and what was carried out shows in the projection.
    #[default]
    Other,
    /// The window of the Clan Bank.
    Bank(BankTopic),
    /// The member list of the clan window (`ServerGetGuildMemberInfo`, Phase 6 Task 10).
    Members,
    /// A request its instance follows by its number ([`Port::send_asked`]): a refusal names it (P9-293).
    Asked(AskId),
    /// The clan's notice of the day (`Server_UpdateClanNotice`): a refusal the client has a code for is
    /// `Client_UpdateClanNoticeError` (matrix-86 #71, `docs/phase-9/re-matrix86-g-ssc-leftovers.md` Q4).
    ClanNotice,
    /// A clan rename paid with the rename item (`Server_ClanNameChangeRequest`): a refusal is
    /// `Client_ClanNameChangeResult` with the client's code (matrix-86 #65).
    ClanRename,
}

/// How memory followed a commit.
#[derive(Debug)]
pub struct Followed<A> {
    /// What who asked is told.
    pub answer: A,
    /// The characters whose projection changed.
    pub changed: Vec<CharacterId>,
    /// Memory is what the database holds now. `false`: the objects are read again.
    pub is_complete: bool,
}

/// The state and the rules of a social service (module documentation).
pub trait Owner: Send + 'static {
    /// The service's name in log lines.
    const NAME: &'static str;
    /// An object that is changed by one step at a time.
    type Key: Copy + Ord + Debug + Send + 'static;
    /// What is asked of it.
    type Command: Debug + Send + 'static;
    /// What a command that was carried out answers.
    type Answer: Debug + Send + 'static;
    /// What it remembers of a running step.
    type Note: Debug + Send + 'static;
    /// What a read of an object brings.
    type Row: Send + 'static;

    /// The objects `command` of `by` changes; none for a question, which is answered at once even while
    /// everything else is busy.
    fn keys(
        &self,
        by: CharacterId,
        command: &Self::Command,
    ) -> Result<Vec<Self::Key>, SocialRefusal>;

    /// Judges `command` at `at`. Nothing changes yet.
    fn judge(
        &self,
        by: CharacterId,
        command: Self::Command,
        at: Timestamp,
    ) -> Result<Step<Self::Answer, Self::Note>, SocialRefusal>;

    /// The step with `note` is committed: memory follows.
    fn committed(&mut self, note: Self::Note, made: SocialCommitted) -> Followed<Self::Answer>;

    /// What players hear of the step with `note` beside their projections, asked before
    /// [`Self::committed`] and sent after the projections.
    fn tell(&self, note: &Self::Note, made: SocialCommitted) -> Vec<(CharacterId, SocialEvent)> {
        let _ = (note, made);
        Vec::new()
    }

    /// How a player's instance hears that a request it sent was refused for `reason`.
    fn refused(&self, reason: SocialRefusal) -> SocialInput {
        SocialInput::Refused(reason)
    }

    /// What `command` is about ([`Self::replied`], [`Self::refused_about`]).
    fn topic(command: &Self::Command) -> Topic {
        let _ = command;
        Topic::Other
    }

    /// What the instance of `by` hears when its request about `topic` was carried out with `answer`, beside the
    /// projection.
    fn replied(&self, by: CharacterId, topic: Topic, answer: &Self::Answer) -> Option<SocialInput> {
        let _ = (by, topic, answer);
        None
    }

    /// [`Self::refused`] for a request about `topic`.
    fn refused_about(&self, topic: Topic, reason: SocialRefusal) -> SocialInput {
        let _ = topic;
        self.refused(reason)
    }

    /// Reads the object `key` as the database holds it once no earlier write of it runs any more.
    fn read(&self, key: Self::Key) -> Reading<Self::Row>;

    /// Puts what was read in the place of `key`; the characters whose projection may have changed.
    fn replace(&mut self, key: Self::Key, row: Self::Row) -> Vec<CharacterId>;

    /// What the instance of `character` may know.
    fn project(&self, character: CharacterId) -> SocialUpdate;

    /// Before the task handles a message: takes the content of a reload, if there was one (Phase 8 Task 22).
    /// A pointer is compared, with no lock and no wait; the whole message is handled with what was found,
    /// as an instance handles a whole tick. Returns the characters whose projection the new content changed.
    /// Default: the owner keeps the content it was loaded with.
    fn take_content(&mut self) -> Vec<CharacterId> {
        Vec::new()
    }
}

/// Who waits for an answer.
#[derive(Debug)]
enum Reply<A> {
    /// Async code: a socket, a service.
    Task(oneshot::Sender<Result<A, SocialRefusal>>),
    /// A player's instance: it hears a refusal, and what [`Owner::replied`] has for it.
    Player(Asker, Topic),
}

#[derive(Debug)]
struct Asked<C, A> {
    command: C,
    reply: Reply<A>,
}

#[derive(Debug)]
enum Message<C, A> {
    Ask(CharacterId, Asked<C, A>),
    Entered(Asker),
    Stop(oneshot::Sender<()>),
}

/// The address of an owner. Cheap to clone.
#[derive(Debug)]
pub struct Handle<C, A> {
    tx: mpsc::Sender<Message<C, A>>,
}

impl<C, A> Clone for Handle<C, A> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
        }
    }
}

impl<C, A> Handle<C, A> {
    /// Carries out `command` of `by` and waits for the end. Only outside a tick. A caller that gives up
    /// changes nothing: the command goes on.
    ///
    /// # Errors
    /// Why it was not carried out; after [`SocialRefusal::OutcomeUnknown`] it may have been.
    pub async fn ask(&self, by: CharacterId, command: C) -> Result<A, SocialRefusal> {
        let (reply, answer) = oneshot::channel();
        let asked = Asked {
            command,
            reply: Reply::Task(reply),
        };
        self.tx
            .send(Message::Ask(by, asked))
            .await
            .map_err(|_| SocialRefusal::Closing)?;
        // The task ended with the command in it.
        answer.await.unwrap_or(Err(SocialRefusal::OutcomeUnknown))
    }

    /// Refuses new commands from now on and waits for the running ones (module documentation).
    pub async fn stop(&self) {
        let (done, stopped) = oneshot::channel();
        if self.tx.send(Message::Stop(done)).await.is_ok() {
            let _ = stopped.await;
        }
    }
}

impl<C: Debug + Send, A: Debug + Send> Port<C> for Handle<C, A> {
    fn send(&self, by: Asker, command: C) -> bool {
        let asked = Asked {
            command,
            // The owner names the topic when the command arrives.
            reply: Reply::Player(by, Topic::Other),
        };
        self.tx.try_send(Message::Ask(by.character, asked)).is_ok()
    }

    fn send_asked(&self, by: Asker, command: C, ask: AskId) -> bool {
        let asked = Asked {
            command,
            // Kept when the command arrives.
            reply: Reply::Player(by, Topic::Asked(ask)),
        };
        self.tx.try_send(Message::Ask(by.character, asked)).is_ok()
    }

    fn entered(&self, by: Asker) -> bool {
        self.tx.try_send(Message::Entered(by)).is_ok()
    }

    fn send_unheard(&self, by: CharacterId, command: C) -> bool {
        // An answer nobody waits for: the owner's send to it fails, and it goes on.
        let (reply, _) = oneshot::channel();
        let asked = Asked {
            command,
            reply: Reply::Task(reply),
        };
        self.tx.try_send(Message::Ask(by, asked)).is_ok()
    }
}

/// What an owner needs from outside.
#[derive(Clone)]
pub struct ActorDeps {
    /// The way to the instances: World.
    pub route: Arc<dyn Route>,
    /// Where the owner writes the changes no character takes part in.
    pub commits: Arc<dyn SocialCommit>,
    /// The time of the records.
    pub clock: Arc<dyn Clock>,
    /// The messages that wait for the task, and the commands that wait for a busy object.
    pub queue: NonZeroUsize,
}

/// Starts the task of `owner`, which has loaded its state. It ends when every handle is gone.
pub fn spawn<O: Owner>(
    owner: O,
    deps: ActorDeps,
) -> (Handle<O::Command, O::Answer>, JoinHandle<()>) {
    let (tx, asked) = mpsc::channel(deps.queue.get());
    let (ends_tx, ends) = mpsc::unbounded_channel();
    let (reads_tx, reads) = mpsc::unbounded_channel();
    let (lost_tx, lost) = mpsc::unbounded_channel();
    let actor = Actor {
        owner,
        desk: Desk::new(deps.queue.get()),
        deps,
        steps: HashMap::new(),
        version: 0,
        ends: ends_tx,
        reads: reads_tx,
        lost: lost_tx,
        unread: BTreeSet::new(),
        behind: BTreeSet::new(),
        stopping: Vec::new(),
        is_open: true,
    };
    let inbox = Inbox {
        asked,
        ends,
        reads,
        lost,
    };
    (Handle { tx }, tokio::spawn(actor.run(inbox)))
}

/// A read of one object of `O`, with its key.
type ReadOf<O> = (<O as Owner>::Key, Result<<O as Owner>::Row, DbError>);

/// What the task hears.
struct Inbox<O: Owner> {
    asked: mpsc::Receiver<Message<O::Command, O::Answer>>,
    ends: mpsc::UnboundedReceiver<PaymentEnd>,
    reads: mpsc::UnboundedReceiver<ReadOf<O>>,
    lost: mpsc::UnboundedReceiver<CharacterId>,
}

struct Running<O: Owner> {
    note: O::Note,
    reply: Reply<O::Answer>,
}

struct Actor<O: Owner> {
    owner: O,
    deps: ActorDeps,
    desk: Desk<O::Key, Asked<O::Command, O::Answer>>,
    steps: HashMap<RequestId, Running<O>>,
    /// Counts the changes of the state: the version of a projection.
    version: u64,
    ends: mpsc::UnboundedSender<PaymentEnd>,
    reads: mpsc::UnboundedSender<ReadOf<O>>,
    lost: mpsc::UnboundedSender<CharacterId>,
    /// Frozen objects whose last read failed.
    unread: BTreeSet<O::Key>,
    /// Characters whose last projection was lost.
    behind: BTreeSet<CharacterId>,
    /// Who waits for the running steps to end.
    stopping: Vec<oneshot::Sender<()>>,
    is_open: bool,
}

impl<O: Owner> Actor<O> {
    async fn run(mut self, mut inbox: Inbox<O>) {
        let mut clock = repair_clock();
        loop {
            let repairs = !self.unread.is_empty() || !self.behind.is_empty();
            tokio::select! {
                biased;
                // `self` holds a sender of each of the three, so they never close.
                Some(end) = inbox.ends.recv() => {
                    self.take_content();
                    self.on_end(end);
                }
                Some((key, row)) = inbox.reads.recv() => {
                    self.take_content();
                    self.on_read(key, row);
                }
                Some(character) = inbox.lost.recv() => {
                    self.behind.insert(character);
                }
                _ = clock.tick(), if repairs => {
                    self.take_content();
                    self.repair();
                }
                message = inbox.asked.recv() => match message {
                    Some(Message::Ask(by, asked)) => {
                        self.take_content();
                        self.on_command(by, asked);
                    }
                    Some(Message::Entered(by)) => {
                        self.take_content();
                        self.project(by.character);
                    }
                    Some(Message::Stop(done)) => self.on_stop(done),
                    None => break,
                },
            }
            if self.desk.is_idle() {
                for done in self.stopping.drain(..) {
                    let _ = done.send(());
                }
            }
        }
        // The steps still running are written or not without us; the next start reads what stands.
        tracing::info!(
            service = O::NAME,
            running = self.steps.len(),
            "social service ended"
        );
    }

    fn on_command(&mut self, by: CharacterId, mut asked: Asked<O::Command, O::Answer>) {
        // A numbered request keeps its number (`Port::send_asked`).
        if let Reply::Player(_, topic) = &mut asked.reply
            && *topic == Topic::Other
        {
            *topic = O::topic(&asked.command);
        }
        if !self.is_open {
            self.answer(asked.reply, Err(SocialRefusal::Closing));
            return;
        }
        let keys = match self.owner.keys(by, &asked.command) {
            Ok(keys) => keys,
            Err(reason) => {
                self.answer(asked.reply, Err(reason));
                return;
            }
        };
        match self.desk.admit(by, keys.clone(), asked) {
            Admitted::Run(asked) => self.run_command(by, keys, asked),
            Admitted::Waits => {}
            Admitted::Refused(asked, reason) => self.answer(asked.reply, Err(reason)),
        }
    }

    /// Judges a command whose objects are free and starts what it comes to.
    fn run_command(
        &mut self,
        by: CharacterId,
        keys: Vec<O::Key>,
        asked: Asked<O::Command, O::Answer>,
    ) {
        let Asked { command, reply } = asked;
        let Ok(at) = Timestamp::from_millisecond(self.deps.clock.unix_millis()) else {
            tracing::error!(
                service = O::NAME,
                "wall clock out of range: command refused"
            );
            self.answer(reply, Err(SocialRefusal::Busy));
            return;
        };
        match self.owner.judge(by, command, at) {
            Err(reason) => {
                tracing::debug!(
                    service = O::NAME,
                    character_id = by.0,
                    %reason,
                    "social command refused"
                );
                self.answer(reply, Err(reason));
            }
            Ok(Step::Answer(answer)) => self.answer(reply, Ok(answer)),
            // The desk lets a command without objects pass beside a running step of its character.
            Ok(Step::Commit { .. } | Step::Pay { .. } | Step::PayPoints { .. })
                if keys.is_empty() =>
            {
                tracing::error!(service = O::NAME, "a step that names no object: refused");
                self.answer(reply, Err(SocialRefusal::Invalid));
            }
            Ok(Step::Reread(answer)) => {
                self.answer(reply, Ok(answer));
                self.freeze(&keys);
            }
            Ok(Step::Commit { change, note }) => {
                let mut ticket = self.open(by, keys, note, reply);
                let writing = self.deps.commits.commit(change.alone(at));
                tokio::spawn(async move {
                    // A panic of the commit drops the ticket: unknown.
                    ticket.sent();
                    ticket.end(match writing.await {
                        Ok(made) => PaymentOutcome::Committed(made),
                        Err(error) => match SocialRefusal::from(&error) {
                            SocialRefusal::OutcomeUnknown => PaymentOutcome::Unknown,
                            reason => PaymentOutcome::Refused(reason),
                        },
                    });
                });
            }
            Ok(Step::Remember { note }) => {
                let is_complete = self.follow(note, SocialCommitted::Nothing, reply);
                if !is_complete {
                    self.freeze(&keys);
                }
            }
            Ok(Step::PayPoints {
                price,
                change,
                note,
            }) => {
                let admission = asking_admission(&reply);
                let ticket = self.open(by, keys, note, reply);
                let payment = PointPayment {
                    price,
                    change,
                    ticket,
                };
                self.deps
                    .route
                    .deliver(by, admission, SocialInput::PayPoints(Box::new(payment)));
            }
            Ok(Step::Pay { side, change, note }) => {
                let admission = asking_admission(&reply);
                let ticket = self.open(by, keys, note, reply);
                let payment = SocialPayment {
                    side,
                    change,
                    ticket,
                };
                self.deps
                    .route
                    .deliver(by, admission, SocialInput::Pay(Box::new(payment)));
            }
        }
    }

    fn open(
        &mut self,
        by: CharacterId,
        keys: Vec<O::Key>,
        note: O::Note,
        reply: Reply<O::Answer>,
    ) -> Ticket {
        let request = self.desk.start(by, keys);
        self.steps.insert(request, Running { note, reply });
        Ticket::new(request, self.ends.clone())
    }

    fn on_end(&mut self, end: PaymentEnd) {
        let (Some(keys), Some(Running { note, reply })) =
            (self.desk.end(end.request), self.steps.remove(&end.request))
        else {
            tracing::error!(service = O::NAME, request = end.request.0, "end of no step");
            return;
        };
        let refused = match end.outcome {
            PaymentOutcome::Committed(made) => Ok(self.follow(note, made, reply)),
            PaymentOutcome::Refused(reason) => Err((reason, reply)),
            PaymentOutcome::Unknown => Err((SocialRefusal::OutcomeUnknown, reply)),
        };
        let is_known = match refused {
            Ok(is_complete) => is_complete,
            Err((reason, reply)) => {
                let is_known = !reason.is_surprise();
                if !is_known {
                    tracing::error!(
                        service = O::NAME,
                        ?keys,
                        %reason,
                        "memory and database may disagree: the objects are read again"
                    );
                }
                self.answer(reply, Err(reason));
                is_known
            }
        };
        if !is_known {
            self.freeze(&keys);
        }
        self.run_waiting();
    }

    /// Memory follows the step with `note`, players hear it, who asked is answered; whether memory is what
    /// the database holds now.
    fn follow(&mut self, note: O::Note, made: SocialCommitted, reply: Reply<O::Answer>) -> bool {
        let told = self.owner.tell(&note, made.clone());
        let followed = self.owner.committed(note, made);
        self.changed(followed.changed);
        for (character, event) in told {
            self.deps
                .route
                .deliver(character, None, SocialInput::Event(event));
        }
        self.answer(reply, Ok(followed.answer));
        followed.is_complete
    }

    /// Reads `keys` again; until then nothing changes them.
    fn freeze(&mut self, keys: &[O::Key]) {
        for waiting in self.desk.freeze(keys) {
            self.answer(waiting.command.reply, Err(SocialRefusal::BeingChecked));
        }
        for key in keys {
            self.read(*key);
        }
    }

    fn read(&self, key: O::Key) {
        let reading = tokio::spawn(self.owner.read(key));
        let reads = self.reads.clone();
        tokio::spawn(async move {
            let row = reading
                .await
                .unwrap_or(Err(DbError::NoSuchRow("result of a failed read")));
            let _ = reads.send((key, row));
        });
    }

    fn on_read(&mut self, key: O::Key, row: Result<O::Row, DbError>) {
        match row {
            Ok(row) => {
                let changed = self.owner.replace(key, row);
                self.changed(changed);
                self.desk.thaw(key);
                tracing::info!(service = O::NAME, ?key, "read again");
                self.run_waiting();
            }
            Err(error) => {
                tracing::error!(service = O::NAME, ?key, %error, "not read again yet");
                self.unread.insert(key);
            }
        }
    }

    fn run_waiting(&mut self) {
        while let Some(Waiting { by, keys, command }) = self.desk.ready() {
            match self.owner.keys(by, &command.command) {
                Ok(now) if now == keys => self.run_command(by, keys, command),
                // What it needs is another object by now: it is taken as if it came now.
                _ => self.on_command(by, command),
            }
        }
    }

    fn on_stop(&mut self, done: oneshot::Sender<()>) {
        self.is_open = false;
        self.stopping.push(done);
        for waiting in self.desk.clear() {
            self.answer(waiting.command.reply, Err(SocialRefusal::Closing));
        }
    }

    /// Before a message: the owner takes the content of a reload ([`Owner::take_content`]), and the
    /// characters whose projection it changed hear it.
    fn take_content(&mut self) {
        let changed = self.owner.take_content();
        if !changed.is_empty() {
            self.changed(changed);
        }
    }

    /// The projections of `characters` changed.
    fn changed(&mut self, characters: Vec<CharacterId>) {
        self.version = self.version.saturating_add(1);
        for character in characters {
            self.project(character);
        }
    }

    /// Sends the instance of `character` its state. One that does not play misses nothing.
    fn project(&self, character: CharacterId) {
        let projection = Projection::new(
            self.version,
            self.owner.project(character),
            Receipt::new(character, self.lost.clone()),
        );
        self.deps
            .route
            .deliver(character, None, SocialInput::Update(projection));
    }

    /// Sends what was lost and reads what could not be read.
    fn repair(&mut self) {
        for character in std::mem::take(&mut self.behind) {
            self.project(character);
        }
        for key in std::mem::take(&mut self.unread) {
            self.read(key);
        }
    }

    fn answer(&self, reply: Reply<O::Answer>, result: Result<O::Answer, SocialRefusal>) {
        match (reply, result) {
            (Reply::Task(reply), result) => {
                // The asker may have given up.
                let _ = reply.send(result);
            }
            (Reply::Player(asker, topic), Err(reason)) => self.deps.route.deliver(
                asker.character,
                Some(asker.admission),
                self.owner.refused_about(topic, reason),
            ),
            (Reply::Player(asker, topic), Ok(answer)) => {
                if let Some(word) = self.owner.replied(asker.character, topic, &answer) {
                    let admission = Some(asker.admission);
                    self.deps.route.deliver(asker.character, admission, word);
                }
            }
        }
    }
}

/// A client's request names its admission; a socket's goes to the one that plays now.
fn asking_admission<A>(reply: &Reply<A>) -> Option<crate::world::AdmissionId> {
    match reply {
        Reply::Player(asker, _) => Some(asker.admission),
        Reply::Task(_) => None,
    }
}

fn repair_clock() -> Interval {
    let mut clock = tokio::time::interval(REPAIR_CLOCK);
    clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
    clock
}
