//! The item-recovery and Gift of Reclamation windows on the clan socket (K319; `docs/data/tables/recoverable_item.md`,
//! the wire keys from `docs/phase-9/re-k319-item-recovery-reclamation.md`).
//!
//! **`item-recovery`** (catalog `socketio_event.item_recovery`): without an `action` the Item-recovery window asks
//! for its list, which is answered with `item-recovery {results}` (`item_recovery_list`). `action` `buy` buys back
//! the entry `buy_id` at the list position `buy_index`: the entry must be in the list the window would show now,
//! at that position and not claimed; the buy then goes to the server ([`RecoveryWindows::buy_back`]). Every buy is
//! answered with the refreshed list, whatever its outcome: the window leaves its loading state and shows whether
//! the entry is claimed. No other answer of a buy is known (`item-recovery-success`'s own payload is not settled),
//! so a refused buy, or one whose outcome is not certain, is told after the list with the clan socket's
//! `notice-message` banner in our own text (K329; [`refusal_notice`], [`claim_notice`]); a claimed one sends none.
//!
//! **`item-failed-pool`** (catalog `socketio_event.item_failed_pool`): `action` `list` is answered with
//! `message {results}` (`item_failed_pool_list`) of `{character_name, item_id}`. The window emits no other action;
//! any other is refused with a logged reason. A lost item is reclaimed with the `item-recovery` buy: the
//! Item-recovery list carries the lost items that can be reclaimed (K341 (3), the server decides which), and no
//! player window sends `Server_RecoverItem` (`docs/phase-9/re-k319-item-recovery-reclamation.md`).
//!
//! The character is always the one the socket's handshake verified, never a name or id from the client: a socket
//! without one is a violation, and so is a `character_name` of another character. The rows come from the server
//! through [`RecoveryWindows`] (ro-social owns no game state, R-ARCH-5); the requests of one socket are served
//! one after the other.

use std::sync::{Arc, OnceLock, PoisonError};
use std::time::Instant;

use futures::future::BoxFuture;
use ro_protocol::socketio::{
    ItemFailedPool, ItemFailedPoolList, ItemRecovery, ItemRecoveryList, NoticeMessage,
};
use serde_json::{Map, Value, json};
use socketioxide::extract::SocketRef;
use tokio::sync::Mutex;

use crate::actor::ClanCharacter;
use crate::chat::limit::{ChatLimits, Limiter};
use crate::chat::notice::POSITION_TOP;
use crate::sio::{self, SioTap};
use crate::violation::{Reports, SocialViolation};

const SERVICE: &str = "clan";

/// The `action` of `item-failed-pool` that lists the pool (observed, RE U15).
pub(crate) const LIST_ACTION: &str = "list";

/// The `action` of `item-recovery` that buys an entry back (RE K319 Q1).
pub(crate) const BUY_ACTION: &str = "buy";

/// The `notice-message` placement of a buy's notice: the top banner, where the user saw the official notices
/// (guessed for a buy, K329: the official window's own error form is not known).
pub(crate) const BUY_NOTICE_POSITION: i32 = POSITION_TOP;

/// Which window's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryWindow {
    /// The Item-recovery window: the items sold to an NPC and the lost items that can be reclaimed.
    ItemRecovery,
    /// The Gift of Reclamation window: the items lost in failed upgrades.
    FailedPool,
}

/// A kept item as a window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryEntry {
    /// The kept item's number (`buy_id`): what a buy names.
    pub id: i64,
    /// The item number (`itemId`, `item_id`).
    pub item_id: i32,
    /// The pieces (`amount`).
    pub amount: i32,
    /// The gold a buy costs (`buy_price`).
    pub price: i64,
    /// Whether it was bought back already (`is_claimed`).
    pub claimed: bool,
    /// Where it comes from, the stored source code (`game.recoverable_item.source`: 1 sold, 2 lost in an upgrade,
    /// 3 thrown away), sent as the entry's `type` (P11-091; the window reads it as a string, its values are ours,
    /// guessed).
    pub kind: i16,
}

