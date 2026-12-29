//! What follows from a violation, in the running instance (Phase 8 Task 19). The rules themselves are in
//! [`crate::violation_policy`]; this is where violations reach them and where a step is carried out.
//!
//! **How a violation gets here.** Whoever records one in the apply phase notes it ([`Policy::note`]); the
//! next tick's apply phase begins with [`Instance::policy_pass`], which judges the notes. So a player is
//! never removed in the middle of the work that found the violation. A violation that an endpoint sees
//! arrives as [`InstanceInput::Violation`].
//!
//! **Nothing before a login counts.** An [`InstanceInput::Violation`] names an [`AdmissionId`], and only
//! World makes one, for a login that succeeded; the endpoints send it from the state that holds it. The
//! line about a login under a false identity names its victim's character and has no admission, so it
//! stays a line. The instance checks the admission against the player's current one, as for every message.
//!
//! **The ledger** lies in the player's [`crate::world::LeaveReporter`] and so leaves with it whatever ends
//! the stay: a channel change, a logout, a kick, a panic of the instance. World keeps it by account and
//! gives it to the next admission.
//!
//! Without [`Instance::set_policy`] nothing is noted and nothing judged (the tests of other systems).

mod captcha;
mod player_report;
mod reports;
mod watch;

pub use self::player_report::ReportClaim;

use self::watch::Watched;
use super::{Instance, InstanceInput, LeaveReason};
use crate::client_report::ReportWatch;
use crate::hardware_id::HardwareDesk;
use crate::movement::PlacementKind;
use crate::play_event::PlayEvent;
use crate::player::Authority;
use crate::teleport::gate::TRANSFER_LEAVE_DELAY;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::violation_policy::{
    Crowd, CrowdSettings, Finding, KICK_NOTICE, Rules, Signature, Standing, Step, notice,
};
use crate::world::{AdmissionId, WorldHandle};
use ro_protocol::refusal::{Refusal, RefusalLevel};
use ro_util::{AccountId, CharacterId};
use slotmap::SecondaryMap;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Most violations noted in one tick; more are counted and logged as ever, and only the rules miss them.
/// At most one a second counts for a rule anyway.
const MAX_NOTED: usize = 1024;

/// How long refused moves do not count after the server placed the player, after its entry and after a tick
/// of ours that came late: the client needs a moment to learn of it (guessed).
const MOVE_EXCUSE: Duration = Duration::from_secs(5);

/// A tick that comes so many periods after the last one was late (guessed).
const LATE_TICKS: u32 = 5;

/// How often World hears of one account and cause: often enough for its window of five minutes.
const TELL_WORLD_EVERY: Duration = Duration::from_secs(60);

/// How often the crowds forget what is old.
const EXPIRE_EVERY: Duration = Duration::from_secs(60);

/// What an instance needs to judge (configuration `[violation]`).
#[derive(Debug, Clone)]
pub struct PolicyDeps {
    /// The checked rules, the same in every instance.
    pub rules: Arc<Rules>,
    /// When a violation of many is our fault.
    pub crowd: CrowdSettings,
    /// Whether a client that claims to be a GM and is none is disconnected at once, as the official
    /// server does. Off until the user has decided.
    pub gm_claim_disconnect: bool,
    /// Where a kick goes to be written down for the time after a restart (`ro-server`, `kick_log.rs`).
    pub kicks: Option<mpsc::Sender<KickRecord>>,
    /// World, which counts over all instances ([`WorldHandle::report_cause`]).
    pub world: Option<WorldHandle>,
}

/// A kick by a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickRecord {
    /// Who.
    pub account: AccountId,
    /// With which character.
    pub character: CharacterId,
    /// Why.
    pub finding: Finding,
}

/// A player that was told to go.
#[derive(Debug, Clone, Copy)]
struct Quitting {
    character: CharacterId,
    admission: AdmissionId,
    due: Instant,
}

