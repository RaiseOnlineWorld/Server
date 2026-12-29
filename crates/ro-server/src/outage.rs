//! A long database outage is bounded (K234 (3), Phase 8 Task 11): after
//! [`OutageConfig::no_login_after_s`] without an answer of the database nobody logs in any more, after
//! [`OutageConfig::move_out_after_s`] every player is moved out, with a notice before each.
//!
//! **Why.** Play goes on in memory while the database is away, and exchanges are refused already
//! (spec 11.4). Everything played meanwhile is lost if the process ends too, so the time it can grow is
//! limited. A player that was moved out loses nothing: its final save waits in the persistence queue and
//! is written when the database is back, and its next entry waits for it (the handover barrier). The
//! process never stops by itself for an outage.
//!
//! **What counts.** [`PersistHandle::publish_stall`]: how long work has waited in the writer without an
//! answer. So a database that is gone, one that hangs and one that is full are alike, and a server
//! where nothing waits is never in an outage. When nobody plays, the logins fail by themselves: they
//! need the database.
//!
//! **What closes.** `/login` and `/select-character` answer as for a World that cannot answer
//! ([`crate::wiring::LoginGateway`]). A zone transfer under way is no login: its player's save waits
//! like every other one.
//!
//! **Travel** (G-P8-29). While the logins are closed, and also as soon as the writer's last attempt
//! failed with the database unreachable ([`PersistHandle::is_degraded`], the state that refuses the
//! exchanges), World refuses every zone transfer and channel change before anything moves, and the
//! player gets [`NOTICE_NO_TRAVEL`] ([`ro_game::world::TravelClosed`]). An issued move would end the old
//! zone with a final save that waits for the database, and the client would wait at "Teleport Wait"
//! meanwhile. World is told by a message on every change (R-ARCH-3), and again after a panic of the rule.
//!
//! The first answer of the database ends all of it: the logins open again, and a player that is still in
//! the game stays.

use std::num::NonZeroU64;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

use futures::FutureExt as _;
use ro_game::gm::{GmCommand, GmContext, execute};
use ro_game::persist::PersistHandle;
use ro_game::world::TravelClosed;
use serde::Deserialize;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior};

use crate::logging::subsystem;

/// How often the stall is read.
const POLL: Duration = Duration::from_secs(1);
/// The last notice comes so long before the players are moved out (guessed).
pub const LAST_CALL: Duration = Duration::from_secs(10);
/// While everybody is out, whoever came in meanwhile (a zone login that was under way) is moved out as
/// often as this.
const MOVE_OUT_AGAIN: Duration = Duration::from_secs(10);
/// Players told to leave at once: each answer takes a tick of its instance.
const LEAVES_AT_ONCE: usize = 256;
/// How long the instance of one player gets to answer.
const LEAVE_ANSWER: Duration = Duration::from_secs(5);

// K300 (1) (2026-12-24): the notices are in Turkish and English. The game tells the server no language of the
// player, so one banner holds both, Turkish first. Drafted by us; the user corrects them later.

/// The notice when the logins close.
pub const NOTICE_NO_LOGINS: &str = concat!(
    "Sunucu şu anda kayıt yapamıyor. Takas ve satın almalar durdu, kimse giriş yapamıyor. / ",
    "The server cannot save at the moment. Trades and purchases are paused and nobody can log in."
);
/// The notice before the players are moved out.
pub const NOTICE_MOVE_OUT: &str = concat!(
    "Sunucu hâlâ kayıt yapamıyor. Hiçbir şey kaybolmasın diye herkes çıkarılıyor. / ",
    "The server still cannot save. Everybody is logged out now so that nothing is lost."
);
/// The banner of a player whose zone or channel change an outage refused (G-P8-29; guessed: our text,
/// no official one is known).
pub const NOTICE_NO_TRAVEL: &str = concat!(
    "Sunucu şu anda kayıt yapamıyor. Bölge ve kanal değişimi şimdilik kapalı. / ",
    "The server cannot save at the moment. Changing zone or channel is closed for now."
);
/// The busy notice of a player whose zone or channel change was issued before the outage began: the move
/// waits at "Teleport Wait" until its final save is written (K387; guessed: our text, no official one is
/// known).
pub const NOTICE_MOVE_WAITS: &str = concat!(
    "Sunucu şu anda kayıt yapamıyor. Geçişin, kayıt yeniden yapılınca tamamlanacak; lütfen bekle. / ",
    "The server cannot save at the moment. Your move completes once saving works again; please wait."
);
/// The notice when saving works again.
pub const NOTICE_REOPENED: &str = concat!(
    "Sunucu yeniden kayıt yapıyor. Her şey açık. / ",
    "The server saves again. Everything is open."
);