/// Why the server refused a buy (the instance's refusal of the claim, `ro_game::item_recovery::ClaimRefusal`).
/// Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuyRefusal {
    /// The player may not act now: dead, stunned, busy, on its way to another zone or leaving.
    Busy,
    /// The database refused the transaction: the row was claimed meanwhile, the Auction House box had no free
    /// slot, or the gold changed.
    NotCommitted,
    /// No such row is kept for the character and still served.
    NotKept,
    /// The row was claimed already.
    Claimed,
    /// The row was kept before the month served began (official forum F 31073: the list starts again on the
    /// first day of each month).
    TooOld,
    /// The gold does not cover the price.
    NotEnoughGold,
    /// No room for the item. A claim's item goes into the Auction House box (F 31073), so no claim is refused
    /// with it any more; kept for its label.
    NoRoom,
    /// The kept item cannot be given.
    Unusable,
    /// The reclaim of a lost item asks for an active premium and the player has none (`NeedPremiumForExchange`).
    NeedsPremium,
    /// Refused otherwise (logged by the server).
    Failed,
}

impl BuyRefusal {
    /// The log label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::NotCommitted => "not_committed",
            Self::NotKept => "not_kept",
            Self::Claimed => "claimed",
            Self::TooOld => "too_old",
            Self::NotEnoughGold => "not_enough_gold",
            Self::NoRoom => "no_room",
            Self::Unusable => "unusable",
            Self::NeedsPremium => "needs_premium",
            Self::Failed => "failed",
        }
    }
}

/// The server's answer to a buy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryClaim {
    /// The item is back and the price paid.
    Claimed,
    /// Refused, nothing changed.
    Refused(BuyRefusal),
    /// The character plays in no instance that took the buy.
    NotHere,
    /// The outcome is not known: the instance ended or the player left before it answered (K145).
    Unknown,
}

impl RecoveryClaim {
    /// The log label of the outcome.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claimed => "claimed",
            Self::Refused(_) => "refused",
            Self::NotHere => "not_here",
            Self::Unknown => "unknown",
        }
    }

    /// The log label of a refusal's reason; empty for the other outcomes.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Refused(reason) => reason.as_str(),
            _ => "",
        }
    }
}

/// The text of the notice of a buy the clan socket refused before the server (K329: our own text, guessed;
/// Turkish, then English, K300 (1)). `None` for a refusal that is not a buy's.
pub(crate) fn refusal_notice(refusal: Refusal) -> Option<&'static str> {
    match refusal {
        Refusal::NotListed => {
            Some("Bu eşya geri alma listenizde yok. / This item is not in your recovery list.")
        }
        Refusal::StaleIndex => Some(
            "Geri alma listesi değişti, lütfen tekrar deneyin. / The recovery list has changed, please try again.",
        ),
        Refusal::AlreadyClaimed => Some(ALREADY_CLAIMED),
        Refusal::ListUnavailable => Some(
            "Geri alma listesi şu anda okunamıyor, lütfen daha sonra tekrar deneyin. / The recovery list cannot be read right now, please try again later.",
        ),
        Refusal::Unbound
        | Refusal::AnotherCharacter
        | Refusal::ActionUnresolved
        | Refusal::Malformed
        | Refusal::Closed => None,
    }
}

/// The notice of an item bought back already (K329, guessed).
const ALREADY_CLAIMED: &str =
    "Bu eşya zaten geri alındı. / This item has already been bought back.";

