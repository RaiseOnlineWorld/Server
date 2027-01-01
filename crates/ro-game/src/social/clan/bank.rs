//! What members give to their clan and what a removed member gets back (Phase 6 Task 12).
//!
//! Every member may give gold, battle points, Rise Cash and action points; no request takes anything out
//! again (P6-R2). Both sides are one record: the database adds to the clan what it takes from the character,
//! or neither. Who leaves by itself gets nothing back (F 17977). Who is removed gets half of what it gave (K227 (1));
//! the kick is refused while the clan holds less of a currency than the member gave of it (official, F 17977 /
//! F 17971; K411 (9), which supersedes K227 (1)'s kick that is never refused): the amounts are computed inside the
//! transaction, from the rows it locked.

use jiff::Timestamp;
use ro_db::clan::{ClanChange, ClanCurrency, RefundRule};
use ro_db::{PointChange, ReasonCode};
use ro_protocol::enums::EGoldLossType;
use ro_util::{CharacterId, ClanId};

use super::{ClanNote, Clans, Judged, member_of};
use crate::item::{Counterpart, EconomyReason};
use crate::social::actor::Step;
use crate::social::{CharacterSide, PointPrice, SocialChange, SocialRefusal};

impl<R> Clans<R> {
    pub(super) fn donate(
        &self,
        by: CharacterId,
        currency: ClanCurrency,
        amount: i64,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.own(by)?;
        let member = member_of(state, by).ok_or(SocialRefusal::NoClan)?;
        let id = state.clan.id;
        // The balance and the member's total must be able to hold it.
        let given = member.donated.get(currency);
        let holds = |held: i64| held.checked_add(amount).is_some();
        if amount <= 0 || !holds(state.clan.balances.get(currency)) || !holds(given) {
            return Err(SocialRefusal::Invalid);
        }
        let change = ClanChange::Donate {
            clan: id,
            member: by,
            currency,
            amount,
            donated_before: given,
        };
        let note = ClanNote::Change {
            change: change.clone(),
            at,
        };
        let change = SocialChange::Clan(change);
        let counterpart = Counterpart::Clan(Some(id));
        let paid = amount.checked_neg().ok_or(SocialRefusal::Invalid)?;
        let points = match currency {
            // Its coins are no donation ([`super::item_bank`]).
            ClanCurrency::BankGold => return Err(SocialRefusal::Invalid),
            ClanCurrency::Gold => {
                let side = CharacterSide::pays(
                    amount,
                    EconomyReason::Gold(EGoldLossType::Clan),
                    counterpart,
                )
                .ok_or(SocialRefusal::Invalid)?;
                return Ok(Step::Pay { side, change, note });
            }
            ClanCurrency::BattlePoints => PointChange {
                loyalty: paid,
                ..PointChange::default()
            },
            ClanCurrency::Cash => PointChange {
                cash: paid,
                ..PointChange::default()
            },
            ClanCurrency::ActionPoints => PointChange {
                action_points: i32::try_from(paid).map_err(|_| SocialRefusal::NotEnoughPoints)?,
                ..PointChange::default()
            },
        };
        Ok(Step::PayPoints {
            price: PointPrice {
                change: points,
                reason: EGoldLossType::Clan,
                counterpart,
            },
            change,
            note,
        })
    }

    pub(super) fn refund_rule(
        &self,
        clan: ClanId,
        at: Timestamp,
    ) -> Result<RefundRule, SocialRefusal> {
        let counterpart = Counterpart::Clan(Some(clan)).log();
        let reason = ReasonCode::new(u16::from(u8::from(EGoldLossType::ClanRefund)));
        Ok(RefundRule {
            percent: self.rules.refund_percent,
            period: self
                .rules
                .calendar
                .period(at)
                .ok_or(SocialRefusal::Invalid)?,
            reason: reason.ok_or(SocialRefusal::Invalid)?,
            counterpart: counterpart.ok_or(SocialRefusal::Invalid)?,
        })
    }
}
