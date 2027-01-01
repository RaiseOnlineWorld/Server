//! The captcha (Phase 8 Task 20; `docs/phase-8/guessed-values.md`). The client makes the four digits itself,
//! checks them itself and then tells the server only which kind it solved. The server never sees question or
//! answer, so a changed client can say "solved" at any time.
//!
//! What follows from that: a captcha is a **signal beside the server's own checks, never the only one**. A GM
//! starts one; the server starts the upgrade captcha itself, every so many upgrades (K324,
//! [`crate::upgrade::tally`]); the client opens the macro-report captcha itself once the server has passed on
//! the reports of enough players ([`REPORTERS_FOR_CAPTCHA`], [`ReportedBy`]); the server starts the check of
//! the keys after a stretch of play ([`RANDOM_EVERY`]; K363, P9-450). A solved one lifts what it stopped and nothing else: no violation, no mark. It counts only while a
//! captcha of its kind is open for this player, and not sooner than somebody can type.
//!
//! **An unsolved one is a detected macro** (K363, the client's own lines: "Macro has been detected. Item
//! upgrade disabled." and the Z shortcut blocked): the client is told `ClientZblock`, and the player's
//! upgrades are refused for the rest of its stay (how long the official block lasts is guessed). No item and
//! no gold is taken, and the player stays.
//!
//! **When the server's own macro captcha does not come** ([`server_may_ask`], P9-450): while the player
//! fishes, crafts or stands behind its stall (patch notes 1.3.0, "Captcha will not come if you are in
//! fishing, crafting or merchant mode."), and nowhere on the Death Valley map (patch notes 6.0.0, "Captcha
//! sending has been disabled on the Death Valley Map."; "Only authorized GMs will be able to operate on this
//! map", so a GM's captcha still comes there). The upgrade captcha is not a macro captcha and is not held
//! back.

use ro_protocol::enums::ECaptchaType;
use ro_util::ZoneId;
use std::time::{Duration, Instant};

/// How long the server waits for the answer: 60 s (official guide F 17072, 2023-03-04, English copy F 17291:
/// "60 seconds to answer"; it was a guessed 120 s before Phase 11). The client closes its window after 80 to
/// 95 s.
pub const DEADLINE: Duration = Duration::from_secs(60);

/// The gathered materials after which the server asks for the gathering captcha
/// (`ECaptchaType::PossesNativeObjects`): official guide F 17072 (2023-03-04), "after 50 gathered materials".
/// A turn that gave an item counts as one material (its pieces are not counted: `guessed`). The instance
/// counts them ([`crate::gathering::rules::GatherMemory::gathered_since_captcha`]); none comes while the
/// assistant plays (patch notes 3.0.1).
pub const GATHERED_FOR_CAPTCHA: u32 = 50;

/// How long the player has for the macro-report captcha (`ECaptchaType::MacroReporting`). Official: closed
/// beta 1.6 patch notes, "if he does not complete this verification within 40 seconds" (P9-450).
pub const MACRO_REPORT_DEADLINE: Duration = Duration::from_secs(40);

/// How long the server waits for the answer to a captcha of `kind`: [`MACRO_REPORT_DEADLINE`] for the
/// macro-report one, [`DEADLINE`] for the others.
pub const fn deadline(kind: ECaptchaType) -> Duration {
    match kind {
        ECaptchaType::MacroReporting => MACRO_REPORT_DEADLINE,
        _ => DEADLINE,
    }
}

/// The time the client is told (`TerminationInterval`; it reads it nowhere). The unit is guessed: seconds.
pub const TOLD_INTERVAL_S: i32 = 90;

/// Nobody reads and types four digits faster. Guessed.
pub const FASTEST_ANSWER: Duration = Duration::from_secs(2);

/// The different players whose reports open the macro-report captcha (`ECaptchaType::MacroReporting`, K363,
/// P9-450). The client counts them itself: `ClientReceiveMacroReporting` adds the reporter to its list
/// (`MMOInstance.PlayersThatReportedMe`) and opens the captcha of kind 2 once the list holds this many, at
/// once for a GM's report (the `MMOPlayerController_C` event graph, `Select(IsGMReporter ? 0 : 5)`;
/// `docs/phase-9/re-matrix86-mmoplayercontroller.md` #18). Read from the client, not guessed; the official closed
/// beta 1.6 patch notes name the same five ("from 5 different users in a row").
pub const REPORTERS_FOR_CAPTCHA: usize = 5;

