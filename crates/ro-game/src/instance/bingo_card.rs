//! The bingo card in the instance (Phase 7 Task 29, [`crate::daily::bingo`]; apply phase): the window's fetch,
//! a chip and a draw ticket, each answered with the card; a chip and a ticket once their transaction committed.

use std::sync::Arc;

use jiff::Timestamp;
use ro_content::bingo::BingoEvent;
use ro_protocol::enums::EBingoRetCodeFromNodeServer as Code;

use super::Instance;
use crate::daily::bingo::{
    BingoRpc, BingoStep, card_answer, card_of, closed_answer, plan_buy, plan_register,
};
use crate::item::{ItemCall, TxnNotice};
use crate::unit::PlayerId;

impl Instance {
    /// Apply phase: one bingo request of the player `id` (the inbound seam).
    pub(super) fn on_bingo_rpc(&mut self, id: PlayerId, rpc: BingoRpc) {
        let Some(event) = self.running_bingo() else {
            self.queue_item_call(id, ItemCall::Bingo(Box::new(closed_answer())));
            return;
        };
        if rpc == BingoRpc::Fetch {
            self.send_bingo_card(id, Code::RetFetchDataSuccess);
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        // One step at a time: a second one before the first committed is told the card as it stands.
        let is_under_way = placed
            .player
            .pending_txns()
            .iter()
            .any(|pending| pending.txn.bingo().is_some());
        let is_ready = !placed.player.is_dead()
            && !placed.player.is_busy()
            && !placed.is_leaving()
            && placed.transfer.is_none()
            && !is_under_way;
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let now = self.bingo_time();
        let planned = match rpc {
            BingoRpc::Fetch => return,
            BingoRpc::Register { .. } if !is_ready => Err(Code::RetBingonumSetFailed),
            BingoRpc::BuyDrawTicket if !is_ready => Err(Code::RetBuyDrawTicketStatusFailed),
            BingoRpc::Register { item, slot } => {
                now.ok_or(Code::RetBingonumSetFailed).and_then(|now| {
                    plan_register(&placed.player, &event, (item, slot), &content, cap, now)
                })
            }
            BingoRpc::BuyDrawTicket => plan_buy(&placed.player, &event, &content, cap),
        };
        match planned {
            Ok(BingoStep { txn, code, delta }) => {
                // A refusal at the start is told by the notice, like one of the commit.
                self.start_noticed_txn(id, txn, TxnNotice::Bingo { code, delta, cap });
            }
            Err(code) => self.send_bingo_card(id, code),
        }
    }

    /// Apply phase: the card of the player `id` with the step's `code`; the closed answer without a running
    /// bingo.
    pub(super) fn send_bingo_card(&mut self, id: PlayerId, code: Code) {
        let answer = match (self.running_bingo(), self.players.get(id)) {
            (Some(event), Some(placed)) => {
                let player = &placed.player;
                let card = card_of(&player.bingo, player.account, event.id);
                card_answer(&event, &card, code)
            }
            (None, Some(_)) => closed_answer(),
            (_, None) => return,
        };
        self.queue_item_call(id, ItemCall::Bingo(Box::new(answer)));
    }

    /// The bingo that runs now: its event runs on the server ([`crate::event::message::StatusLine`]).
    fn running_bingo(&self) -> Option<BingoEvent> {
        let now = self.bingo_time()?;
        let lines = self.zone.as_ref().map(|zone| &zone.event_status)?;
        self.content()
            .bingo
            .running(now.as_second(), |event| {
                lines.iter().any(|line| line.event == event)
            })
            .cloned()
    }

    fn bingo_time(&self) -> Option<Timestamp> {
        Timestamp::from_millisecond(self.clock.unix_millis()).ok()
    }
}
