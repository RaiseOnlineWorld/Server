//! The lucky draw and the spin board on the clan socket (Phase 7 Tasks 28 and 30b): the client's `lucky` and
//! `spin`, answered on `lucky-message` and `spin-message`.
//!
//! **Who asks** is the character of the socket ([`super::seat`]), judged again before anything is paid. The price is
//! the server's: what a request lists is dropped when it is read ([`LuckyRequest`], [`SpinAsk`]).
//!
//! **A result is sent after the commit.** The server behind [`GameDesk`] answers only then; a refusal is a line
//! with `type` and `message`, which the client's windows show as a popup, whatever the `action`.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::SERVICE;
use super::lucky::{LuckyReply, LuckyRequest};
use super::seat::ClanSeat;
use super::spin::{self, SpinAnswer, SpinAsk};
use super::{DIRECTORY_TIMEOUT, lucky};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// What a request of the lucky draw comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuckyAnswer {
    /// A list or a view.
    Shown(LuckyReply),
    /// A line for the player.
    Line {
        /// Whether something was done.
        is_success: bool,
        /// The text.
        text: String,
    },
}

/// Who runs the draws and the wheels: the server. Everything is asked for the character of a verified socket.
pub trait GameDesk: Send + Sync + 'static {
    /// Carries out or answers a request of the lucky draw. `None` = nobody answers now.
    fn lucky(&self, by: i64, ask: LuckyRequest) -> BoxFuture<'static, Option<LuckyAnswer>>;

    /// Carries out or answers a request of the spin board. `None` = nobody answers now.
    fn spin(&self, by: i64, ask: SpinAsk) -> BoxFuture<'static, Option<SpinAnswer>>;
}

/// Whether `event` is one of this module's.
pub(super) fn takes(event: &str) -> bool {
    [lucky::REQUEST_EVENT, spin::REQUEST_EVENT].contains(&event)
}

/// A line the client shows as a popup.
fn line(is_success: bool, text: &str) -> Value {
    let kind = if is_success { "success" } else { "error" };
    json!({ "type": kind, "message": text })
}

/// Carries out and answers one event of `seat`.
pub(super) async fn on_event(
    seat: &ClanSeat,
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
) {
    if event == lucky::REQUEST_EVENT {
        let Ok(ask) = LuckyRequest::read(&payload) else {
            SocialViolation::Malformed.record(SERVICE, &socket.id, "lucky draw request");
            return;
        };
        sio::accepted(
            SERVICE,
            lucky::REQUEST_EVENT,
            &json!({ "action": ask.action() }),
        );
        let is_payment = matches!(ask, LuckyRequest::Join { .. });
        let Some((by, desk)) = asker(seat, socket, is_payment).await else {
            return;
        };
        // A payment is waited for as long as it takes: its result must not be lost.
        let answer = if is_payment {
            desk.lucky(by, ask).await
        } else {
            in_time(desk.lucky(by, ask)).await
        };
        match answer {
            Some(LuckyAnswer::Shown(reply)) => {
                sio::emit(tap, socket, SERVICE, lucky::REPLY_EVENT, &reply);
            }
            Some(LuckyAnswer::Line { is_success, text }) => {
                sio::emit(
                    tap,
                    socket,
                    SERVICE,
                    lucky::REPLY_EVENT,
                    &line(is_success, &text),
                );
            }
            None => {}
        }
        return;
    }
    let Some(ask) = SpinAsk::read(&payload) else {
        SocialViolation::Malformed.record(SERVICE, &socket.id, "spin board request");
        return;
    };
    sio::accepted(
        SERVICE,
        spin::REQUEST_EVENT,
        &json!({ "action": ask.action() }),
    );
    let is_payment = matches!(ask, SpinAsk::Play { .. });
    let Some((by, desk)) = asker(seat, socket, is_payment).await else {
        return;
    };
    let answer = if is_payment {
        desk.spin(by, ask).await
    } else {
        in_time(desk.spin(by, ask)).await
    };
    let Some(answer) = answer else {
        return;
    };
    let has_won = matches!(answer, SpinAnswer::Won(_));
    let reply = match &answer {
        SpinAnswer::Refused(text) => line(false, text),
        shown => shown.to_json(),
    };
    sio::emit(tap, socket, SERVICE, spin::REPLY_EVENT, &reply);
    if has_won && let Some(balance) = in_time(desk.spin(by, SpinAsk::Balance)).await {
        // The window counts one key down by itself; the coins need the true number.
        sio::emit(tap, socket, SERVICE, spin::REPLY_EVENT, &balance.to_json());
    }
}

async fn in_time<T>(answer: BoxFuture<'static, Option<T>>) -> Option<T> {
    tokio::time::timeout(DIRECTORY_TIMEOUT, answer).await.ok()?
}

/// The character of the socket and the desk. Before a payment the session is asked again.
async fn asker(
    seat: &ClanSeat,
    socket: &SocketRef,
    is_payment: bool,
) -> Option<(i64, Arc<dyn GameDesk>)> {
    let by = if is_payment {
        seat.playing(socket).await?
    } else {
        seat.character()?
    };
    Some((by, seat.games()?))
}
