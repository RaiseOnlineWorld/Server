//! The castle tax window between the clan sockets of `ro-social` and the event service (P11-104; RE ed81c7d1b,
//! `CDW_MainTaxMenu` over `cdw`). The clans say who the character is (its clan and whether it leads it); the event
//! service reads the castle's row and judges and writes a withdrawal; the owner's name is the clans' again. The
//! history page's rows come from the database with their names (K418 (1), `game.castle_tax_history`); their time is
//! shown in the event time zone (`event_time_zone`, Turkish time by default).

use std::sync::Arc;

use futures::future::BoxFuture;
use jiff::Timestamp;
use jiff::tz::Offset;
use ro_db::clan::ClanState;
use ro_db::{CastleTaxEntry, CastleTaxEntryKind};
use ro_game::event::castle_war::tax::{
    TaxWindowAnswer, TaxWindowAsk, TaxWindowRequest, Withdrawer,
};
use ro_game::social::{ClanAnswer, ClanCommand, ClanHandle};
use ro_game::world::event::schedule::EventZone;
use ro_game::world::event::service::EventDirectorHandle;
use ro_social::{CastleTaxDesk, CastleTaxMove, CastleTaxRequest, CastleTaxRow, CastleTaxShown};
use ro_util::{CharacterId, ClanId, Gold};

use crate::logging::subsystem;

/// The desk.
#[derive(Debug, Clone)]
pub struct CastleTaxes {
    /// The clans' owner.
    pub clans: ClanHandle,
    /// The event service, which knows the castle.
    pub events: EventDirectorHandle,
    /// The event time zone: the history rows' times are its local times.
    pub zone: EventZone,
}

/// The game's request of the window's.
const fn request_of(request: CastleTaxRequest) -> TaxWindowRequest {
    match request {
        CastleTaxRequest::Stats => TaxWindowRequest::Stats,
        CastleTaxRequest::History => TaxWindowRequest::History,
        CastleTaxRequest::Withdraw(gold) => TaxWindowRequest::Withdraw(Gold(gold)),
    }
}

/// What the clans say of `by`: its clan, and whether it leads it.
fn withdrawer(by: CharacterId, own: Option<&ClanState>) -> Withdrawer {
    Withdrawer {
        clan: own.map(|state| state.clan.id),
        is_leader: own.is_some_and(|state| state.clan.leader == by),
    }
}

/// The form of a history row's time: the local minute (`guessed`; the window shows the text verbatim, RE 8d7a520c7).
const LOCAL_MINUTE: &str = "%Y-%m-%d %H:%M";

/// `at` as the local minute of `zone`, e.g. `2026-12-31 11:40`.
fn local_minute(at: Timestamp, zone: EventZone) -> String {
    // The zone's offset is whole hours within UTC-12 to UTC+14 (`EventZone::parse`), always a valid offset.
    let seconds = i32::try_from(zone.offset_seconds()).unwrap_or(0);
    let offset = Offset::from_seconds(seconds).unwrap_or(Offset::UTC);
    offset.to_datetime(at).strftime(LOCAL_MINUTE).to_string()
}

/// A history entry as the window's row: the time as the event zone's local minute, no name for a collection.
fn row(entry: &CastleTaxEntry, zone: EventZone) -> CastleTaxRow {
    CastleTaxRow {
        kind: match entry.kind {
            CastleTaxEntryKind::Withdrawal => CastleTaxMove::Withdrawal,
            CastleTaxEntryKind::Collection => CastleTaxMove::Collection,
        },
        value: entry.amount.0,
        created_at: local_minute(entry.at, zone),
        clan_name: entry.clan_name.clone(),
        character_name: entry.character_name.clone().unwrap_or_default(),
    }
}

/// The game's answer as the window shows it, with the owner's name and the times of `zone`.
fn shown(answer: TaxWindowAnswer, owner_name: String, zone: EventZone) -> CastleTaxShown {
    CastleTaxShown {
        balance: answer.balance.0,
        clan: owner_name,
        refusal: answer.refusal.map(|refusal| refusal.text().to_owned()),
        history: answer
            .history
            .iter()
            .map(|entry| row(entry, zone))
            .collect(),
    }
}

impl CastleTaxes {
    async fn clan(&self, by: CharacterId, command: ClanCommand) -> Option<Arc<ClanState>> {
        match self.clans.ask(by, command).await {
            Ok(ClanAnswer::Clan(state)) => state,
            _ => None,
        }
    }

    async fn answer(&self, by: CharacterId, request: CastleTaxRequest) -> Option<CastleTaxShown> {
        let own = self.clan(by, ClanCommand::Own).await;
        let ask = TaxWindowAsk {
            character: by,
            who: withdrawer(by, own.as_deref()),
            request: request_of(request),
        };
        let answer = match self.events.tax_window(ask).await {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(target: subsystem::SOCIAL, %error, "castle tax window not answered");
                return None;
            }
        };
        let owner_name = match answer.owner {
            None => String::new(),
            Some(owner) => self.owner_name(by, owner, own.as_deref()).await,
        };
        Some(shown(answer, owner_name, self.zone))
    }

    /// The name of the clan `owner`: the own clan's at hand, another one's asked.
    async fn owner_name(&self, by: CharacterId, owner: ClanId, own: Option<&ClanState>) -> String {
        if let Some(state) = own.filter(|state| state.clan.id == owner) {
            return state.clan.name.clone();
        }
        self.clan(by, ClanCommand::Look(owner))
            .await
            .map(|state| state.clan.name.clone())
            .unwrap_or_default()
    }
}