/// The client's list of the players who reported it, as the server told them
/// (`ClientReceiveMacroReporting(ReporterId, IsGMReporter)`): the server keeps the same list for each player
/// of the instance, so it knows when the client opens its macro-report captcha by itself. The client keeps its
/// list for the whole game session; the server's starts again at each entry into an instance (guessed: a
/// report told before the entry is not counted here).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportedBy(Vec<i32>);

impl ReportedBy {
    /// The client is told of a report by `reporter` (a GM's report when `by_gm`): whether its captcha opens
    /// now. As the client's event graph: a reporter already on the list changes nothing unless a GM reports;
    /// a new one joins the list; the captcha opens when the list holds [`REPORTERS_FOR_CAPTCHA`] reporters,
    /// or at once for a GM.
    pub fn told(&mut self, reporter: i32, by_gm: bool) -> bool {
        let known = self.0.contains(&reporter);
        if known && !by_gm {
            return false;
        }
        if !known {
            self.0.push(reporter);
        }
        let needed = if by_gm { 0 } else { REPORTERS_FOR_CAPTCHA };
        self.0.len() >= needed
    }

    /// The reporters on the list.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether nobody is on the list.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The map where the server opens no macro captcha of its own (patch notes 6.0.0): Death Valley.
pub const NO_CAPTCHA_ZONE: ZoneId = crate::helper::rules::DEATH_VALLEY;

/// What a player may be doing that holds the server's own macro captcha back (patch notes 1.3.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occupation {
    /// It fishes.
    Fishing,
    /// A craft of its runs.
    Crafting,
    /// It stands behind its stall.
    Merchant,
}

/// Whether the server may open its own macro captcha (the macro-report one, the check of the keys) for a
/// player in `zone` who is doing `occupation` (P9-450; module documentation).
pub fn server_may_ask(zone: ZoneId, occupation: Option<Occupation>) -> bool {
    zone != NO_CAPTCHA_ZONE && occupation.is_none()
}

/// The play after which the server asks for the check of the keys (`ECaptchaType::KeyPressDetection`,
/// `OnClientRandomMacroCaptcha`, K363, P9-450), counted from the entry and from the last check. Guessed. The
/// server wiring switches it on; without it no instance asks.
pub const RANDOM_EVERY: Duration = Duration::from_secs(2 * 3_600);

/// Whether the check of the keys is due at `now` for a player entered or last checked at `since`.
pub fn random_due(since: Instant, now: Instant, every: Duration) -> bool {
    now.saturating_duration_since(since) >= every
}

/// The kinds a captcha can have (1 to 5; 0 and 6 only bound the client's list).
pub fn kind(raw: u8) -> Option<ECaptchaType> {
    ECaptchaType::try_from(raw)
        .ok()
        .filter(|kind| !matches!(kind, ECaptchaType::None | ECaptchaType::MaxCaptchaDataType))
}

/// A captcha that waits for its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenCaptcha {
    /// Its kind.
    pub kind: ECaptchaType,
    /// When the client was told.
    pub opened_at: Instant,
}

/// What an answer of the client is worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// It closes the captcha.
    Solved,
    /// It changes nothing, for this reason.
    Nothing(&'static str),
}

impl OpenCaptcha {
    /// Whether the time is over at `now` ([`deadline`] of its kind).
    pub fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.opened_at) >= deadline(self.kind)
    }
}