/// The text of the notice of the server's answer to a buy (K329: our own text, guessed; Turkish, then English,
/// K300 (1)). `None` for a claimed item: the refreshed list shows it.
pub(crate) fn claim_notice(claim: RecoveryClaim) -> Option<&'static str> {
    let text = match claim {
        RecoveryClaim::Claimed => return None,
        RecoveryClaim::Refused(refusal) => match refusal {
            BuyRefusal::Busy => {
                "Şu anda eşya geri alamazsınız. / You cannot buy an item back right now."
            }
            BuyRefusal::NotCommitted => {
                "Eşya geri alınamadı, lütfen tekrar deneyin. / The item could not be bought back, please try again."
            }
            BuyRefusal::NotKept => {
                "Bu eşya artık geri alınamaz. / This item can no longer be bought back."
            }
            BuyRefusal::Claimed => ALREADY_CLAIMED,
            BuyRefusal::TooOld => {
                "Bu eşyanın geri alma süresi doldu. / The time to buy this item back has run out."
            }
            BuyRefusal::NotEnoughGold => "Yeterli altınınız yok. / You do not have enough gold.",
            BuyRefusal::NoRoom => {
                "Çantanızda yeterli yer yok. / There is not enough room in your bag."
            }
            BuyRefusal::Unusable => "Bu eşya geri verilemiyor. / This item cannot be given back.",
            BuyRefusal::NeedsPremium => {
                "Bu eşyayı geri almak için premium gerekir. / You need a premium to get this item back."
            }
            BuyRefusal::Failed => "Eşya geri alınamadı. / The item could not be bought back.",
        },
        RecoveryClaim::NotHere => {
            "Eşya geri almak için oyunda olmalısınız. / You must be in the game to buy an item back."
        }
        RecoveryClaim::Unknown => {
            "Geri alma sonucu belli değil, lütfen Pazar kutunuzu (Siparişlerim) kontrol edin. / The outcome of the buy-back is not certain, please check your Auction House box (My Orders)."
        }
    };
    Some(text)
}

/// What the item windows ask of the server (implemented by `ro_server::item_recovery::RecoveryDesk`).
pub trait RecoveryWindows: Send + Sync + 'static {
    /// The rows `window` lists for `character` now, in the order the window shows them; `None` when they could
    /// not be read (the implementation logs why).
    fn rows(
        &self,
        character: i64,
        window: RecoveryWindow,
    ) -> BoxFuture<'_, Option<Vec<RecoveryEntry>>>;

    /// Buys back the kept item `id` for `character`: answered once the transaction committed or was refused.
    fn buy_back(&self, character: i64, id: i64) -> BoxFuture<'_, RecoveryClaim>;
}

/// Where the server puts its [`RecoveryWindows`] (`SocialServer::open_recovery`); empty until then.
pub(crate) type RecoverySlot = Arc<OnceLock<Arc<dyn RecoveryWindows>>>;

/// What a request asks, once judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    /// The list of a window.
    List(RecoveryWindow),
    /// The buy of the entry `id` at the list position `index`.
    Buy {
        /// `buy_id`.
        id: i64,
        /// `buy_index`.
        index: i64,
    },
}

/// Why a request of the two windows is not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The socket has no verified character.
    Unbound,
    /// `character_name` names another character than the socket's.
    AnotherCharacter,
    /// An `action` the window is not known to send (an `item-failed-pool` reclaim among them: the reclaim is the
    /// `item-recovery` buy).
    ActionUnresolved,
    /// A buy without a whole-number `buy_id` and `buy_index`.
    Malformed,
    /// The server has not opened the windows.
    Closed,
    /// The rows could not be read.
    ListUnavailable,
    /// `buy_id` is not in the window's list now (another character's row among them).
    NotListed,
    /// `buy_index` is not the entry's position in the list now.
    StaleIndex,
    /// The entry was bought back already.
    AlreadyClaimed,
}

impl Refusal {
    /// The log label.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::AnotherCharacter => "another_character",
            Self::ActionUnresolved => "action_unresolved",
            Self::Malformed => "malformed",
            Self::Closed => "closed",
            Self::ListUnavailable => "list_unavailable",
            Self::NotListed => "not_listed",
            Self::StaleIndex => "stale_index",
            Self::AlreadyClaimed => "already_claimed",
        }
    }
}

/// Whether `event` is one of this module's.
pub(crate) fn takes(event: &str) -> bool {
    event == ItemFailedPool::EVENT || event == ItemRecovery::EVENT
}

/// What `request` of `item-failed-pool` from a socket verified for `bound` asks.
pub(crate) fn judge_failed_pool(
    request: &ItemFailedPool,
    bound: Option<&ClanCharacter>,
) -> Result<Ask, Refusal> {
    let Some(character) = bound else {
        return Err(Refusal::Unbound);
    };
    if request.character_name != character.name {
        return Err(Refusal::AnotherCharacter);
    }
    if request.action == LIST_ACTION {
        Ok(Ask::List(RecoveryWindow::FailedPool))
    } else {
        Err(Refusal::ActionUnresolved)
    }
}