/// The `[outage]` section: K234 (3). Seconds without an answer of the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutageConfig {
    /// From then on nobody logs in. Default 60.
    pub no_login_after_s: NonZeroU64,
    /// From then on every player is moved out; above `no_login_after_s`. Default 300.
    pub move_out_after_s: NonZeroU64,
}

const fn seconds(n: u64) -> NonZeroU64 {
    match NonZeroU64::new(n) {
        Some(n) => n,
        None => NonZeroU64::MIN,
    }
}

impl Default for OutageConfig {
    fn default() -> Self {
        Self {
            no_login_after_s: seconds(60),
            move_out_after_s: seconds(300),
        }
    }
}

impl OutageConfig {
    /// Whether the players are moved out after the logins closed.
    pub fn is_ordered(&self) -> bool {
        self.no_login_after_s < self.move_out_after_s
    }
}

/// What an outage has closed so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutagePhase {
    /// Nothing: the database answers, or its silence is short.
    Open,
    /// Nobody logs in.
    LoginsClosed,
    /// Nobody logs in, and every player is moved out.
    MovedOut,
}

/// What the server does next about an outage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    CloseLogins,
    LastCall,
    MoveOut,
    Reopen,
}

/// The rule without its effects: one step at most for each reading of the stall.
#[derive(Debug)]
struct OutageRule {
    no_login: Duration,
    move_out: Duration,
    phase: OutagePhase,
    /// The last notice was sent.
    called: bool,
}

impl OutageRule {
    fn new(cfg: OutageConfig) -> Self {
        Self {
            no_login: Duration::from_secs(cfg.no_login_after_s.get()),
            move_out: Duration::from_secs(cfg.move_out_after_s.get()),
            phase: OutagePhase::Open,
            called: false,
        }
    }

    fn observe(&mut self, stalled: Duration) -> Option<Step> {
        if stalled < self.no_login {
            if self.phase == OutagePhase::Open {
                return None;
            }
            self.phase = OutagePhase::Open;
            self.called = false;
            return Some(Step::Reopen);
        }
        match self.phase {
            OutagePhase::Open => {
                self.phase = OutagePhase::LoginsClosed;
                Some(Step::CloseLogins)
            }
            OutagePhase::LoginsClosed
                if !self.called && stalled >= self.move_out.saturating_sub(LAST_CALL) =>
            {
                self.called = true;
                Some(Step::LastCall)
            }
            OutagePhase::LoginsClosed if stalled >= self.move_out => {
                self.phase = OutagePhase::MovedOut;
                Some(Step::MoveOut)
            }
            OutagePhase::LoginsClosed | OutagePhase::MovedOut => None,
        }
    }
}

/// Whether zone and channel changes are refused (G-P8-29): while the logins are closed, or while the
/// writer's last attempt failed with the database unreachable.
fn travel_closed(phase: OutagePhase, degraded: bool) -> bool {
    phase != OutagePhase::Open || degraded
}

/// Carries the rule out until `stop` resolves (the shutdown makes its own final saves). `phase` is what
/// the login API reads. A panic in it is logged and the rule starts anew: nobody else would notice, and
/// the logins would stay as the panic left them, closed perhaps for good.
pub async fn watch_outage(
    persist: PersistHandle,
    cfg: OutageConfig,
    gm: GmContext,
    phase: watch::Sender<OutagePhase>,
    stop: impl Future<Output = ()>,
) {
    tokio::select! {
        () = stop => {}
        () = keep_going(|| carry_out(persist.clone(), cfg, gm.clone(), &phase)) => {}
    }
}

/// Runs `rule` again whenever it panics.
async fn keep_going<F: Future<Output = ()>>(mut rule: impl FnMut() -> F) {
    while AssertUnwindSafe(rule()).catch_unwind().await.is_err() {
        tracing::error!(
            target: subsystem::DB,
            "the rule for database outages panicked; it starts anew"
        );
        tokio::time::sleep(POLL).await;
    }
}

