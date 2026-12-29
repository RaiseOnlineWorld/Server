//! The windows that list clans, the own applications and those of others, the capes, the ally and the diary
//! (Phase 6 Tasks 11 and 13), with the keys their Blueprints read (`docs/phase-6/re-clan.md`, the other clan
//! windows).
//!
//! Left out, because what they hold is not known: `points` and `requirements` of a clan. `hash` of
//! `get-clan` is not judged: what it shows is no secret.
//!
//! **The clan browser's own list** (`get-clans {order: "rand"}`, `ClanRequestList_C.ClanGetRequest`, P9-342)
//! asks for the clans in a random order: the open clans are listed as for a search without values and then
//! shuffled. How many the official list holds is not known: it holds as many as any open list (guessed).

use std::hash::{BuildHasher, RandomState};

use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{
    Alliance, ApplicationsReply, BuyMarketBlacklist, BuyMarketBlacklistReply, CapesReply,
    ClanCapes, ClanInvite, ClanListReply, ClanLogs, ClanLogsReply, ClanReply, GetClan, GetClans,
    GetRequests, GlobalServerReply, OwnApplicationsReply, TeleportEvent, UpdateClan,
};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::SERVICE;
use super::seat::ClanSeat;
use super::service::{
    ApplicationView, CapePay, CapeView, ClanAct, ClanMemberView, ClanRole, ClanSearch, ClanTerms,
    ClanView,
};
use crate::sio::{self, SioTap};

/// `status` of an open application, and of one that is shown at all (0 open, 1 approved, 2 rejected).
const OPEN: i32 = 0;
/// `status` of a cape: 0 hides it.
const SHOWN: i32 = 1;
/// `order` of a `get-clans` that asks for the clans in a random order (P9-342).
const RANDOM_ORDER: &str = "rand";

/// Whether `event` is one of this module's.
pub(super) fn takes(event: &str) -> bool {
    [
        GetClans::EVENT,
        GetClan::EVENT,
        GetRequests::EVENT,
        UpdateClan::EVENT,
        ClanInvite::EVENT,
        Alliance::EVENT,
        ClanCapes::EVENT,
        ClanLogs::EVENT,
        TeleportEvent::EVENT,
        BuyMarketBlacklist::EVENT,
    ]
    .contains(&event)
}

/// Carries out and answers one event of `seat`.
pub(super) async fn on_event(
    seat: &ClanSeat,
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
) {
    match event {
        GetClans::EVENT => {
            let request = sio::decode::<GetClans>(tap, SERVICE, GetClans::EVENT, payload);
            if let Some(request) = request {
                show_clans(seat, tap, socket, &request).await;
            }
        }
        GetClan::EVENT => {
            let request = sio::decode::<GetClan>(tap, SERVICE, GetClan::EVENT, payload);
            let id = request.and_then(|request| request.clan_id?.as_i64());
            if let (Some(id), Some((_, service))) = (id, seat.holder())
                && let Some(clan) = service.look(id).await
            {
                let reply =
                    ClanReply::new(overview(&clan), clan.members.iter().map(member).collect());
                sio::emit(tap, socket, SERVICE, ClanReply::EVENT, &reply);
            }
        }
        GetRequests::EVENT => {
            let request = sio::decode::<GetRequests>(tap, SERVICE, GetRequests::EVENT, payload);
            if let Some(request) = request {
                on_requests(seat, tap, socket, &request).await;
            }
        }
        UpdateClan::EVENT => {
            let request = sio::decode::<UpdateClan>(tap, SERVICE, UpdateClan::EVENT, payload);
            // Its result is pushed to every member.
            if let Some(request) = request {
                seat.act(socket, terms(request).map(ClanAct::Describe))
                    .await;
            }
        }
        ClanInvite::EVENT => {
            let request = sio::decode::<ClanInvite>(tap, SERVICE, ClanInvite::EVENT, payload);
            if let Some(request) = request {
                let act = request.character_id.as_i64().map(ClanAct::Invite);
                seat.act(socket, act).await;
            }
        }
        Alliance::EVENT => {
            let request = sio::decode::<Alliance>(tap, SERVICE, Alliance::EVENT, payload);
            if let Some(request) = request {
                seat.act(socket, alliance(&request)).await;
            }
        }
        ClanCapes::EVENT => {
            let request = sio::decode::<ClanCapes>(tap, SERVICE, ClanCapes::EVENT, payload);
            if let Some(request) = request {
                on_capes(seat, tap, socket, &request).await;
            }
        }
        TeleportEvent::EVENT => {
            let request = sio::decode::<TeleportEvent>(tap, SERVICE, TeleportEvent::EVENT, payload);
            let Some(request) = request else {
                return;
            };
            if request.action == "servers" {
                // The zones of a PvP server that several game servers share. We have none: with an empty
                // list the gate shows its own places only.
                let marker = request.self_marker.unwrap_or_default();
                let reply = GlobalServerReply::new(marker, Vec::new());
                sio::emit(tap, socket, SERVICE, GlobalServerReply::EVENT, &reply);
            } else {
                // `teleport` names an entry of that list, and nobody was offered one.
                seat.act(socket, None).await;
            }
        }
        BuyMarketBlacklist::EVENT => {
            // An empty object: nothing to read. The window that orders goods asks on the clan socket.
            let items = seat.market.not_ordered();
            let row = |item: &i32| json!({"item_id": item.to_string()});
            let reply = BuyMarketBlacklistReply::new(items.iter().map(row).collect());
            sio::emit(tap, socket, SERVICE, BuyMarketBlacklistReply::EVENT, &reply);
        }
        ClanLogs::EVENT => {
            // The client sends nothing with it.
            if let Some((character, service)) = seat.holder() {
                let rows = service.diary(character).await;
                let rows = rows.into_iter();
                let rows = rows.map(|(text, at)| json!({"text": text, "created_at": at}));
                let reply = ClanLogsReply::new(rows.collect());
                sio::emit(tap, socket, SERVICE, ClanLogsReply::EVENT, &reply);
            }
        }
        _ => {}
    }
}