/// What `request` of `item-recovery` from a socket verified for `bound` asks.
pub(crate) fn judge_recovery(
    request: &ItemRecovery,
    bound: Option<&ClanCharacter>,
) -> Result<Ask, Refusal> {
    if bound.is_none() {
        return Err(Refusal::Unbound);
    }
    match request.action.as_deref() {
        None => Ok(Ask::List(RecoveryWindow::ItemRecovery)),
        Some(BUY_ACTION) => {
            let id = request.buy_id.as_ref().and_then(|v| v.as_i64());
            let index = request.buy_index.as_ref().and_then(|v| v.as_i64());
            match (id, index) {
                (Some(id), Some(index)) => Ok(Ask::Buy { id, index }),
                _ => Err(Refusal::Malformed),
            }
        }
        Some(_) => Err(Refusal::ActionUnresolved),
    }
}

/// Whether the entry `id` at the position `index` of `rows` (the list the window would show now) may be bought.
pub(crate) fn check_buy(rows: &[RecoveryEntry], id: i64, index: i64) -> Result<(), Refusal> {
    let Some(position) = rows.iter().position(|row| row.id == id) else {
        return Err(Refusal::NotListed);
    };
    if i64::try_from(position).ok() != Some(index) {
        return Err(Refusal::StaleIndex);
    }
    match rows.get(position) {
        Some(row) if row.claimed => Err(Refusal::AlreadyClaimed),
        Some(_) => Ok(()),
        None => Err(Refusal::NotListed),
    }
}

/// The `results` of `item-recovery` with the keys and types `Item-recovery_C` reads (P11-091, RE d0cdcb49c,
/// `docs/phase-11/re-p11-static-grind.md` batch 6): `itemId` a number, `amount` a string, `buy_price` a number
/// (the cost the window shows), `type` a string, `buy_index` a number (the position in this list, from 0),
/// `buy_id` a string and `is_claimed` a number (1 claimed, 0 not).
pub(crate) fn recovery_results(rows: &[RecoveryEntry]) -> Vec<Value> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            json!({
                "itemId": row.item_id,
                "amount": row.amount.to_string(),
                "buy_price": row.price,
                "type": row.kind.to_string(),
                "buy_index": index,
                "buy_id": row.id.to_string(),
                "is_claimed": u8::from(row.claimed),
            })
        })
        .collect()
}

/// The `results` of the pool of `character_name`: the items still to reclaim (a claimed one is left out, the
/// entry has no key that would show it).
pub(crate) fn pool_results(character_name: &str, rows: &[RecoveryEntry]) -> Vec<Value> {
    rows.iter()
        .filter(|row| !row.claimed)
        .map(|row| json!({"character_name": character_name, "item_id": row.item_id}))
        .collect()
}

/// The requests of a socket (ours, `guessed`, P9-595): the clan requests' rate, 2 a second on average, bursts
/// of 12. Only the rate fields are used.
const RATE: ChatLimits = ChatLimits {
    messages_per_s: 2,
    burst: 12,
    max_text_chars: 0,
};

/// A clan socket's place at the item windows.
pub(crate) struct RecoverySeat {
    /// The server's windows, once it opened them.
    desk: RecoverySlot,
    /// The socket's requests are served one after the other: one database read at a time per socket.
    turn: Mutex<()>,
    /// The pace of the socket's requests (P9-595): each one reads the database.
    pace: std::sync::Mutex<Limiter>,
}

impl RecoverySeat {
    /// The seat of a new socket at the windows of `desk`.
    pub(crate) fn new(desk: RecoverySlot) -> Self {
        Self {
            desk,
            turn: Mutex::new(()),
            pace: std::sync::Mutex::new(Limiter::new(&RATE, Instant::now())),
        }
    }

