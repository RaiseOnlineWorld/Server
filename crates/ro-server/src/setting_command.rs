//! The admin command [`SETTING_COMMAND`] (Phase 8 Task 21, G-P3-57): changes a row of
//! `game.server_settings` that the running server follows. Registered with the GM commands, so only on a
//! loopback admin API (R-SEC-2).
//!
//! | Key | Takes effect |
//! |---|---|
//! | `test_shop_open` | in every instance with its next tick; refused as `true` where `[items] test_shop_open` is off (production, K233 (4)) |
//! | `character_transfer_wait_days` | with the next look at the page or use of a code (K251); 0 to 3650 |
//! | `auto_register` | with the next login: the login API reads the row each time (K21) |
//!
//! Any other key is refused: it is read at the start only, or nothing reads it.

use std::sync::Arc;

use ro_admin::{AdminError, CommandRegistry};
use ro_db::character_export::{MOST_WAIT_DAYS, WAIT_SETTING};
use ro_db::{PgPool, PgServerSettings, parse_bool};
use ro_game::world::WorldHandle;
use serde_json::{Value, json};

use crate::logging::subsystem;

/// `setting <key> <value>`.
pub const SETTING_COMMAND: &str = "setting";

/// The `game.server_settings` key of K55: whether the developer test shop is open.
pub(crate) const TEST_SHOP_OPEN: &str = "test_shop_open";
/// The key of K21: whether a login with an unknown name creates an account.
const AUTO_REGISTER: &str = "auto_register";

/// What a call asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    /// The key.
    pub key: &'static str,
    /// Its new value.
    pub value: SettingValue,
}

/// The value of a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue {
    /// On or off.
    Switch(bool),
    /// A number of days.
    Days(i64),
}

impl SettingValue {
    /// As the row holds it.
    fn stored(self) -> String {
        match self {
            Self::Switch(is_on) => is_on.to_string(),
            Self::Days(days) => days.to_string(),
        }
    }
}

/// Reads the arguments. `test_shop_allowed` is what the configuration says of the test shop.
///
/// # Errors
/// The text for the caller.
pub fn parse_setting(args: &[String], test_shop_allowed: bool) -> Result<Change, String> {
    let [key, value] = args else {
        return Err(format!(
            "usage: {SETTING_COMMAND} <key> <true|false, or a number of days>"
        ));
    };
    if key == WAIT_SETTING {
        let days = value
            .parse()
            .ok()
            .filter(|days| (0..=MOST_WAIT_DAYS).contains(days))
            .ok_or_else(|| format!("`{value}` is no number of days from 0 to {MOST_WAIT_DAYS}"))?;
        return Ok(Change {
            key: WAIT_SETTING,
            value: SettingValue::Days(days),
        });
    }
    let key = [TEST_SHOP_OPEN, AUTO_REGISTER]
        .into_iter()
        .find(|known| *known == key.as_str())
        .ok_or_else(|| {
            format!(
                "`{key}` cannot be changed while the server runs; `{TEST_SHOP_OPEN}`, \
                 `{AUTO_REGISTER}` and `{WAIT_SETTING}` can"
            )
        })?;
    let is_on = parse_bool(value).ok_or_else(|| format!("`{value}` is neither true nor false"))?;
    if key == TEST_SHOP_OPEN && is_on && !test_shop_allowed {
        return Err(
            "the configuration closes the test shop on this server ([items] test_shop_open)"
                .to_owned(),
        );
    }
    Ok(Change {
        key,
        value: SettingValue::Switch(is_on),
    })
}

/// Writes the row, then tells the instances. When World is gone the row stands and the next start reads it.
async fn change(
    settings: &PgServerSettings,
    world: &WorldHandle,
    change: Change,
) -> Result<Value, String> {
    let Change { key, value } = change;
    let stored = value.stored();
    let before = settings
        .set(key, &stored)
        .await
        .map_err(|e| format!("the database refused it: {e}"))?
        .ok_or_else(|| format!("the database has no setting `{key}`"))?;
    let instances = if let (TEST_SHOP_OPEN, SettingValue::Switch(is_on)) = (key, value) {
        let told = world.set_test_shop(is_on).await;
        Some(told.map_err(|e| format!("stored, but the instances were not told: {e}"))?)
    } else {
        None
    };
    tracing::warn!(
        target: subsystem::ADMIN,
        command = SETTING_COMMAND,
        setting = key,
        value = stored,
        "server setting changed"
    );
    Ok(json!({ "key": key, "value": stored, "before": before, "instances": instances }))
}

/// Registers [`SETTING_COMMAND`].
///
/// # Errors
/// The name is registered already.
pub fn register_setting(
    registry: &mut CommandRegistry,
    pool: &PgPool,
    world: &WorldHandle,
    test_shop_allowed: bool,
) -> Result<(), AdminError> {
    let settings = PgServerSettings::new(pool.clone());
    let world = world.clone();
    registry.register(
        SETTING_COMMAND,
        Arc::new(move |args: Vec<String>| {
            let (settings, world) = (settings.clone(), world.clone());
            Box::pin(async move {
                let wanted = parse_setting(&args, test_shop_allowed)?;
                change(&settings, &world, wanted).await
            })
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], allowed: bool) -> Result<Change, String> {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        parse_setting(&args, allowed)
    }

    #[test]
    fn only_a_setting_the_running_server_follows_is_changed() {
        let shop = |is_on| {
            Ok(Change {
                key: TEST_SHOP_OPEN,
                value: SettingValue::Switch(is_on),
            })
        };
        assert_eq!(parse(&["test_shop_open", "off"], true), shop(false));
        assert_eq!(parse(&["test_shop_open", "true"], true), shop(true));
        assert_eq!(parse(&["test_shop_open", "false"], false), shop(false));
        let register = Change {
            key: AUTO_REGISTER,
            value: SettingValue::Switch(false),
        };
        assert_eq!(parse(&["auto_register", "0"], false), Ok(register));
        let wait = |days| {
            Ok(Change {
                key: WAIT_SETTING,
                value: SettingValue::Days(days),
            })
        };
        assert_eq!(
            parse(&["character_transfer_wait_days", "7"], false),
            wait(7)
        );
        assert_eq!(
            parse(&["character_transfer_wait_days", "0"], false),
            wait(0)
        );
        // K233 (4): nobody opens it on the live server.
        assert!(parse(&["test_shop_open", "true"], false).is_err());
        for wrong in [
            &["event_time_zone", "true"][..],
            &["test_shop_open", "maybe"],
            &["character_transfer_wait_days", "-1"],
            &["character_transfer_wait_days", "3651"],
            &["character_transfer_wait_days", "true"],
            &["test_shop_open"],
            &["test_shop_open", "true", "now"],
            &[],
        ] {
            assert!(parse(wrong, true).is_err(), "{wrong:?}");
        }
    }
}