/// The state of the policy in one instance.
#[derive(Debug, Default)]
pub(super) struct Policy {
    live: Option<Live>,
    noted: Vec<(Violation, Instant)>,
    quitting: Vec<Quitting>,
    last_pass: Option<Instant>,
    watched: SecondaryMap<PlayerId, Watched>,
    /// The clients' reports about themselves (Phase 8 Task 20); works without rules too.
    reports: SecondaryMap<PlayerId, ReportWatch>,
    look_for_reports: Option<Instant>,
    /// The captchas that wait for an answer (Phase 8 Task 20).
    captchas: SecondaryMap<PlayerId, captcha::Asked>,
    /// Who reported whom.
    player_reports: player_report::Reports,
    /// The reporters each player's client was told of in this stay, the client's own list (P9-450).
    reported_by: SecondaryMap<PlayerId, crate::captcha::ReportedBy>,
    /// The players whose captcha went unsolved in this stay (K363, P9-450): their upgrades are refused, and
    /// their client was told `ClientZblock`.
    macro_detected: SecondaryMap<PlayerId, ()>,
    /// When each player was last checked or entered, for the check of the keys (P9-450).
    keys_checked: SecondaryMap<PlayerId, Instant>,
    /// The GM who watches each watched player (`/spy`, K368, P9-452).
    spied_by: SecondaryMap<PlayerId, CharacterId>,
    /// Where reports and captchas are written down.
    play_log: Option<mpsc::Sender<PlayEvent>>,
    /// Where the machines of the players are noted (Phase 8 Task 20).
    hardware: Option<HardwareDesk>,
}

#[derive(Debug)]
struct Live {
    deps: PolicyDeps,
    crowd: Crowd,
    /// What World holds for a fault of ours.
    stopped_by_world: BTreeSet<Signature>,
    /// What World was told, and when.
    told: HashMap<(Signature, AccountId), Instant>,
    expire_at: Option<Instant>,
}

impl Live {
    /// Tells World who did what, once a minute for each account and cause. A full queue drops it: the
    /// next violation tells it again.
    fn tell_world(
        &mut self,
        from: super::InstanceId,
        cause: Signature,
        account: AccountId,
        at: Instant,
    ) {
        let Some(world) = &self.deps.world else {
            return;
        };
        let recent = self
            .told
            .get(&(cause, account))
            .is_some_and(|told| at.saturating_duration_since(*told) < TELL_WORLD_EVERY);
        if !recent && world.report_cause(from, cause, account) {
            self.told.insert((cause, account), at);
        }
    }
}

impl Policy {
    /// Notes a violation of a player of this instance, seen at `at`. The caller logs and counts it.
    pub(super) fn note(&mut self, violation: &Violation, at: Instant) {
        // `Low` never has a consequence.
        let counts = violation.severity > Severity::Low && violation.context.character.is_some();
        if self.live.is_some() && counts && self.noted.len() < MAX_NOTED {
            self.noted.push((*violation, at));
        }
    }

    /// Notes a request the server refuses on purpose.
    pub(super) fn note_refusal(&mut self, refusal: &Refusal, character: CharacterId, at: Instant) {
        if let Some(violation) = refused_violation(refusal, character) {
            self.note(&violation, at);
        }
    }
}

/// The violation a refused request stands for; `None` for one the unmodified client sends by itself.
pub(crate) fn refused_violation(refusal: &Refusal, character: CharacterId) -> Option<Violation> {
    let severity = match refusal.level {
        RefusalLevel::Expected => return None,
        RefusalLevel::Low => Severity::Low,
        RefusalLevel::Medium => Severity::Medium,
        RefusalLevel::High => Severity::High,
    };
    Some(Violation {
        kind: ViolationKind::RefusedCall,
        severity,
        context: ViolationContext {
            character: Some(character),
            opcode: None,
            detail: refusal.record,
        },
    })
}

fn standing(authority: Authority) -> Standing {
    match authority {
        Authority::AuthorityGameMaster => Standing::FullGm,
        Authority::AuthorityLimitedGameMaster => Standing::LimitedGm,
        _ => Standing::Player,
    }
}

impl Instance {
    /// Judges violations from now on. The rules stay the same for the instance's life: a ledger names
    /// them by number.
    pub fn set_policy(&mut self, deps: PolicyDeps) {
        self.policy.live = Some(Live {
            crowd: Crowd::new(deps.crowd),
            deps,
            stopped_by_world: BTreeSet::new(),
            told: HashMap::new(),
            expire_at: None,
        });
    }

    /// Notes the machines of the players from now on.
    pub fn set_hardware(&mut self, desk: HardwareDesk) {
        self.policy.hardware = Some(desk);
    }

    /// Writes the players' reports and captchas down from now on.
    pub fn set_play_log(&mut self, log: mpsc::Sender<PlayEvent>) {
        self.policy.play_log = Some(log);
    }