    /// Whether the socket's next request comes within [`RATE`]; a flood is recorded (P9-595). Asked before
    /// anything else of the request, the session check too.
    pub(crate) fn in_time(&self, socket: &SocketRef) -> bool {
        let is_in_time = self
            .pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&RATE, Instant::now());
        if !is_in_time {
            SocialViolation::Flood.record(SERVICE, &socket.id, "item recovery requests");
        }
        is_in_time
    }
}

/// Handles `event` ([`takes`]) of `socket`, verified for `bound`, at `seat`.
pub(crate) async fn on_event(
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
    bound: Option<&ClanCharacter>,
    reports: &Reports,
    seat: &RecoverySeat,
) {
    let judged = if event == ItemFailedPool::EVENT {
        let Some(request) =
            sio::decode::<ItemFailedPool>(tap, SERVICE, ItemFailedPool::EVENT, payload)
        else {
            return;
        };
        judge_failed_pool(&request, bound)
    } else {
        // The list is asked without an action (RE K319 Q1): a request without a payload is an empty one.
        let payload = if payload.is_null() {
            Value::Object(Map::new())
        } else {
            payload
        };
        let Some(request) = sio::decode::<ItemRecovery>(tap, SERVICE, ItemRecovery::EVENT, payload)
        else {
            return;
        };
        judge_recovery(&request, bound)
    };
    let (ask, character) = match (judged, bound) {
        (Ok(ask), Some(character)) => (ask, character),
        (judged, _) => {
            let refusal = judged.err().unwrap_or(Refusal::Unbound);
            violation(socket, event, refusal, bound, reports);
            refused(socket, event, refusal);
            return;
        }
    };
    let Some(desk) = seat.desk.get() else {
        refused(socket, event, Refusal::Closed);
        return;
    };
    let desk: &dyn RecoveryWindows = &**desk;
    let _turn = seat.turn.lock().await;
    match ask {
        Ask::List(window) => {
            if let Some(rows) = desk.rows(character.id, window).await {
                answer(tap, socket, window, character, &rows);
            } else {
                refused(socket, event, Refusal::ListUnavailable);
            }
        }
        Ask::Buy { id, index } => buy(tap, socket, desk, character, id, index).await,
    }
}

/// The buy of the entry `id` at `index` by `character`; answered with the list as it is afterwards.
async fn buy(
    tap: &SioTap,
    socket: &SocketRef,
    desk: &dyn RecoveryWindows,
    character: &ClanCharacter,
    id: i64,
    index: i64,
) {
    let window = RecoveryWindow::ItemRecovery;
    let Some(rows) = desk.rows(character.id, window).await else {
        refused(socket, ItemRecovery::EVENT, Refusal::ListUnavailable);
        notify(tap, socket, refusal_notice(Refusal::ListUnavailable));
        return;
    };
    if let Err(refusal) = check_buy(&rows, id, index) {
        refused(socket, ItemRecovery::EVENT, refusal);
        answer(tap, socket, window, character, &rows);
        notify(tap, socket, refusal_notice(refusal));
        return;
    }
    let claim = desk.buy_back(character.id, id).await;
    tracing::debug!(
        service = SERVICE,
        sid = %socket.id,
        claim = claim.as_str(),
        reason = claim.reason(),
        "item recovery buy answered"
    );
    match desk.rows(character.id, window).await {
        Some(rows) => answer(tap, socket, window, character, &rows),
        None => refused(socket, ItemRecovery::EVENT, Refusal::ListUnavailable),
    }
    notify(tap, socket, claim_notice(claim));
}

/// Emits the `notice-message` banner `text` to `socket` alone, if there is one (K329).
fn notify(tap: &SioTap, socket: &SocketRef, text: Option<&'static str>) {
    if let Some(text) = text {
        let notice = NoticeMessage::new(text.to_owned(), BUY_NOTICE_POSITION);
        sio::emit(tap, socket, SERVICE, NoticeMessage::EVENT, &notice);
    }
}