fn number(value: Option<&StringOrNumber>) -> i64 {
    value.and_then(StringOrNumber::as_i64).unwrap_or(0)
}

async fn show_clans(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, request: &GetClans) {
    let kind = request.kind.as_deref();
    let search = match kind {
        Some("ranking") => ClanSearch::Ranking,
        Some("alliance_parent" | "alliance_child") => ClanSearch::Ally,
        _ => match &request.search {
            Some(text) => ClanSearch::Named(text.clone()),
            None => ClanSearch::Open {
                grade: number(request.minimum_grade.as_ref()),
                level: number(request.minimum_level.as_ref()),
                points: number(request.minimum_points.as_ref()),
            },
        },
    };
    let mut clans = match seat.holder() {
        Some((character, service)) => service.list(character, search.clone()).await,
        None => Vec::new(),
    };
    if request.order.as_deref() == Some(RANDOM_ORDER) {
        let state = RandomState::new();
        let mut step = 0;
        shuffle(&mut clans, |bound| draw_below(&state, &mut step, bound));
    }
    // The client asks for the clan that leads or for the one that follows by its own clan's place; the
    // answer names the same, as the window shows "Quit" or "Remove" by it.
    let rows = (1i32..).zip(&clans).map(|(rank, clan)| {
        if search == ClanSearch::Ally {
            ally(clan)
        } else {
            listed(clan, rank)
        }
    });
    let reply = ClanListReply::new(kind.unwrap_or_default().to_owned(), rows.collect());
    sio::emit(tap, socket, SERVICE, ClanListReply::EVENT, &reply);
}

/// Puts `rows` in a random order (Fisher-Yates); `draw(n)` gives a number below `n`.
fn shuffle<T>(rows: &mut [T], mut draw: impl FnMut(usize) -> usize) {
    for last in (1..rows.len()).rev() {
        let other = draw(last + 1).min(last);
        rows.swap(last, other);
    }
}

/// A number below `bound` (0 for a bound of 0 or 1), the `step`-th of the keyed hash `state`: the standard
/// library draws its keys from the system, which is enough for the order of a list and never for a secret.
fn draw_below(state: &RandomState, step: &mut u64, bound: usize) -> usize {
    *step = step.wrapping_add(1);
    let wide = u64::try_from(bound).unwrap_or(u64::MAX).max(1);
    usize::try_from(state.hash_one(*step) % wide).unwrap_or(0)
}

async fn on_requests(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, request: &GetRequests) {
    if request.action.as_deref() == Some("cancel") {
        let clan = request.clan_id.as_ref().and_then(StringOrNumber::as_i64);
        if !seat.act(socket, clan.map(ClanAct::CancelApplication)).await {
            return;
        }
    }
    let Some((character, service)) = seat.holder() else {
        return;
    };
    // The own ones after a withdrawal too: that window sent it.
    if request.sender.is_some() || request.action.is_some() {
        let rows = service.asked(character).await.into_iter();
        let rows = rows.map(|(id, name)| json!({"id": id, "clan_name": name, "status": OPEN}));
        let reply = OwnApplicationsReply::new(rows.collect());
        sio::emit(tap, socket, SERVICE, OwnApplicationsReply::EVENT, &reply);
    } else {
        let rows = service.applications(character).await;
        let reply = ApplicationsReply::new(rows.iter().map(application).collect());
        sio::emit(tap, socket, SERVICE, ApplicationsReply::EVENT, &reply);
    }
}

async fn on_capes(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, request: &ClanCapes) {
    if request.action == "buy" {
        let id = request.cape_id.as_ref().and_then(StringOrNumber::as_i64);
        if !seat.act(socket, id.map(ClanAct::BuyCape)).await {
            return;
        }
    }
    let Some((character, service)) = seat.holder() else {
        return;
    };
    if let Some(shelf) = service.capes(character).await {
        let rows = shelf.capes.iter().map(cape).collect();
        let reply = CapesReply::new(json!({"grade": shelf.grade}), rows);
        sio::emit(tap, socket, SERVICE, CapesReply::EVENT, &reply);
    }
}