async fn carry_out(
    persist: PersistHandle,
    cfg: OutageConfig,
    gm: GmContext,
    phase: &watch::Sender<OutagePhase>,
) {
    let mut rule = OutageRule::new(cfg);
    let mut polls = tokio::time::interval(POLL);
    polls.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut moved_out_at = Instant::now();
    // What World was told last; `None` until the first reading, so a rule that starts anew tells
    // World again.
    let mut travel: Option<bool> = None;
    loop {
        polls.tick().await;
        let stalled = persist.publish_stall();
        let stalled_s = stalled.as_secs();
        let step = rule.observe(stalled);
        phase.send_if_modified(|now| {
            let changed = *now != rule.phase;
            *now = rule.phase;
            changed
        });
        let closed = travel_closed(rule.phase, persist.is_degraded());
        if travel != Some(closed) {
            travel = Some(closed);
            tell_travel(&gm, closed).await;
        }
        match step {
            Some(Step::CloseLogins) => {
                tracing::error!(
                    target: subsystem::DB,
                    stalled_s,
                    "no answer of the database: logins are closed"
                );
                notice(&gm, NOTICE_NO_LOGINS).await;
            }
            Some(Step::LastCall) => {
                tracing::error!(
                    target: subsystem::DB,
                    stalled_s,
                    "no answer of the database: every player is moved out shortly"
                );
                notice(&gm, NOTICE_MOVE_OUT).await;
            }
            Some(Step::Reopen) => {
                tracing::info!(
                    target: subsystem::DB,
                    "the database answers again: logins are open"
                );
                notice(&gm, NOTICE_REOPENED).await;
            }
            Some(Step::MoveOut) | None => {}
        }
        let again = rule.phase == OutagePhase::MovedOut && moved_out_at.elapsed() >= MOVE_OUT_AGAIN;
        if step == Some(Step::MoveOut) || again {
            moved_out_at = Instant::now();
            let players = move_out(&gm).await;
            if players > 0 {
                tracing::error!(
                    target: subsystem::DB,
                    stalled_s,
                    players,
                    "no answer of the database: players moved out, their final saves wait"
                );
            }
        }
    }
}

/// Tells World whether a database outage closes travel (G-P8-29).
async fn tell_travel(gm: &GmContext, closed: bool) {
    let closure = closed.then(|| TravelClosed {
        notice: NOTICE_NO_TRAVEL.to_owned(),
        waiting_notice: NOTICE_MOVE_WAITS.to_owned(),
        notices: gm.notices.clone(),
    });
    if let Err(error) = gm.world.close_travel(closure).await {
        tracing::warn!(target: subsystem::DB, %error, closed, "World was not told about travel");
    }
}

/// A banner for every player.
async fn notice(gm: &GmContext, text: &str) {
    let command = GmCommand::Notice {
        text: text.to_owned(),
        global: true,
        scope: None,
        top: true,
    };
    if let Err(error) = execute(gm, command).await {
        tracing::warn!(target: subsystem::DB, %error, "outage notice not sent");
    }
}

/// Every player leaves by the ordinary leave with its final save; returns how many instances took one.
/// World lists a player until its final save has ended, so one that is out already is asked again and
/// its instance answers that it is not there.
async fn move_out(gm: &GmContext) -> usize {
    let players = match gm.world.players().await {
        Ok(players) => players,
        Err(error) => {
            tracing::error!(target: subsystem::DB, %error, "cannot list the players to move out");
            return 0;
        }
    };
    let mut leaves = JoinSet::new();
    let mut left = 0usize;
    for player in players {
        if leaves.len() >= LEAVES_AT_ONCE {
            left = left.saturating_add(took(leaves.join_next().await));
        }
        let gm = gm.clone();
        leaves.spawn(async move {
            let command = GmCommand::Disconnect {
                character: player.character,
            };
            matches!(
                tokio::time::timeout(LEAVE_ANSWER, execute(&gm, command)).await,
                Ok(Ok(_))
            )
        });
    }
    while let Some(leave) = leaves.join_next().await {
        left = left.saturating_add(took(Some(leave)));
    }
    left
}