/// Emits the list of `window` for `character`.
fn answer(
    tap: &SioTap,
    socket: &SocketRef,
    window: RecoveryWindow,
    character: &ClanCharacter,
    rows: &[RecoveryEntry],
) {
    match window {
        RecoveryWindow::ItemRecovery => {
            let reply = ItemRecoveryList::new(recovery_results(rows));
            sio::emit(tap, socket, SERVICE, ItemRecoveryList::EVENT, &reply);
        }
        RecoveryWindow::FailedPool => {
            let reply = ItemFailedPoolList::new(pool_results(&character.name, rows));
            sio::emit(tap, socket, SERVICE, ItemFailedPoolList::EVENT, &reply);
        }
    }
}

/// Records the violation of `refusal`, if it is one.
fn violation(
    socket: &SocketRef,
    event: &str,
    refusal: Refusal,
    bound: Option<&ClanCharacter>,
    reports: &Reports,
) {
    match (refusal, bound) {
        (Refusal::Unbound, _) => SocialViolation::Unbound.record(
            SERVICE,
            &socket.id,
            if event == ItemFailedPool::EVENT {
                "item-failed-pool of a socket without a verified character"
            } else {
                "item-recovery of a socket without a verified character"
            },
        ),
        // Reported for the socket's own character, never for the one named (P9-288).
        (Refusal::AnotherCharacter, Some(character)) => SocialViolation::BindingMismatch.record_of(
            SERVICE,
            &socket.id,
            "item-failed-pool names another character than the socket's",
            character.id,
            reports,
        ),
        _ => {}
    }
}