fn terms(request: UpdateClan) -> Option<ClanTerms> {
    Some(ClanTerms {
        application_type: i16::try_from(request.application_type.as_i64()?).ok()?,
        minimum_level: i32::try_from(request.minimum_level.as_i64()?).ok()?,
        minimum_points: request.minimum_points.as_i64()?,
        description: request.description,
    })
}

/// What an `alliance` asks for; `None` for something else.
fn alliance(request: &Alliance) -> Option<ClanAct> {
    let clan = |id: &Option<StringOrNumber>| id.as_ref()?.as_i64();
    Some(match request.action.as_str() {
        "invite" => ClanAct::AskAlly(clan(&request.character_id)?),
        answer @ ("accept" | "denied") => ClanAct::AnswerAlly {
            parent: clan(&request.accept_hash)?,
            accept: answer == "accept",
        },
        "quit" => ClanAct::EndAlly(None),
        "remove" => ClanAct::EndAlly(Some(clan(&request.clan_id)?)),
        _ => return None,
    })
}

fn listed(clan: &ClanView, rank: i32) -> Value {
    json!({
        "id": clan.id,
        "name": clan.name,
        "flag": clan.flag,
        "grade": clan.grade,
        "ranking": rank,
        "min_level": clan.minimum_level,
        "min_point": clan.minimum_points,
        "application_type": clan.application_type,
        "total_member": clan.members.len(),
        "max_member": clan.member_limit,
        "total_bp": clan.balances.battle_points.to_string(),
    })
}

fn leader(clan: &ClanView) -> Option<&ClanMemberView> {
    clan.members.iter().find(|m| m.role == ClanRole::Leader)
}

fn ally(clan: &ClanView) -> Value {
    json!({
        "id": clan.id,
        "name": clan.name,
        "leadername": leader(clan).map_or("", |leader| leader.name.as_str()),
        "grade": clan.grade,
        "total_bp": clan.balances.battle_points.to_string(),
    })
}

fn overview(clan: &ClanView) -> Value {
    let leader = leader(clan);
    json!({
        "id": clan.id,
        "nation": clan.nation,
        "leader": leader.map(|leader| leader.character),
        "leader_name": leader.map(|leader| leader.name.as_str()),
        "grade": clan.grade,
        "application_type": clan.application_type,
        "min_level": clan.minimum_level,
        "min_point": clan.minimum_points,
        "total_member": clan.members.len(),
        "max_member": clan.member_limit,
    })
}

fn member(member: &ClanMemberView) -> Value {
    json!({
        "character_id": member.character,
        "name": member.name,
        "class": member.class,
        "level": member.level,
        "awakelevel": member.awake_level,
        "role": member.role.code(),
        "is_online": i32::from(member.is_online),
    })
}

fn application(who: &ApplicationView) -> Value {
    json!({
        "id": who.character,
        "name": who.name,
        "class": who.class,
        "level": who.level,
        "is_online": i32::from(who.is_online),
        "loyalty": who.battle_points.to_string(),
        "loyaltymonthly": who.battle_points_monthly,
        "updated_at": who.at,
        "status": OPEN,
    })
}

fn cape(cape: &CapeView) -> Value {
    let pay = match cape.pay {
        CapePay::Gold => "gold",
        CapePay::BattlePoints => "bp",
        CapePay::Cash => "cash",
    };
    json!({"cape_id": cape.id, "type": pay, "price": cape.price.to_string(), "status": SHOWN})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P9-342: the shuffle moves every row to every place it can draw, and loses or doubles none.
    #[test]
    fn a_random_order_is_a_reordering_of_the_same_rows() {
        let keep = |n: usize| n - 1;
        let mut rows = [1, 2, 3, 4];
        shuffle(&mut rows, keep);
        assert_eq!(
            rows,
            [1, 2, 3, 4],
            "the last draw of each step keeps the row"
        );
        let mut rows = [1, 2, 3, 4];
        shuffle(&mut rows, |_| 0);
        assert_eq!(rows, [2, 3, 4, 1]);
        // Every order of three rows comes out of some draws.
        let mut seen = std::collections::BTreeSet::new();
        for first in 0..3 {
            for second in 0..2 {
                let mut draws = [first, second].into_iter();
                let mut rows = ['a', 'b', 'c'];
                shuffle(&mut rows, |_| draws.next().unwrap_or(0));
                seen.insert(rows);
            }
        }
        assert_eq!(seen.len(), 6);
        let mut empty: [u8; 0] = [];
        shuffle(&mut empty, |_| 0);
    }

    #[test]
    fn the_draws_stay_below_their_bound_and_vary() {
        let state = RandomState::new();
        let mut step = 0;
        let draws: Vec<usize> = (0..200)
            .map(|_| draw_below(&state, &mut step, 10))
            .collect();
        assert!(draws.iter().all(|draw| *draw < 10));
        let distinct: std::collections::BTreeSet<usize> = draws.into_iter().collect();
        assert!(distinct.len() > 1, "vacuum guard: not one number");
        assert_eq!(draw_below(&state, &mut step, 0), 0);
        assert_eq!(draw_below(&state, &mut step, 1), 0);
    }
}