impl CastleTaxDesk for CastleTaxes {
    fn castle_tax(
        &self,
        by: i64,
        request: CastleTaxRequest,
    ) -> BoxFuture<'static, Option<CastleTaxShown>> {
        let desk = self.clone();
        Box::pin(async move { desk.answer(CharacterId(by), request).await })
    }
}

#[cfg(test)]
mod tests {
    use ro_game::event::castle_war::tax::{TaxWindowRefusal, WithdrawalRefusal};

    use super::*;

    /// Turkish time, the default event zone (UTC+3).
    fn turkish() -> EventZone {
        EventZone::parse("Etc/GMT-3").unwrap()
    }

    /// RE 8d7a520c7: the window shows `created_at` verbatim, so it is the local minute of the event zone.
    #[test]
    fn a_rows_time_is_the_local_minute_of_the_event_zone() {
        let at = Timestamp::from_second(1_798_713_659).unwrap();
        assert_eq!(local_minute(at, turkish()), "2026-12-31 13:40");
        assert_eq!(
            local_minute(at, EventZone::parse("UTC").unwrap()),
            "2026-12-31 10:40"
        );
        // Past midnight there, still the day before in UTC.
        let late = Timestamp::from_second(1_798_750_800).unwrap();
        assert_eq!(local_minute(late, turkish()), "2027-01-01 00:00");
    }

    #[test]
    fn the_windows_requests_become_the_games() {
        assert_eq!(request_of(CastleTaxRequest::Stats), TaxWindowRequest::Stats);
        assert_eq!(
            request_of(CastleTaxRequest::History),
            TaxWindowRequest::History
        );
        assert_eq!(
            request_of(CastleTaxRequest::Withdraw(250)),
            TaxWindowRequest::Withdraw(Gold(250))
        );
    }

    #[test]
    fn without_a_clan_nobody_leads() {
        assert_eq!(
            withdrawer(CharacterId(7), None),
            Withdrawer {
                clan: None,
                is_leader: false,
            }
        );
    }

    #[test]
    fn a_refusal_reaches_the_window_as_its_text() {
        let answer = TaxWindowAnswer {
            owner: Some(ClanId(4)),
            balance: Gold(500),
            refusal: Some(TaxWindowRefusal::Withdrawal(
                WithdrawalRefusal::NotTheLeader,
            )),
            history: Vec::new(),
        };
        assert_eq!(
            shown(answer.clone(), "Lions".to_owned(), turkish()),
            CastleTaxShown {
                balance: 500,
                clan: "Lions".to_owned(),
                refusal: Some(
                    TaxWindowRefusal::Withdrawal(WithdrawalRefusal::NotTheLeader)
                        .text()
                        .to_owned()
                ),
                history: Vec::new(),
            }
        );
        let done = TaxWindowAnswer {
            refusal: None,
            ..answer
        };
        assert_eq!(shown(done, String::new(), turkish()).refusal, None);
    }

    /// K418 (1): the database's entries become the window's rows in their order; a collection names nobody.
    #[test]
    fn the_history_reaches_the_window_as_its_rows() {
        let at = Timestamp::from_second(1_798_711_200).unwrap();
        let answer = TaxWindowAnswer {
            owner: Some(ClanId(4)),
            balance: Gold(300),
            refusal: None,
            history: vec![
                CastleTaxEntry {
                    kind: CastleTaxEntryKind::Withdrawal,
                    amount: Gold(200),
                    clan: ClanId(4),
                    clan_name: "Lions".to_owned(),
                    character_name: Some("Keeper".to_owned()),
                    at,
                },
                CastleTaxEntry {
                    kind: CastleTaxEntryKind::Collection,
                    amount: Gold(500),
                    clan: ClanId(4),
                    clan_name: "Lions".to_owned(),
                    character_name: None,
                    at,
                },
            ],
        };
        let rows = shown(answer, "Lions".to_owned(), turkish()).history;
        assert_eq!(
            rows,
            [
                CastleTaxRow {
                    kind: CastleTaxMove::Withdrawal,
                    value: 200,
                    created_at: "2026-12-31 13:00".to_owned(),
                    clan_name: "Lions".to_owned(),
                    character_name: "Keeper".to_owned(),
                },
                CastleTaxRow {
                    kind: CastleTaxMove::Collection,
                    value: 500,
                    created_at: "2026-12-31 13:00".to_owned(),
                    clan_name: "Lions".to_owned(),
                    character_name: String::new(),
                },
            ]
        );
    }
}