/// Logs that `event` of `socket` was not carried out.
fn refused(socket: &SocketRef, event: &str, refusal: Refusal) {
    tracing::debug!(
        service = SERVICE,
        sid = %socket.id,
        event = %crate::shape::event_name(event),
        refusal = refusal.as_str(),
        "item recovery request refused"
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use ro_protocol::socketio::{ItemFailedPool, ItemRecovery};
    use serde_json::json;

    use super::{
        Ask, BUY_NOTICE_POSITION, BuyRefusal, RecoveryClaim, RecoveryEntry, RecoveryWindow,
        Refusal, check_buy, claim_notice, judge_failed_pool, judge_recovery, pool_results,
        recovery_results, refusal_notice, takes,
    };
    use crate::actor::ClanCharacter;

    fn tester() -> ClanCharacter {
        ClanCharacter {
            id: 4242,
            user_id: 77,
            name: "Tester".to_owned(),
            level: 12,
            loyalty: 345,
            loyalty_monthly: 6,
            clan_id: -1,
            nation: 1,
            class: 101,
            race: 1,
            awake_level: 0,
        }
    }

    fn entry(id: i64, claimed: bool) -> RecoveryEntry {
        RecoveryEntry {
            id,
            item_id: 120_010_041,
            amount: 2,
            price: 300,
            claimed,
            kind: 1,
        }
    }

    fn pool_request(value: serde_json::Value) -> Option<ItemFailedPool> {
        serde_json::from_value(value).ok()
    }

    fn recovery_request(value: serde_json::Value) -> Option<ItemRecovery> {
        serde_json::from_value(value).ok()
    }

    #[test]
    fn the_pool_request_shape_is_action_character_name_and_an_unread_item_id() {
        let list = pool_request(json!({"action": "list", "character_name": "Tester"}));
        let list = list
            .as_ref()
            .map(|r| (r.action.as_str(), r.character_name.as_str()));
        assert_eq!(list, Some(("list", "Tester")));
        for item in [json!(120_010_041), json!("120010041"), json!(null)] {
            let other = json!({"action": "x", "character_name": "Tester", "item_id": item});
            assert!(pool_request(other).is_some(), "vacuum guard: decodes");
        }
        assert!(pool_request(json!(["list", "Tester"])).is_none());
        assert!(pool_request(json!({"action": "list", "character_name": 7})).is_none());
        assert!(pool_request(json!({"character_name": "Tester"})).is_none());
    }

    #[test]
    fn only_the_own_character_lists_its_pool() {
        let me = tester();
        let ask = |action: &str, name: &str| {
            pool_request(json!({"action": action, "character_name": name})).unwrap()
        };
        assert_eq!(
            judge_failed_pool(&ask("list", "Tester"), None),
            Err(Refusal::Unbound)
        );
        assert_eq!(
            judge_failed_pool(&ask("list", "Somebody"), Some(&me)),
            Err(Refusal::AnotherCharacter)
        );
        // Names are compared exactly, as the client writes its own.
        assert_eq!(
            judge_failed_pool(&ask("list", "tester"), Some(&me)),
            Err(Refusal::AnotherCharacter)
        );
        assert_eq!(
            judge_failed_pool(&ask("list", "Tester"), Some(&me)),
            Ok(Ask::List(RecoveryWindow::FailedPool))
        );
        assert_eq!(
            judge_failed_pool(&ask("claim", "Tester"), Some(&me)),
            Err(Refusal::ActionUnresolved)
        );
    }

    #[test]
    fn item_recovery_lists_without_an_action_and_buys_with_both_numbers() {
        let me = tester();
        let judge = |value| judge_recovery(&recovery_request(value).unwrap(), Some(&me));
        assert_eq!(
            judge(json!({})),
            Ok(Ask::List(RecoveryWindow::ItemRecovery))
        );
        // The client sets both as strings; a number is read the same.
        assert_eq!(
            judge(json!({"action": "buy", "buy_id": "17", "buy_index": "0"})),
            Ok(Ask::Buy { id: 17, index: 0 })
        );
        assert_eq!(
            judge(json!({"action": "buy", "buy_id": 17, "buy_index": 2})),
            Ok(Ask::Buy { id: 17, index: 2 })
        );
        for broken in [
            json!({"action": "buy", "buy_id": "17"}),
            json!({"action": "buy", "buy_index": "0"}),
            json!({"action": "buy", "buy_id": "x", "buy_index": "0"}),
            json!({"action": "buy", "buy_id": "17", "buy_index": "0.5"}),
        ] {
            assert_eq!(judge(broken), Err(Refusal::Malformed));
        }
        assert_eq!(
            judge(json!({"action": "sell", "buy_id": "17", "buy_index": "0"})),
            Err(Refusal::ActionUnresolved)
        );
        assert_eq!(
            judge_recovery(&recovery_request(json!({})).unwrap(), None),
            Err(Refusal::Unbound)
        );
        // Not an object: refused by the decoder.
        assert!(recovery_request(json!(["buy", "17", "0"])).is_none());
        assert!(recovery_request(json!({"action": 3})).is_none());
    }

    #[test]
    fn a_buy_names_a_listed_unclaimed_entry_at_its_position() {
        let rows = [entry(9, false), entry(5, true), entry(3, false)];
        assert_eq!(check_buy(&rows, 9, 0), Ok(()));
        assert_eq!(check_buy(&rows, 3, 2), Ok(()));
        // Not in the list: another character's row, an old one, an invented number.
        assert_eq!(check_buy(&rows, 4, 0), Err(Refusal::NotListed));
        // The list changed since the window showed it.
        assert_eq!(check_buy(&rows, 3, 1), Err(Refusal::StaleIndex));
        assert_eq!(check_buy(&rows, 9, -1), Err(Refusal::StaleIndex));
        assert_eq!(check_buy(&rows, 5, 1), Err(Refusal::AlreadyClaimed));
        assert_eq!(check_buy(&[], 9, 0), Err(Refusal::NotListed));
    }

    #[test]
    fn the_lists_carry_the_keys_of_the_windows() {
        let rows = [entry(9, false), entry(5, true)];
        assert_eq!(
            recovery_results(&rows),
            [
                json!({"itemId": 120_010_041, "amount": "2", "buy_price": 300, "type": "1",
                       "buy_index": 0, "buy_id": "9", "is_claimed": 0}),
                json!({"itemId": 120_010_041, "amount": "2", "buy_price": 300, "type": "1",
                       "buy_index": 1, "buy_id": "5", "is_claimed": 1}),
            ]
        );
        assert_eq!(
            pool_results("Tester", &rows),
            [json!({"character_name": "Tester", "item_id": 120_010_041})],
            "a claimed item is not offered again"
        );
        assert!(recovery_results(&[]).is_empty(), "vacuum guard: empty");
    }

    #[test]
    fn a_buy_refused_by_the_socket_is_told_with_our_own_text() {
        let cases = [
            (
                Refusal::NotListed,
                "Bu eşya geri alma listenizde yok. / This item is not in your recovery list.",
            ),
            (
                Refusal::StaleIndex,
                "Geri alma listesi değişti, lütfen tekrar deneyin. / The recovery list has changed, please try again.",
            ),
            (
                Refusal::AlreadyClaimed,
                "Bu eşya zaten geri alındı. / This item has already been bought back.",
            ),
            (
                Refusal::ListUnavailable,
                "Geri alma listesi şu anda okunamıyor, lütfen daha sonra tekrar deneyin. / The recovery list cannot be read right now, please try again later.",
            ),
        ];
        assert_eq!(cases.len(), 4, "vacuum guard");
        for (refusal, text) in cases {
            assert_eq!(refusal_notice(refusal), Some(text), "{refusal:?}");
        }
        // Refusals of requests that are no buys tell nothing: the request was not the window's.
        for refusal in [
            Refusal::Unbound,
            Refusal::AnotherCharacter,
            Refusal::ActionUnresolved,
            Refusal::Malformed,
            Refusal::Closed,
        ] {
            assert_eq!(refusal_notice(refusal), None, "{refusal:?}");
        }
        assert_eq!(BUY_NOTICE_POSITION, 1, "the top banner");
    }

    #[test]
    fn a_buy_refused_or_uncertain_at_the_server_is_told_and_a_claimed_one_is_not() {
        let refused = |r| RecoveryClaim::Refused(r);
        let cases = [
            (
                refused(BuyRefusal::Busy),
                "Şu anda eşya geri alamazsınız. / You cannot buy an item back right now.",
            ),
            (
                refused(BuyRefusal::NotCommitted),
                "Eşya geri alınamadı, lütfen tekrar deneyin. / The item could not be bought back, please try again.",
            ),
            (
                refused(BuyRefusal::NotKept),
                "Bu eşya artık geri alınamaz. / This item can no longer be bought back.",
            ),
            (
                refused(BuyRefusal::Claimed),
                "Bu eşya zaten geri alındı. / This item has already been bought back.",
            ),
            (
                refused(BuyRefusal::TooOld),
                "Bu eşyanın geri alma süresi doldu. / The time to buy this item back has run out.",
            ),
            (
                refused(BuyRefusal::NotEnoughGold),
                "Yeterli altınınız yok. / You do not have enough gold.",
            ),
            (
                refused(BuyRefusal::NoRoom),
                "Çantanızda yeterli yer yok. / There is not enough room in your bag.",
            ),
            (
                refused(BuyRefusal::Unusable),
                "Bu eşya geri verilemiyor. / This item cannot be given back.",
            ),
            (
                refused(BuyRefusal::NeedsPremium),
                "Bu eşyayı geri almak için premium gerekir. / You need a premium to get this item back.",
            ),
            (
                refused(BuyRefusal::Failed),
                "Eşya geri alınamadı. / The item could not be bought back.",
            ),
            (
                RecoveryClaim::NotHere,
                "Eşya geri almak için oyunda olmalısınız. / You must be in the game to buy an item back.",
            ),
            (
                RecoveryClaim::Unknown,
                "Geri alma sonucu belli değil, lütfen Pazar kutunuzu (Siparişlerim) kontrol edin. / The outcome of the buy-back is not certain, please check your Auction House box (My Orders).",
            ),
        ];
        assert_eq!(
            cases.len(),
            12,
            "vacuum guard: every refusal and both uncertain outcomes"
        );
        for (claim, text) in cases {
            assert_eq!(claim_notice(claim), Some(text), "{claim:?}");
        }
        assert_eq!(claim_notice(RecoveryClaim::Claimed), None);
        assert_eq!(
            refused(BuyRefusal::NotEnoughGold).reason(),
            "not_enough_gold"
        );
    }

    #[test]
    fn both_windows_events_are_this_modules() {
        assert!(takes("item-failed-pool"));
        assert!(takes("item-recovery"));
        assert!(!takes("get-members"), "vacuum guard");
    }
}
