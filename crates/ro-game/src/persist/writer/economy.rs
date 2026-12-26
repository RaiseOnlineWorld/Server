//! The economy in numbers: what committed item transactions gave and took, by the reason of their
//! economy log rows (`docs/data/tables/economy_log.md` section 2). A trick that makes gold shows as one
//! reason that grows out of its usual size.

use ro_db::EconomyLogEntry;
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, ServerEconomyReason,
};

const GOLD: &str = "ro_economy_gold_total";
const ITEMS: &str = "ro_economy_items_total";

/// The reasons an economy log code below 1000 may name.
#[derive(Debug, Clone, Copy)]
enum Codes {
    Gold,
    ItemGain,
    ItemRemoval,
}

/// The name of a reason, a member of a fixed enum, so the number of label values is bounded; `other` for
/// a code no enum holds.
fn reason_name(code: i16, codes: Codes) -> String {
    let name = u16::try_from(code).ok().and_then(|code| {
        if let Ok(reason) = ServerEconomyReason::try_from(code) {
            return Some(format!("{reason:?}"));
        }
        let code = u8::try_from(code).ok()?;
        match codes {
            Codes::Gold => EGoldLossType::try_from(code)
                .ok()
                .map(|reason| format!("{reason:?}")),
            Codes::ItemGain => EGiveItemType::try_from(code)
                .ok()
                .map(|reason| format!("{reason:?}")),
            Codes::ItemRemoval => EItemDeleteOperationType::try_from(code)
                .ok()
                .map(|reason| format!("{reason:?}")),
        }
    });
    name.unwrap_or_else(|| "other".to_owned())
}

const fn direction(gained: bool) -> &'static str {
    if gained { "in" } else { "out" }
}

/// Counts the rows of a committed transaction. Cash and Action Points are left to the check against the
/// database (`scripts/db/economy-check.sh`): the web shop changes Cash past this writer.
pub(super) fn count(log: &[EconomyLogEntry]) {
    for entry in log {
        match *entry {
            EconomyLogEntry::Gold { delta, reason } => ::metrics::counter!(
                GOLD,
                "direction" => direction(delta.get() > 0),
                "reason" => reason_name(reason.get(), Codes::Gold)
            )
            .increment(delta.get().unsigned_abs()),
            EconomyLogEntry::Item { amount, reason, .. } => {
                let gained = amount.get() > 0;
                let codes = if gained {
                    Codes::ItemGain
                } else {
                    Codes::ItemRemoval
                };
                ::metrics::counter!(
                    ITEMS,
                    "direction" => direction(gained),
                    "reason" => reason_name(reason.get(), codes)
                )
                .increment(u64::from(amount.get().unsigned_abs()));
            }
            EconomyLogEntry::Currency { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_db::ReasonCode;
    use std::num::{NonZeroI32, NonZeroI64};

    #[test]
    fn gold_and_items_are_counted_by_direction_and_reason() {
        let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
        let handle = recorder.handle();
        let gold = |delta, code| EconomyLogEntry::Gold {
            delta: NonZeroI64::new(delta).unwrap(),
            reason: ReasonCode::new(code).unwrap(),
        };
        let item = |amount, code| EconomyLogEntry::Item {
            serial: 77,
            item_id: 5,
            amount: NonZeroI32::new(amount).unwrap(),
            reason: ReasonCode::new(code).unwrap(),
        };
        metrics::with_local_recorder(&recorder, || {
            count(&[gold(300, 6), gold(200, 6), gold(-40, 5), gold(1, 999)]);
            count(&[item(15, 2), item(-15, 1002), item(-1, 4)]);
        });
        let text = handle.render();
        for line in [
            "ro_economy_gold_total{direction=\"in\",reason=\"NpcSell\"} 500",
            "ro_economy_gold_total{direction=\"out\",reason=\"NpcBuy\"} 40",
            "ro_economy_gold_total{direction=\"in\",reason=\"other\"} 1",
            "ro_economy_items_total{direction=\"in\",reason=\"NpcShop\"} 15",
            "ro_economy_items_total{direction=\"out\",reason=\"BankDeposit\"} 15",
        ] {
            assert!(text.contains(line), "{line} is missing in\n{text}");
        }
        // No serial, no item id.
        assert!(!text.contains("77") && !text.contains("item_id"), "{text}");
    }
}