    /// Start of the apply phase: takes what the endpoints reported, judges what was noted since the last
    /// tick and lets the players go that were told to.
    pub(super) fn policy_pass(&mut self) {
        self.take_client_reports(self.tick_at);
        self.end_captchas(self.tick_at);
        self.check_keys(self.tick_at);
        self.ask_owed_captchas(self.tick_at);
        let Some(live) = &mut self.policy.live else {
            return;
        };
        let now = self.tick_at;
        if live.expire_at.is_none_or(|at| at <= now) {
            live.expire_at = now.checked_add(EXPIRE_EVERY);
            live.told
                .retain(|_, at| now.saturating_duration_since(*at) < TELL_WORLD_EVERY);
            for cause in live.crowd.expire(now) {
                tracing::info!(?cause, "the rules for this violation work again");
            }
        }
        let late = self.policy.last_pass.replace(now).is_some_and(|last| {
            now.saturating_duration_since(last) >= self.budget.saturating_mul(LATE_TICKS)
        });
        if late {
            let all: Vec<PlayerId> = self.players.keys().collect();
            for player in all {
                self.excuse_moves(player);
            }
        }
        self.watch_players(now);
        self.take_faults();
        self.take_reported();
        let mut noted = std::mem::take(&mut self.policy.noted);
        for (violation, at) in noted.drain(..) {
            self.judge(&violation, at);
        }
        // Judging notes nothing; the allocation serves the next tick (R-RUST-7).
        self.policy.noted = noted;
        self.let_go(now);
    }

    /// World's word that a violation is a fault of ours, or is none any more.
    fn take_faults(&mut self) {
        let mut stopped = Vec::new();
        if let Some(live) = &mut self.policy.live {
            for input in self.inputs.iter().flatten() {
                if let InstanceInput::SharedFault { cause, is_paused } = input {
                    if *is_paused {
                        live.stopped_by_world.insert(*cause);
                        stopped.push(*cause);
                    } else {
                        live.stopped_by_world.remove(cause);
                    }
                }
            }
        }
        for cause in stopped {
            self.withdraw(&cause);
        }
    }

    /// Strikes `cause` out of every ledger here.
    fn withdraw(&mut self, cause: &Signature) {
        for placed in self.players.values_mut() {
            if let Some(conn) = placed.conn.as_mut() {
                conn.leave.ledger_mut().withdraw(cause);
            }
        }
    }

    /// The reports of the endpoints among this tick's inputs; one of an older admission is dropped.
    fn take_reported(&mut self) {
        for input in self.inputs.iter().flatten() {
            let InstanceInput::Violation {
                character,
                admission,
                violation,
                at,
            } = input
            else {
                continue;
            };
            let is_current = self
                .by_character
                .get(character)
                .and_then(|id| self.players.get(*id))
                .is_some_and(|placed| placed.admission == *admission);
            if is_current {
                self.policy.note(violation, *at);
            }
        }
    }

    fn judge(&mut self, violation: &Violation, at: Instant) {
        let Some(id) = violation
            .context
            .character
            .and_then(|character| self.player_id(character))
        else {
            return;
        };
        let online = self.players.len();
        let from = self.id;
        let (Some(live), Some(placed)) = (&mut self.policy.live, self.players.get(id)) else {
            return;
        };
        let cause = Signature::of(violation);
        let who = standing(placed.player.authority);
        let (character, account) = (placed.player.character, placed.player.account);
        if who == Standing::Player {
            live.tell_world(from, cause, account, at);
        }
        if who == Standing::Player
            && let Some(players) = live.crowd.note(cause, account, online, at)
        {
            tracing::error!(
                ?cause,
                players,
                online,
                accounts = ?live.crowd.accounts(&cause).map(|a| a.0).collect::<Vec<_>>(),
                "many players at once do the same forbidden thing: most likely our fault; its rules stop"
            );
            self.withdraw(&cause);
        }
        let Some(live) = &self.policy.live else {
            return;
        };
        let is_paused = live.crowd.is_paused(&cause) || live.stopped_by_world.contains(&cause);
        let rules = Arc::clone(&live.deps.rules);
        let Some(conn) = self.players.get_mut(id).and_then(|p| p.conn.as_mut()) else {
            return;
        };
        let entered = conn.joined_at;
        let ledger = conn.leave.ledger_mut();
        if at.saturating_duration_since(entered) < MOVE_EXCUSE {
            ledger.excuse_moves(entered, MOVE_EXCUSE);
        }
        let verdict = ledger.judge(violation, who, is_paused, at, &rules);
        if let (Some(step), Some(finding)) = (verdict.withheld, verdict.finding) {
            tracing::warn!(
                character_id = character.0,
                step = step.as_str(),
                %finding,
                "a rule asks for more than the server may do by itself: held back"
            );
        }
        match verdict.step {
            // A refused move is corrected where it was refused (`[movement]`).
            Step::Log | Step::Correct => {}
            Step::Warn => {
                self.service_line(id, notice(violation.kind), false);
                if let Some(finding) = verdict.finding {
                    tracing::warn!(character_id = character.0, %finding, "player warned");
                }
            }
            Step::Kick => {
                self.service_line(id, KICK_NOTICE, false);
                self.send_away(id);
                if let Some(finding) = verdict.finding {
                    self.remember_kick(KickRecord {
                        account,
                        character,
                        finding,
                    });
                    tracing::warn!(
                        character_id = character.0,
                        %finding,
                        review = verdict.review,
                        "player disconnected by a rule"
                    );
                }
            }
        }
    }

