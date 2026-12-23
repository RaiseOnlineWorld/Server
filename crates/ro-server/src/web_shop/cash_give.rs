//! The admin command `cash_give <character> <amount>` (K203).

use std::num::NonZeroI64;
use std::sync::Arc;

use ro_admin::CommandHandler;
use ro_db::{CashShopError, DbError, PgCashShop, ReasonCode};
use ro_game::item::Counterpart;
use ro_protocol::enums::EGoldLossType;
use ro_util::{CharacterId, Clock};
use serde_json::{Value, json};

use crate::admin_commands::{AuditLine, CommandFailure};

/// `cash_give <character> <amount>`: the parsed character and amount.
///
/// # Errors
/// The usage text.
pub fn parse_cash_give(args: &[String]) -> Result<(CharacterId, NonZeroI64), String> {
    const USAGE: &str = "usage: cash_give <character> <amount> (amount not 0; negative takes)";
    let [character, amount] = args else {
        return Err(USAGE.to_owned());
    };
    let character = character.parse::<i64>().map_err(|_| USAGE.to_owned())?;
    let amount = amount
        .parse::<i64>()
        .ok()
        .and_then(NonZeroI64::new)
        .ok_or_else(|| USAGE.to_owned())?;
    Ok((CharacterId(character), amount))
}

/// The handler of `cash_give <character> <amount>` with its audit line: the Cash of the
/// character's account changes by the amount, never below 0, with its economy row
/// (`EGoldLossType::GMProcess`, counterpart GM). The character need not be in the game: Cash is not
/// kept in memory.
pub fn cash_give_handler(shop: Arc<PgCashShop>, clock: Arc<dyn Clock>) -> CommandHandler {
    Arc::new(move |args| {
        let shop = Arc::clone(&shop);
        let clock = Arc::clone(&clock);
        Box::pin(async move {
            let audit = AuditLine::new("cash_give", &args);
            audit.settle(cash_give(&shop, clock.as_ref(), &args).await)
        })
    })
}

async fn cash_give(
    shop: &PgCashShop,
    clock: &dyn Clock,
    args: &[String],
) -> Result<Value, CommandFailure> {
    let (character, amount) = parse_cash_give(args)?;
    let reason = ReasonCode::new(u16::from(u8::from(EGoldLossType::GmProcess)))
        .ok_or_else(|| "no reason code".to_owned())?;
    let counterpart = Counterpart::Gm
        .log()
        .ok_or_else(|| "no counterpart".to_owned())?;
    let at = jiff::Timestamp::from_millisecond(clock.unix_millis())
        .map_err(|_| "the clock is out of range".to_owned())?;
    match shop
        .give_cash(character, amount, reason, counterpart, at)
        .await
    {
        Ok((account, balance)) => Ok(json!({
            "account_id": account.0,
            "character_id": character.0,
            "cash": balance,
        })),
        Err(error) => Err(refusal(character, &error)),
    }
}

/// The failure of a `cash_give` with the operator's text.
fn refusal(character: CharacterId, error: &CashShopError) -> CommandFailure {
    CommandFailure::Refused(match error {
        CashShopError::NotEnoughCash => "the account's Cash would fall below 0".to_owned(),
        CashShopError::NoCharacter => format!("no character {}", character.0),
        CashShopError::Db(DbError::CommitUnknown(error)) => {
            return CommandFailure::NotConfirmed(format!(
                "not confirmed: the Cash may have been given; check the balance of the character's account before you repeat the command ({error})"
            ));
        }
        error => format!("the database refused it, nothing was given: {error}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Area review M-4: a commit nobody confirmed is no refusal: a repeated command would give the
    /// Cash twice.
    #[test]
    fn an_unknown_outcome_tells_the_operator_to_check_the_balance_first() {
        let broken = || sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into());
        let failure = |error: DbError| refusal(CharacterId(7), &CashShopError::Db(error));
        let CommandFailure::NotConfirmed(unknown) = failure(DbError::commit(broken())) else {
            panic!("told as a refusal");
        };
        assert!(unknown.contains("not confirmed"), "{unknown}");
        assert!(unknown.contains("check the balance"), "{unknown}");
        assert!(!unknown.contains("refused"), "{unknown}");
        let CommandFailure::Refused(refused) = failure(DbError::from(broken())) else {
            panic!("the statement itself failed");
        };
        assert!(refused.contains("refused"), "{refused}");
    }

    /// Re-review N-6: the audit line does not call an unconfirmed gift refused.
    #[test]
    fn the_audit_line_tells_an_unconfirmed_gift_from_a_refused_one() {
        let args = ["7", "500"].map(str::to_owned);
        let lines = crate::test_lines::Lines::default();
        let guard = lines.install();
        for error in [
            CashShopError::Db(DbError::commit(sqlx::Error::PoolClosed)),
            CashShopError::NotEnoughCash,
        ] {
            let outcome = Err(refusal(CharacterId(7), &error));
            assert!(AuditLine::new("cash_give", &args).settle(outcome).is_err());
        }
        drop(guard);
        let written = lines.with("cash_give");
        assert_eq!(written.len(), 2, "{written:#?}");
        assert!(
            written[0].contains("GM command not confirmed"),
            "{written:#?}"
        );
        assert!(written[1].contains("GM command refused"), "{written:#?}");
        assert!(
            written.iter().all(|l| l.contains("numbers=7 500")),
            "{written:#?}"
        );
    }

    #[test]
    fn cash_give_takes_a_character_and_an_amount_other_than_zero() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let parsed = parse_cash_give(&args(&["7", "50000"]));
        assert_eq!(parsed.map(|(c, a)| (c.0, a.get())), Ok((7, 50_000)));
        let taken = parse_cash_give(&args(&["7", "-5"]));
        assert_eq!(taken.map(|(_, a)| a.get()), Ok(-5));
        for bad in [
            &["7", "0"][..],
            &["7"],
            &["x", "5"],
            &["7", "5", "9"],
            &["7", "1.5"],
        ] {
            assert!(parse_cash_give(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
