//! The rune socket in the instance (Phase 5 Task 3, [`crate::item::rune`]; apply phase): a request is
//! checked read-only there; here it gets its time limit, its roll and its Exchange.
//!
//! **The roll** is drawn once per attempt from a stream seeded by the instance's own generator, after every
//! check. It is not logged before the commit and not told when the database refuses the attempt.
//!
//! **Two requests at once.** An attempt holds the item and the stone until its commit, and a service of
//! the player ([`crate::item::service::INTERVAL`]) has to be a second old: the second request of a tick is
//! refused and takes nothing. When the outcome of a commit is not known the player is disconnected and
//! loads what the database holds, as with every Exchange.

use std::sync::Arc;

use jiff::Timestamp;
use ro_protocol::TcpMessage;
use ro_protocol::tcp::RuneSocketRequest;

use crate::instance::Instance;
use crate::item::TxnNotice;
use crate::item::rune::{RuneRefusal, RuneRequest, plan_rune};
use crate::item::service::admitted;
use crate::random_stream::FRandomStream;
use crate::unit::PlayerId;

impl Instance {
    /// A rune request of the player `id` between ticks, as if its client sent it. Test support only (a
    /// player without a connection): production takes requests from the TCP session.
    #[doc(hidden)]
    pub fn rune_request(&mut self, id: PlayerId, request: &RuneSocketRequest) {
        self.on_rune_request(id, request.into());
    }

    /// Apply phase: c2s 0x40 `rune_socket_request` of the player `id`.
    pub(in crate::instance) fn on_rune_request(&mut self, id: PlayerId, request: RuneRequest) {
        if let Some(detail) = request.outside() {
            self.record_slot_outside(id, detail);
        }
        if let Err(refusal) = self.try_rune(id, request) {
            self.refuse_rune(id, refusal);
        }
    }

    /// Checks and rolls the request and starts its Exchange; a refusal from there on is told by its notice.
    fn try_rune(&mut self, id: PlayerId, request: RuneRequest) -> Result<(), RuneRefusal> {
        let content = Arc::clone(&self.session.content);
        let now = Timestamp::from_millisecond(self.clock.unix_millis())
            .map_err(|_| RuneRefusal::Failed)?;
        let placed = self.players.get(id).ok_or(RuneRefusal::NotNow)?;
        admitted(placed, self.tick_at).map_err(|_| RuneRefusal::NotNow)?;
        let attempt = plan_rune(&placed.player, request, &content, now)?;
        let mut stream = FRandomStream::with_seed(self.rng.next_u32());
        let rolled = attempt.roll(&mut stream, now)?;
        let txn = attempt.transaction(&placed.player, &content, &rolled)?;
        tracing::debug!(
            character_id = placed.player.character.0,
            chance_percent = attempt.success_percent(),
            gold = attempt.fee().0,
            "rune attempt"
        );
        let notice = attempt.notice(&rolled, self.item_deps.gold_carry_cap);
        self.service_started(id);
        self.start_noticed_txn(id, txn, TxnNotice::Rune(notice));
        Ok(())
    }

    /// Tells the rune window why nothing was done.
    fn refuse_rune(&mut self, id: PlayerId, refusal: RuneRefusal) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        tracing::debug!(
            character_id = placed.player.character.0,
            ?refusal,
            "rune request refused"
        );
        let answer = placed.player.rune_refused(refusal);
        self.queue_tcp(id, TcpMessage::RuneSocketResultFailure(answer));
        if let Some(text) = refusal.chat_line() {
            self.service_line(id, text, false);
        }
    }
}
