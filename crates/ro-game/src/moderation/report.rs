//! Reports of players about chat (`ReportPMChat(TargetUserName, LogTitle, LogBody)`; plan Phase 6 Task
//! 19): the way of a report from the client's call to `game.chat_report`.
//!
//! **The tick never waits (R-ARCH-1).** The instance reads the call ([`ReportRequest::read`]), asks its
//! own [`ReportLimit`] and hands the report to one task of the server through [`ReportPort`]. That task
//! has a limit of its own, which a change of the zone or a new login does not reset, looks the name up and
//! writes the row. So a flood costs one map lookup a call, and at most
//! [`REPORTS_PER_WINDOW`] look-ups an hour reach the database.
//!
//! **The reported player may be gone**: it is looked up in the database, not among the players in the
//! game. A deleted character is found too. A name nobody has or had is no report.
//!
//! **The text is personal** (R-SEC-1): it is in no log line and in no `Debug` output. The reporter gets
//! no answer: the client has no message for one that is known.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;

use jiff::{SignedDuration, Timestamp};
use ro_db::moderation::PgModeration;
use ro_db::{ChatReport, DbError, PgChatReports, valid_character_name};
use ro_protocol::FString;
use ro_protocol::rpcs::social_system_component_c::ReportPmChatParams;
use ro_util::CharacterId;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Reports one player may send in a [`WINDOW`] (`guessed`).
pub const REPORTS_PER_WINDOW: usize = 5;
/// The window of [`REPORTS_PER_WINDOW`]: an hour.
const WINDOW: SignedDuration = SignedDuration::from_hours(1);
/// The longest title kept, in characters (`guessed`; the table takes 200).
pub const MAX_TITLE_CHARS: usize = 100;
/// The longest body kept, in characters (`guessed`; the table takes 4,000).
pub const MAX_BODY_CHARS: usize = 2_000;
/// The reports that wait for the task. Ours, not protocol.
const QUEUE: usize = 64;

/// Why a call is no report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReportRefusal {
    /// The name cannot be a character's.
    #[error("the reported name is no character name")]
    Name,
    /// The title or the body is no text.
    #[error("the text of the report cannot be read")]
    Text,
    /// Neither a title nor a body.
    #[error("the report is empty")]
    Empty,
}

/// A report as the client sent it, within our limits. Its `Debug` hides the text and the name.
#[derive(Clone, PartialEq, Eq)]
pub struct ReportRequest {
    /// Who reports.
    pub reporter: CharacterId,
    /// The reported name.
    pub target_name: String,
    /// The title, at most [`MAX_TITLE_CHARS`].
    pub title: String,
    /// The body, at most [`MAX_BODY_CHARS`].
    pub body: String,
    /// When the server read it.
    pub at: Timestamp,
}

impl std::fmt::Debug for ReportRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReportRequest")
            .field("reporter", &self.reporter)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl ReportRequest {
    /// The report of `reporter` in the call `params`, read at `at`. A longer text is cut: a chat log
    /// that is too long is still a report.
    ///
    /// # Errors
    /// [`ReportRefusal`].
    pub fn read(
        reporter: CharacterId,
        params: &ReportPmChatParams,
        at: Timestamp,
    ) -> Result<Self, ReportRefusal> {
        let target_name = text(params.target_user_name.as_ref())
            .ok_or(ReportRefusal::Name)?
            .trim()
            .to_owned();
        if !valid_character_name(&target_name) {
            return Err(ReportRefusal::Name);
        }
        let title = text(params.log_title.as_ref()).ok_or(ReportRefusal::Text)?;
        let body = text(params.log_body.as_ref()).ok_or(ReportRefusal::Text)?;
        if title.trim().is_empty() && body.trim().is_empty() {
            return Err(ReportRefusal::Empty);
        }
        Ok(Self {
            reporter,
            target_name,
            title: title.chars().take(MAX_TITLE_CHARS).collect(),
            body: body.chars().take(MAX_BODY_CHARS).collect(),
            at,
        })
    }
}

/// A string of the call; an absent one is empty. `None` when it is no text.
fn text(value: Option<&FString>) -> Option<String> {
    value.map_or_else(|| Some(String::new()), |value| value.to_text().ok())
}

/// How many reports each player sent in the last hour.
#[derive(Debug, Default)]
pub struct ReportLimit {
    taken: BTreeMap<CharacterId, VecDeque<Timestamp>>,
    swept_at: Option<Timestamp>,
}