/// Judges the answer `kind` at `now` to the captcha `open`.
pub fn judge(open: Option<&OpenCaptcha>, kind: ECaptchaType, now: Instant) -> Answer {
    let Some(open) = open else {
        return Answer::Nothing("captcha answered, none is open");
    };
    if open.kind != kind {
        return Answer::Nothing("captcha of another kind answered");
    }
    if open.is_over(now) {
        return Answer::Nothing("captcha answered too late");
    }
    if now.saturating_duration_since(open.opened_at) < FASTEST_ANSWER {
        return Answer::Nothing("captcha answered faster than anybody types");
    }
    Answer::Solved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_answer_in_time_solves_a_captcha() {
        let opened_at = Instant::now();
        let open = OpenCaptcha {
            kind: ECaptchaType::UpgradeCount,
            opened_at,
        };
        let at = |ms| opened_at + Duration::from_millis(ms);
        let answer = |kind, ms| judge(Some(&open), kind, at(ms)) == Answer::Solved;
        assert!(answer(ECaptchaType::UpgradeCount, 2_000));
        // F 17072: 60 seconds to answer.
        assert!(answer(ECaptchaType::UpgradeCount, 59_999));
        assert!(!answer(ECaptchaType::UpgradeCount, 1_999));
        assert!(!answer(ECaptchaType::UpgradeCount, 60_000));
        assert!(!answer(ECaptchaType::MacroReporting, 5_000));
        let unasked = judge(None, ECaptchaType::UpgradeCount, at(5_000));
        assert_ne!(unasked, Answer::Solved);
    }

    /// P9-450 (closed beta 1.6): the macro-report captcha gives 40 s, the others their 60 s (F 17072).
    #[test]
    fn the_macro_report_captcha_gives_forty_seconds() {
        let opened_at = Instant::now();
        let at = |s| opened_at + Duration::from_secs(s);
        let reported = OpenCaptcha {
            kind: ECaptchaType::MacroReporting,
            opened_at,
        };
        assert_eq!(MACRO_REPORT_DEADLINE, Duration::from_secs(40));
        assert_eq!(
            judge(Some(&reported), ECaptchaType::MacroReporting, at(39)),
            Answer::Solved
        );
        assert!(reported.is_over(at(40)));
        assert_ne!(
            judge(Some(&reported), ECaptchaType::MacroReporting, at(40)),
            Answer::Solved
        );
        for kind in [
            ECaptchaType::UpgradeCount,
            ECaptchaType::KeyPressDetection,
            ECaptchaType::PossesNativeObjects,
        ] {
            let other = OpenCaptcha { kind, opened_at };
            assert!(!other.is_over(at(59)), "{kind:?}");
            assert!(other.is_over(at(60)), "{kind:?}");
        }
    }

    /// P9-450: five different reporters (closed beta 1.6); no macro captcha of the server while the player
    /// fishes, crafts or keeps its stall (1.3.0), nor anywhere in Death Valley (6.0.0).
    #[test]
    fn the_servers_macro_captcha_waits_for_a_free_player_outside_death_valley() {
        assert_eq!(REPORTERS_FOR_CAPTCHA, 5);
        let dorion = ZoneId(7000);
        assert_eq!(NO_CAPTCHA_ZONE, ZoneId(6000));
        assert!(server_may_ask(dorion, None), "vacuum guard");
        for occupation in [
            Occupation::Fishing,
            Occupation::Crafting,
            Occupation::Merchant,
        ] {
            assert!(!server_may_ask(dorion, Some(occupation)), "{occupation:?}");
            assert!(
                !server_may_ask(NO_CAPTCHA_ZONE, Some(occupation)),
                "{occupation:?}"
            );
        }
        assert!(!server_may_ask(NO_CAPTCHA_ZONE, None));
    }

    #[test]
    fn the_check_of_the_keys_comes_after_its_stretch_of_play() {
        let since = Instant::now();
        let at = |s| since + Duration::from_secs(s);
        assert!(!random_due(since, at(7_199), RANDOM_EVERY));
        assert!(random_due(since, at(7_200), RANDOM_EVERY));
    }

    /// The client's rule of `ClientReceiveMacroReporting` (P9-450): five different reporters open the
    /// macro-report captcha, a reporter told twice counts once, every new one after the fifth opens it again,
    /// and a GM's report opens it at once, also for a reporter already on the list.
    // covers: rpc:MMOPlayerController_C.ClientReceiveMacroReporting
    #[test]
    fn five_different_reporters_or_one_gm_open_the_macro_report_captcha() {
        let mut list = ReportedBy::default();
        assert!(list.is_empty(), "vacuum guard");
        let opened: Vec<bool> = [11, 12, 12, 13, 14]
            .into_iter()
            .map(|reporter| list.told(reporter, false))
            .collect();
        assert_eq!(opened, [false, false, false, false, false]);
        assert_eq!(list.len(), 4, "a reporter told twice counts once");
        assert!(list.told(15, false), "the fifth reporter");
        assert!(!list.told(15, false), "told again: nothing");
        assert!(list.told(16, false), "a sixth one opens it again");
        assert_eq!(list.len(), REPORTERS_FOR_CAPTCHA + 1);

        let mut gm = ReportedBy::default();
        assert!(gm.told(900, true), "a GM's report opens it at once");
        assert!(gm.told(900, true), "and again for the same GM");
        assert!(!gm.told(900, false), "the same number as a player's report");
        assert_eq!(gm.len(), 1);
    }

    #[test]
    fn the_bounds_of_the_list_are_no_kinds() {
        let kinds: Vec<u8> = (0..=255).filter(|raw| kind(*raw).is_some()).collect();
        assert_eq!(kinds, [1, 2, 3, 4, 5]);
    }
}
