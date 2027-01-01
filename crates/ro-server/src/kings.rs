//! The kingdom window between the clan sockets of `ro-social` and the ranking service (Phase 7 Task 36). It only
//! translates: who may do what is judged in the service.

use futures::future::BoxFuture;
use jiff::Timestamp;
use jiff::tz::Offset;
use ro_content::Nation;
use ro_game::server_zone::ServerZone;
use ro_game::world::ranking::election::ElectionPhase;
use ro_game::world::ranking::service::{
    CandidateView, ElectionView, KingAnswer, KingAsk, RankingHandle,
};
use ro_social::KingDesk;
use ro_social::king::{
    KingEventRow, KingNames, KingPerson, KingReply, KingRequest, KingTitleRow, KingTreasury,
    PastReign, Timetable,
};
use ro_util::CharacterId;

use crate::logging::subsystem;

/// The desk.
#[derive(Debug, Clone)]
pub struct Kings(pub RankingHandle);

/// A time as the window writes it: the server's clock to the minute (`guessed`).
fn shown(at: Timestamp) -> String {
    // The official zone, UTC+3 (`ServerZone::default`).
    let ahead = ServerZone::default().wire_s(0);
    let zone = i32::try_from(ahead)
        .ok()
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or(Offset::UTC);
    zone.to_datetime(at).strftime("%d.%m.%Y %H:%M").to_string()
}

const fn status(phase: ElectionPhase) -> &'static str {
    match phase {
        ElectionPhase::Reign => "created",
        ElectionPhase::Nomination => "join",
        ElectionPhase::Voting => "vote",
        ElectionPhase::Counting => "selected",
    }
}

fn timetable(view: &ElectionView) -> Timetable {
    let voter = view.rules.voter;
    Timetable {
        status: status(view.phase),
        created_at: shown(view.times.nomination_starts_at),
        join_at: shown(view.times.nomination_starts_at),
        vote_at: shown(view.times.voting_starts_at),
        end_at: shown(view.times.counting_starts_at),
        selected_at: shown(view.times.reign_starts_at),
        minimum_level: voter.minimum_level,
        minimum_battle_points: voter.minimum_battle_points,
        minimum_season_points: voter.minimum_season_points,
        premium: voter
            .needs_premium
            .then(|| "Any premium but Elite".to_owned()),
    }
}

fn person(view: CandidateView, is_online: bool) -> KingPerson {
    KingPerson {
        character: view.character.0,
        name: view.name,
        level: view.level,
        class: view.class,
        clan: view.clan,
        vote_percent: view.vote_percent,
        is_online,
        note: view.note,
    }
}

fn asked(request: KingRequest) -> Option<KingAsk> {
    Some(match request {
        KingRequest::Current => KingAsk::Current,
        KingRequest::Next => KingAsk::Next,
        KingRequest::Applicants => KingAsk::Applicants,
        KingRequest::Past => KingAsk::Past,
        KingRequest::Titles => KingAsk::Titles,
        KingRequest::Nominate { candidate, note } => KingAsk::Nominate {
            candidate: CharacterId(candidate),
            note,
        },
        KingRequest::Note { note } => KingAsk::Note { note },
        KingRequest::Vote { candidate } => KingAsk::Vote {
            candidate: CharacterId(candidate),
        },
        KingRequest::GiveTitle { title, name } => KingAsk::GiveTitle { title, name },
        KingRequest::TakeTitle { title } => KingAsk::TakeTitle { title },
        KingRequest::Treasury => KingAsk::Treasury,
        KingRequest::KingEvents => KingAsk::KingEvents,
        KingRequest::SetTax { percent } => KingAsk::SetTax { percent },
        KingRequest::SendGold { name, gold } => KingAsk::SendGold { name, gold },
        KingRequest::StartEvent { id, value } => KingAsk::StartEvent { id, value },
        KingRequest::Nothing | KingRequest::NotServed => return None,
    })
}

fn reply(answer: KingAnswer) -> KingReply {
    match answer {
        KingAnswer::Current(reigns) => KingReply::Current(KingNames {
            lunaskar: reigns.lunaskar,
            protean: reigns.protean,
            old_lunaskar: reigns.old_lunaskar,
            old_protean: reigns.old_protean,
            lunaskar_note: reigns.lunaskar_note,
            protean_note: reigns.protean_note,
        }),
        // Asked only by `is_king`.
        KingAnswer::IsKing(_) => KingReply::Next(None),
        KingAnswer::Next(view) => KingReply::Next(view.map(|view| Box::new(timetable(&view)))),
        KingAnswer::Applicants(views) => {
            KingReply::Applicants(views.into_iter().map(|view| person(view, false)).collect())
        }
        KingAnswer::Past(kings) => KingReply::Past(
            kings
                .into_iter()
                .map(|king| PastReign {
                    is_protean: Nation::try_from(king.nation).ok() == Some(Nation::Elmorad),
                    name: king.name,
                    until: shown(king.until),
                })
                .collect(),
        ),
        KingAnswer::Titles(titles) => KingReply::Titles(
            titles
                .into_iter()
                .map(|title| KingTitleRow {
                    id: title.title.get(),
                    name: title.name,
                    holder: title
                        .holder
                        .map(|(holder, is_online)| person(holder, is_online)),
                })
                .collect(),
        ),
        KingAnswer::Treasury(view) => KingReply::Treasury(KingTreasury {
            gold: view.gold,
            tax: view.tax,
            minimum_tax: view.minimum_tax,
            maximum_tax: view.maximum_tax,
            send_gold_limit: view.send_gold_limit,
        }),
        KingAnswer::KingEvents(views) => KingReply::Events(
            views
                .into_iter()
                .map(|view| KingEventRow {
                    id: view.offer.kind.code(),
                    title: view.offer.title.to_owned(),
                    cost: view.offer.cost.0,
                    minutes: view.offer.lasts.as_mins(),
                    minimum: view.offer.minimum,
                    maximum: view.offer.maximum,
                    running: view.running.map(|(value, end)| (value, shown(end))),
                })
                .collect(),
        ),
        KingAnswer::Done(text) => KingReply::Line {
            is_success: true,
            text: text.to_owned(),
        },
        KingAnswer::Refused(text) => KingReply::Line {
            is_success: false,
            text,
        },
    }
}

impl KingDesk for Kings {
    fn is_king(&self, character: i64) -> BoxFuture<'static, bool> {
        let rankings = self.0.clone();
        Box::pin(async move {
            let answer = rankings.king(CharacterId(character), KingAsk::IsKing).await;
            matches!(answer, Ok(KingAnswer::IsKing(true)))
        })
    }

    fn king(&self, by: i64, ask: KingRequest) -> BoxFuture<'static, Option<KingReply>> {
        let rankings = self.0.clone();
        Box::pin(async move {
            match rankings.king(CharacterId(by), asked(ask)?).await {
                Ok(answer) => Some(reply(answer)),
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, character_id = by, %error, "kingdom request not answered");
                    None
                }
            }
        })
    }
}
