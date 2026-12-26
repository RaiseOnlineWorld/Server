//! The permit of a load run (Phase 8 Task 30, K228 (5)): the server's side of the synthetic load client.
//!
//! The load client is kept outside the public repository and connects only to our own server. Before a run it
//! asks the admin API for a permit and runs only with one, so a server that is not meant to be loaded is never
//! loaded by it.
//!
//! - **The switch.** Only a server started with `load_test = true` gives a permit; the config loader refuses
//!   that key in production ([`crate::config::Config::validate`]).
//! - **The admin token.** Only an admin API with a token gives one. The client runs on a second machine of the
//!   private network and reaches the admin API by the token; the admin API asks a loopback peer for none, so
//!   without a token anybody on the server's machine could start a run.
//! - **It ends with the run.** One run at a time. A permit ends at `load_permit_end`, when the run's minutes
//!   and [`RUN_GRACE`] are over, or at the restart (it lives in memory only). `load_permit_check` tells the
//!   client whether its permit still holds, so a restarted server stops the run.
//! - The permit is a random text of [`PERMIT_BYTES`] bytes from the operating system's generator; it is never
//!   logged.
//!
//! | Route | Arguments | Answer |
//! |---|---|---|
//! | `POST /cmd/load_permit` | `<minutes>` | `{"permit": "<hex>", "ends_at_unix_s": n}` |
//! | `POST /cmd/load_permit_check` | `<permit>` | `{"valid": bool, "ends_at_unix_s": n or null}` |
//! | `POST /cmd/load_permit_end` | `<permit>` | `{"ended": bool}` |
//!
//! The commands are registered on every server: one that may not be loaded answers with the reason.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rand::CryptoRng;
use ro_admin::{AdminError, CommandHandler, CommandRegistry};
use ro_util::Clock;
use serde_json::{Value, json};

use crate::logging::subsystem;

/// Asks for a permit.
pub const PERMIT_COMMAND: &str = "load_permit";
/// Asks whether a permit still holds.
pub const CHECK_COMMAND: &str = "load_permit_check";
/// Ends a permit with its run.
pub const END_COMMAND: &str = "load_permit_end";

/// The longest run a permit is given for: a day, the soak run of the client's protocol (guessed).
pub const MAX_RUN_MINUTES: u32 = 24 * 60;
/// How long a permit outlasts its run's minutes: the ramp, the last players' way out and the report
/// (guessed).
pub const RUN_GRACE: Duration = Duration::from_secs(10 * 60);
/// The length of a permit, bytes (32 hexadecimal characters).
pub const PERMIT_BYTES: usize = 16;

const SECONDS_PER_MINUTE: u64 = 60;
const MILLIS_PER_SECOND: i64 = 1000;

/// What the boot decided about load runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadSwitch {
    /// The server was started with `load_test = true`.
    pub load_test: bool,
    /// The admin API has a token.
    pub admin_token: bool,
}

/// Why no permit was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PermitRefusal {
    /// The server was not started with the switch.
    #[error("this server was not started with load_test = true: it gives no load run a permit")]
    SwitchOff,
    /// The admin API has no token.
    #[error("the admin API has no token (RO_ADMIN_TOKEN): a load run needs it")]
    NoAdminToken,
    /// A run holds a permit already.
    #[error("a load run holds a permit until {0} (Unix seconds); one run at a time")]
    Running(i64),
    /// The run's length is 0 or too long.
    #[error("a run lasts 1 to {} minutes", MAX_RUN_MINUTES)]
    Minutes,
}

/// A permit given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Granted {
    /// The permit: what the client names in its check and its end.
    pub permit: String,
    /// When it ends at the latest, Unix seconds.
    pub ends_at_unix_s: i64,
}

/// The permit that holds.
struct Permit {
    text: String,
    ends_at: Instant,
    ends_at_unix_s: i64,
}

/// The permits of this server's load runs: at most one at a time, in memory only.
pub struct LoadPermits {
    switch: LoadSwitch,
    clock: Arc<dyn Clock>,
    rng: Mutex<Box<dyn CryptoRng + Send>>,
    permit: Mutex<Option<Permit>>,
}

impl std::fmt::Debug for LoadPermits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The permit never appears in Debug output.
        f.debug_struct("LoadPermits")
            .field("switch", &self.switch)
            .finish_non_exhaustive()
    }
}

impl LoadPermits {
    /// The permits of a server started with `switch`, timed by `clock`, drawn from `rng`.
    pub fn new(switch: LoadSwitch, clock: Arc<dyn Clock>, rng: Box<dyn CryptoRng + Send>) -> Self {
        Self {
            switch,
            clock,
            rng: Mutex::new(rng),
            permit: Mutex::new(None),
        }
    }

