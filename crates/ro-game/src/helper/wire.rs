//! The helper records the player writes (R-PROTO-6): `ClinetGetStatus`, s2c 0x83 and
//! `ChangePlayerHelper`. The captured ones are written again byte for byte
//! (`tests/helper_golden.rs`).
//!
//! `ClinetGetStatus` names the mode of a running helper, else `StopMode`. The client's
//! `StartHelperClinet` is an empty stub, so a start is answered with s2c 0x83 (4 of 4 captured).

use ro_protocol::enums::FmmoPlayerHelperStartMode as Mode;
use ro_protocol::facts;
use ro_protocol::rpcs::character_helper_component_c::ClinetGetStatusParams;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::MmoPlayerHelperDb;
use ro_protocol::tcp::PlayerHelperStartResult;
use ro_protocol::text::AnsiString;
use ro_protocol::ue::DateTime;

use super::HelperTime;
use crate::progression::PawnTarget;

/// How far the server's local time is ahead of UTC, in milliseconds.
const UTC_OFFSET_MS: i64 = facts::UDP_HELPER_SERVER_UTC_OFFSET_S * 1000;
const SECONDS_PER_MINUTE: u32 = 60;
/// The text of an `FDateTime` of 0 ticks: the helper never ran (captured).
const NEVER: &str = "0001.01.01-00.00.00";

/// A helper RPC queued on a player's UDP session in apply.
#[derive(Debug, Clone, PartialEq)]
pub enum HelperCall {
    /// `ClinetGetStatus` on the controller's `CharacterHelperComponent`.
    Status(Box<ClinetGetStatusParams>),
    /// `ChangePlayerHelper` on the own or an observed pawn.
    Flag(PawnTarget, pawn::ChangePlayerHelperParams),
}

impl HelperCall {
    /// The RPC's name, for logs.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Status(_) => ClinetGetStatusParams::NAME,
            Self::Flag(..) => pawn::ChangePlayerHelperParams::NAME,
        }
    }

    /// `ChangePlayerHelper(IsStartHelper)` on the pawn `on`.
    pub const fn flag(on: PawnTarget, running: bool) -> Self {
        Self::Flag(
            on,
            pawn::ChangePlayerHelperParams {
                is_start_helper: running,
            },
        )
    }
}

fn wire(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Minutes as the windows show them: a begun minute counts (117 for 6,995 seconds, captured).
fn minutes(seconds: u32) -> i32 {
    wire(seconds.div_ceil(SECONDS_PER_MINUTE))
}

impl HelperTime {
    /// Every minute the player can still use ("Total Minutes").
    pub fn total_minutes(&self) -> i32 {
        minutes(self.free_left_s)
            .saturating_add(minutes(self.magic_puppet.left_s()))
            .saturating_add(minutes(self.power_up.left_s()))
    }

    /// The period's start in the server's local time, Unix-style milliseconds.
    fn local_start_ms(&self) -> Option<i64> {
        self.period_start_ms
            .map(|start| start.saturating_add(UTC_OFFSET_MS))
    }

    /// `FreeBegin` and `PremiumBegin` as ticks; 0 when the helper never ran.
    fn begin_ticks(&self) -> i64 {
        self.local_start_ms().map_or(0, |start| {
            start
                .saturating_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)
                .saturating_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
        })
    }

    /// The same as `FDateTime::ToString` writes it.
    fn begin_text(&self) -> String {
        self.local_start_ms()
            .and_then(|start| jiff::Timestamp::from_millisecond(start).ok())
            .map_or_else(
                || NEVER.to_owned(),
                |at| at.strftime("%Y.%m.%d-%H.%M.%S").to_string(),
            )
    }

    /// `MMOPlayerHelperDb`.
    fn record(&self) -> MmoPlayerHelperDb {
        let begin = DateTime {
            ticks: self.begin_ticks(),
        };
        MmoPlayerHelperDb {
            free_begin: begin,
            premium_begin: begin,
            helper_total_minutes: minutes(self.magic_puppet.left_s()),
            helper_power_total_minutes: minutes(self.power_up.left_s()),
            helper_free_current_minutes: minutes(self.free_left_s),
            helper_premium_current_minutes: self.total_minutes(),
            helper_premium_power_current_minutes: minutes(self.power_up_day_left_s),
            helper_free_limit: 0,
            helper_premium_limit: minutes(self.magic_puppet_day_left_s),
            helper_premium_power_limit: 0,
            helper_total_daily_minutes: wire(self.used_today_s),
            is_update: false,
            is_active: false,
        }
    }

    /// `ClinetGetStatus(Mode, Detay)`; `running` is the mode of a helper that runs.
    pub fn status(&self, running: Option<Mode>) -> ClinetGetStatusParams {
        ClinetGetStatusParams {
            mode: Some(running.unwrap_or(Mode::StopMode)),
            detay: Some(self.record()),
        }
    }

    /// s2c 0x83: the helper runs in the mode `running`, or not (`None`), and why (empty: the client's
    /// own text).
    pub fn start_result(&self, running: Option<Mode>, text: &str) -> PlayerHelperStartResult {
        let record = self.record();
        let begin = self.begin_text();
        PlayerHelperStartResult {
            new_is_start: running.is_some(),
            error_message: ascii(text),
            mode: running.unwrap_or(Mode::StopMode),
            free_begin: ascii(&begin),
            premium_begin: ascii(&begin),
            helper_free_current_minutes: record.helper_free_current_minutes,
            helper_free_limit: record.helper_free_limit,
            helper_power_total_minutes: record.helper_power_total_minutes,
            helper_premium_current_minutes: record.helper_premium_current_minutes,
            helper_premium_limit: record.helper_premium_limit,
            helper_premium_power_current_minutes: record.helper_premium_power_current_minutes,
            helper_premium_power_limit: record.helper_premium_power_limit,
            helper_total_daily_minutes: record.helper_total_daily_minutes,
            helper_total_minutes: record.helper_total_minutes,
            is_active: record.is_active,
            is_update: record.is_update,
        }
    }
}

/// One of our own texts, all ASCII, as the record's `ANSICHAR` string.
fn ascii(text: &str) -> AnsiString {
    debug_assert!(text.is_ascii());
    AnsiString::from_bytes(text.as_bytes().to_vec())
}