impl ReportLimit {
    /// Counts a report of `reporter` at `at`; `false` when it is one too many. A refused one does not
    /// count, so the next hour begins with the oldest report that was taken.
    pub fn take(&mut self, reporter: CharacterId, at: Timestamp) -> bool {
        self.sweep(at);
        let times = self.taken.entry(reporter).or_default();
        while times.front().is_some_and(|time| over(*time, at)) {
            times.pop_front();
        }
        if times.len() >= REPORTS_PER_WINDOW {
            return false;
        }
        times.push_back(at);
        true
    }

    /// The players the limit remembers.
    pub fn len(&self) -> usize {
        self.taken.len()
    }

    /// Whether it remembers nobody.
    pub fn is_empty(&self) -> bool {
        self.taken.is_empty()
    }

    /// Forgets the players without a report in the last hour, once an hour.
    fn sweep(&mut self, at: Timestamp) {
        if self.swept_at.is_some_and(|swept| !over(swept, at)) {
            return;
        }
        self.swept_at = Some(at);
        self.taken
            .retain(|_, times| times.back().is_some_and(|time| !over(*time, at)));
    }
}

/// Whether `time` is a whole [`WINDOW`] before `at`.
fn over(time: Timestamp, at: Timestamp) -> bool {
    at.duration_since(time) >= WINDOW
}

/// Where the reports are kept: Postgres in the server, memory in tests.
pub trait ReportStore: Send + Sync + 'static {
    /// The character of that name, in the game or not, deleted ones included.
    fn find_character(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<CharacterId>, DbError>> + Send;

    /// Stores `report`.
    fn insert(&self, report: &ChatReport) -> impl Future<Output = Result<(), DbError>> + Send;
}

/// The reports in Postgres.
#[derive(Debug, Clone)]
pub struct PgReportStore {
    names: PgModeration,
    reports: PgChatReports,
}

impl PgReportStore {
    /// A store on `pool`.
    pub fn new(pool: ro_db::PgPool) -> Self {
        Self {
            names: PgModeration::new(pool.clone()),
            reports: PgChatReports::new(pool),
        }
    }
}

impl ReportStore for PgReportStore {
    async fn find_character(&self, name: &str) -> Result<Option<CharacterId>, DbError> {
        self.names.find_character(name).await
    }

    async fn insert(&self, report: &ChatReport) -> Result<(), DbError> {
        self.reports.insert(report).await
    }
}

/// The way of an instance to the task that keeps the reports.
#[derive(Debug, Clone)]
pub struct ReportPort {
    tx: mpsc::Sender<ReportRequest>,
}

impl ReportPort {
    /// Hands the report on without waiting; `false` when the queue is full or the task has ended: the
    /// report is lost.
    pub fn send(&self, request: ReportRequest) -> bool {
        self.tx.try_send(request).is_ok()
    }
}

/// Starts the task that keeps the reports in `store`. It ends when every port is gone, after the reports
/// that wait.
pub fn spawn_reports<S: ReportStore>(store: S) -> (ReportPort, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel(QUEUE);
    (ReportPort { tx }, tokio::spawn(run(store, rx)))
}

async fn run<S: ReportStore>(store: S, mut rx: mpsc::Receiver<ReportRequest>) {
    let mut limit = ReportLimit::default();
    while let Some(request) = rx.recv().await {
        let reporter = request.reporter;
        if !limit.take(reporter, request.at) {
            tracing::debug!(
                character_id = reporter.0,
                "chat report over the hourly limit dropped"
            );
            continue;
        }
        match keep(&store, request).await {
            Ok(Some(target)) => tracing::info!(
                character_id = reporter.0,
                target_id = target.0,
                "chat report stored"
            ),
            Ok(None) => tracing::debug!(
                character_id = reporter.0,
                "chat report about nobody or about the reporter dropped"
            ),
            Err(error) => {
                tracing::error!(character_id = reporter.0, %error, "chat report lost");
            }
        }
    }
}

/// Stores `request`; the reported character, or `None` when the name is nobody's or the reporter's own.
async fn keep<S: ReportStore>(
    store: &S,
    request: ReportRequest,
) -> Result<Option<CharacterId>, DbError> {
    let Some(target) = store
        .find_character(&request.target_name)
        .await?
        .filter(|target| *target != request.reporter)
    else {
        return Ok(None);
    };
    store
        .insert(&ChatReport {
            reporter: request.reporter,
            target,
            title: request.title,
            body: request.body,
            at: request.at,
        })
        .await?;
    Ok(Some(target))
}