/// 1 for a leave its instance took.
fn took(leave: Option<Result<bool, tokio::task::JoinError>>) -> usize {
    usize::from(matches!(leave, Some(Ok(true))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The steps of a stall read once a second for `length` seconds, with the second of each.
    fn steps(rule: &mut OutageRule, length: u64) -> Vec<(u64, Step)> {
        (0..=length)
            .filter_map(|s| Some((s, rule.observe(Duration::from_secs(s))?)))
            .collect()
    }

    /// K234 (3): one minute, five minutes.
    #[test]
    fn logins_close_after_one_minute_and_everybody_is_out_after_five() {
        let mut rule = OutageRule::new(OutageConfig::default());
        assert_eq!(
            steps(&mut rule, 3600),
            [
                (60, Step::CloseLogins),
                (290, Step::LastCall),
                (300, Step::MoveOut)
            ]
        );
        assert_eq!(rule.phase, OutagePhase::MovedOut);
        assert_eq!(rule.observe(Duration::ZERO), Some(Step::Reopen));
        assert_eq!(rule.observe(Duration::ZERO), None);
        assert_eq!(rule.phase, OutagePhase::Open);
        // The next outage is one of its own, its last notice included.
        assert_eq!(steps(&mut rule, 300).len(), 3);
    }

    #[test]
    fn a_short_outage_closes_nothing() {
        let mut rule = OutageRule::new(OutageConfig::default());
        assert!(steps(&mut rule, 59).is_empty());
        assert_eq!(rule.observe(Duration::ZERO), None);
    }

    /// An outage that ends before the fifth minute leaves the players in the game.
    #[test]
    fn a_database_that_returns_in_time_moves_nobody_out() {
        let mut rule = OutageRule::new(OutageConfig::default());
        let before = steps(&mut rule, 295);
        assert_eq!(before.last(), Some(&(290, Step::LastCall)));
        assert_eq!(
            rule.observe(Duration::from_secs(1)),
            Some(Step::Reopen),
            "the first answer starts the stall again"
        );
        assert!(steps(&mut rule, 59).is_empty());
    }

    /// Readings that come late take the steps one after the other, none is left out.
    #[test]
    fn a_late_reading_still_warns_first() {
        let mut rule = OutageRule::new(OutageConfig::default());
        let late = Duration::from_secs(1000);
        let taken: Vec<_> = (0..4).map(|_| rule.observe(late)).collect();
        assert_eq!(
            taken,
            [
                Some(Step::CloseLogins),
                Some(Step::LastCall),
                Some(Step::MoveOut),
                None
            ]
        );
    }

    /// Phase 8 Task 11, gap 9: a panic does not leave the logins without their rule.
    #[tokio::test(start_paused = true)]
    async fn a_rule_that_panics_starts_anew() {
        let runs = std::cell::Cell::new(0);
        keep_going(|| {
            runs.set(runs.get() + 1);
            let run = runs.get();
            async move { assert!(run > 2, "the first two runs panic") }
        })
        .await;
        assert_eq!(runs.get(), 3);
    }

    #[test]
    fn the_notices_fit() {
        for text in [
            NOTICE_NO_LOGINS,
            NOTICE_MOVE_OUT,
            NOTICE_REOPENED,
            NOTICE_NO_TRAVEL,
            NOTICE_MOVE_WAITS,
        ] {
            assert!(ro_game::gm::notice_in_bounds(text), "{text}");
            // K300 (1): both languages, Turkish first.
            let (turkish, english) = text.split_once(" / ").unwrap();
            assert!(
                turkish.starts_with("Sunucu ") && english.starts_with("The server "),
                "{text}"
            );
        }
    }

    /// G-P8-29: travel closes with the logins, and already when the writer finds the database gone; it
    /// opens only when both have ended.
    #[test]
    fn travel_closes_with_the_logins_or_a_failed_write() {
        let cases = [
            (OutagePhase::Open, false, false),
            (OutagePhase::Open, true, true),
            (OutagePhase::LoginsClosed, false, true),
            (OutagePhase::LoginsClosed, true, true),
            (OutagePhase::MovedOut, false, true),
            (OutagePhase::MovedOut, true, true),
        ];
        for (phase, degraded, closed) in cases {
            assert_eq!(
                travel_closed(phase, degraded),
                closed,
                "{phase:?} {degraded}"
            );
        }
        // Over a whole outage: closed from the first minute on, open after the first answer.
        let mut rule = OutageRule::new(OutageConfig::default());
        let closed_at: Vec<u64> = (0..=300)
            .filter(|s| {
                rule.observe(Duration::from_secs(*s));
                travel_closed(rule.phase, false)
            })
            .collect();
        assert_eq!(closed_at.first(), Some(&60));
        assert_eq!(closed_at.len(), 241, "60 to 300 s");
        rule.observe(Duration::ZERO);
        assert!(!travel_closed(rule.phase, false));
    }

    #[test]
    fn the_section_takes_defaults_and_refuses_zero() {
        let parsed: OutageConfig = toml::from_str("no_login_after_s = 30").unwrap();
        assert_eq!(parsed.no_login_after_s.get(), 30);
        assert_eq!(parsed.move_out_after_s.get(), 300);
        assert!(parsed.is_ordered());
        for refused in ["no_login_after_s = 0", "move_out_after_s = 0", "bogus = 1"] {
            assert!(
                toml::from_str::<OutageConfig>(refused).is_err(),
                "{refused}"
            );
        }
        let equal: OutageConfig = toml::from_str("move_out_after_s = 60").unwrap();
        assert!(!equal.is_ordered());
    }
}