    /// Hands a kick over to be written down. Never waits.
    fn remember_kick(&self, kick: KickRecord) {
        let Some(kicks) = self
            .policy
            .live
            .as_ref()
            .and_then(|l| l.deps.kicks.as_ref())
        else {
            return;
        };
        if kicks.try_send(kick).is_err() {
            tracing::error!(
                account_id = kick.account.0,
                "a kick is not written to the account's history: the queue is full or closed"
            );
        }
    }

    /// Refused moves of `player` do not count for a while: the server itself moved it, or came late.
    pub(super) fn excuse_moves(&mut self, player: PlayerId) {
        let now = self.tick_at;
        if self.policy.live.is_none() {
            return;
        }
        if let Some(conn) = self.players.get_mut(player).and_then(|p| p.conn.as_mut()) {
            conn.leave.ledger_mut().excuse_moves(now, MOVE_EXCUSE);
        }
    }

    /// The server placed `player` somewhere. A correction excuses nothing: it answers a refused move, and a
    /// client that ignores it would be excused for ever.
    pub(super) fn excuse_placed(&mut self, player: PlayerId, kind: PlacementKind) {
        if kind != PlacementKind::CORRECTION {
            self.excuse_moves(player);
        }
    }

    /// `PC.E106F975E`: the client of a GM says every 15 s that it is one. The official server compares that
    /// with the account; a false claim means a changed client. It is a violation like a GM command
    /// without the right, and with [`PolicyDeps::gm_claim_disconnect`] the end of the session, for which
    /// the client is told to close itself (`PC.B9C2B9E`), as officially.
    pub(super) fn judge_gm_claim(&mut self, id: PlayerId, claims_gm: bool) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if !claims_gm || standing(placed.player.authority) != Standing::Player {
            return;
        }
        let violation = Violation {
            kind: ViolationKind::UnauthorizedGm,
            severity: Severity::High,
            context: ViolationContext {
                character: Some(placed.player.character),
                opcode: None,
                detail: "client claims to be a GM, the account is none",
            },
        };
        self.record_violation(&violation);
        let disconnects = self
            .policy
            .live
            .as_ref()
            .is_some_and(|live| live.deps.gm_claim_disconnect);
        if disconnects {
            let now = self.tick_at;
            if let Some(session) = self.udp_session_mut(id) {
                session.tell_quit();
                // K403 (3): the link is closed for a violation; the client hears why first.
                session.say_security_violation(now);
            }
            self.send_away(id);
        }
    }

    /// `player` leaves in a moment, once the messages of this tick had time to reach it.
    fn send_away(&mut self, player: PlayerId) {
        let Some(placed) = self.players.get(player) else {
            return;
        };
        let (character, admission) = (placed.player.character, placed.admission);
        if self
            .policy
            .quitting
            .iter()
            .any(|q| q.admission == admission)
        {
            return;
        }
        self.policy.quitting.push(Quitting {
            character,
            admission,
            due: crate::deadline::lock_until(self.tick_at, TRANSFER_LEAVE_DELAY),
        });
    }

    fn let_go(&mut self, now: Instant) {
        let mut due = Vec::new();
        self.policy.quitting.retain(|quitting| {
            let is_due = quitting.due <= now;
            if is_due {
                due.push(*quitting);
            }
            !is_due
        });
        for quitting in due {
            let current = self.player_id(quitting.character).filter(|id| {
                self.players
                    .get(*id)
                    .is_some_and(|p| p.admission == quitting.admission)
            });
            if let Some(id) = current {
                self.leave_or_wait(id, LeaveReason::Kicked);
            }
        }
    }
}