    /// A permit for a run of `minutes`.
    ///
    /// # Errors
    /// [`PermitRefusal`]; nothing changed.
    pub fn grant(&self, minutes: u32) -> Result<Granted, PermitRefusal> {
        if !self.switch.load_test {
            return Err(PermitRefusal::SwitchOff);
        }
        if !self.switch.admin_token {
            return Err(PermitRefusal::NoAdminToken);
        }
        if !(1..=MAX_RUN_MINUTES).contains(&minutes) {
            return Err(PermitRefusal::Minutes);
        }
        let now = self.clock.now();
        let mut held = self.held(now);
        if let Some(running) = held.as_ref() {
            return Err(PermitRefusal::Running(running.ends_at_unix_s));
        }
        let lasts = Duration::from_secs(u64::from(minutes).saturating_mul(SECONDS_PER_MINUTE))
            .saturating_add(RUN_GRACE);
        let ends_at = now.checked_add(lasts).ok_or(PermitRefusal::Minutes)?;
        let lasts_s = i64::try_from(lasts.as_secs()).map_err(|_| PermitRefusal::Minutes)?;
        let ends_at_unix_s = (self.clock.unix_millis() / MILLIS_PER_SECOND).saturating_add(lasts_s);
        let text = self.draw();
        *held = Some(Permit {
            text: text.clone(),
            ends_at,
            ends_at_unix_s,
        });
        tracing::info!(
            target: subsystem::ADMIN,
            minutes,
            ends_at_unix_s,
            "a load run was given a permit"
        );
        Ok(Granted {
            permit: text,
            ends_at_unix_s,
        })
    }

    /// When `permit` ends, Unix seconds, if it still holds.
    pub fn holds(&self, permit: &str) -> Option<i64> {
        let held = self.held(self.clock.now());
        held.as_ref()
            .filter(|held| same(&held.text, permit))
            .map(|held| held.ends_at_unix_s)
    }

    /// Ends `permit` with its run; whether it held.
    pub fn end(&self, permit: &str) -> bool {
        let mut held = self.held(self.clock.now());
        let ends = held.as_ref().is_some_and(|held| same(&held.text, permit));
        if ends {
            *held = None;
            tracing::info!(target: subsystem::ADMIN, "a load run ended its permit");
        }
        ends
    }

    /// The permit, without one whose time is over at `now`.
    fn held(&self, now: Instant) -> MutexGuard<'_, Option<Permit>> {
        let mut held = self.permit.lock().unwrap_or_else(PoisonError::into_inner);
        if held.as_ref().is_some_and(|permit| permit.ends_at <= now) {
            *held = None;
            tracing::info!(target: subsystem::ADMIN, "a load run's permit ran out");
        }
        held
    }

    fn draw(&self) -> String {
        let mut bytes = [0_u8; PERMIT_BYTES];
        self.rng
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fill_bytes(&mut bytes);
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Whether two permits are equal, compared in constant time for equal lengths.
fn same(held: &str, given: &str) -> bool {
    held.len() == given.len()
        && held
            .bytes()
            .zip(given.bytes())
            .fold(0_u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// The handler of `name` ([`PERMIT_COMMAND`], [`CHECK_COMMAND`] or [`END_COMMAND`]) over `permits`;
/// `None` for another name.
pub fn handler(name: &str, permits: &Arc<LoadPermits>) -> Option<CommandHandler> {
    let permits = Arc::clone(permits);
    let handler: CommandHandler = match name {
        PERMIT_COMMAND => Arc::new(move |args: Vec<String>| {
            let answer = grant(&permits, &args);
            Box::pin(async move { answer })
        }),
        CHECK_COMMAND => Arc::new(move |args: Vec<String>| {
            let answer = one_permit(CHECK_COMMAND, &args).map(|permit| {
                let ends = permits.holds(permit);
                json!({ "valid": ends.is_some(), "ends_at_unix_s": ends })
            });
            Box::pin(async move { answer })
        }),
        END_COMMAND => Arc::new(move |args: Vec<String>| {
            let answer = one_permit(END_COMMAND, &args)
                .map(|permit| json!({ "ended": permits.end(permit) }));
            Box::pin(async move { answer })
        }),
        _ => return None,
    };
    Some(handler)
}

fn grant(permits: &LoadPermits, args: &[String]) -> Result<Value, String> {
    let [minutes] = args else {
        return Err(format!("usage: {PERMIT_COMMAND} <minutes>"));
    };
    let minutes = minutes
        .parse::<u32>()
        .map_err(|_| format!("`{minutes}` is not a number of minutes"))?;
    let granted = permits.grant(minutes).map_err(|refusal| {
        tracing::warn!(target: subsystem::ADMIN, %refusal, "a load run was refused a permit");
        refusal.to_string()
    })?;
    Ok(json!({
        "permit": granted.permit,
        "ends_at_unix_s": granted.ends_at_unix_s,
    }))
}

fn one_permit<'a>(command: &str, args: &'a [String]) -> Result<&'a str, String> {
    match args {
        [permit] => Ok(permit.as_str()),
        _ => Err(format!("usage: {command} <permit>")),
    }
}

/// Registers the three commands over `permits`.
///
/// # Errors
/// A name that is already registered.
pub fn register_load_permit(
    registry: &mut CommandRegistry,
    permits: &Arc<LoadPermits>,
) -> Result<(), AdminError> {
    for name in [PERMIT_COMMAND, CHECK_COMMAND, END_COMMAND] {
        if let Some(handler) = handler(name, permits) {
            registry.register(name, handler)?;
        }
    }
    Ok(())
}
