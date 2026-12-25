//! `NativeServerPlayerSkillQuest` in the instance (Phase 5 Task 16, [`crate::quest::skill`]; apply phase):
//! the checks, then one Exchange. The skill is open and the client gets its list once that committed.

use std::sync::Arc;

use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::Instance;
use crate::item::TxnNotice;
use crate::item::service::admitted;
use crate::quest::skill::{OpenRefusal, plan_opening, refusal_text};
use crate::unit::PlayerId;

impl Instance {
    /// Opens the skill of the skill quest the request names, or says why not.
    pub(super) fn on_open_skill(
        &mut self,
        id: PlayerId,
        params: &pc::NativeServerPlayerSkillQuestParams,
    ) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        // `admitted` also refuses while an exchange of the player waits, so two requests in one tick
        // cannot pay twice.
        let planned = if admitted(placed, self.tick_at).is_err() {
            Err(OpenRefusal::NotNow)
        } else {
            plan_opening(&placed.player, params, &content)
        };
        match planned {
            Ok(opening) => {
                self.service_started(id);
                let notice = TxnNotice::SkillOpened {
                    cost: opening.cost,
                    cap: self.item_deps.gold_carry_cap,
                };
                self.start_noticed_txn(id, opening.txn, notice);
            }
            Err(refusal) => {
                tracing::debug!(character_id = character.0, ?refusal, "skill quest refused");
                if refusal == OpenRefusal::Impossible {
                    let violation = super::tick::client_violation(
                        character,
                        "skill quest the client never offers",
                    );
                    self.violations.record(&violation, self.tick_at);
                }
                self.service_line(id, refusal_text(refusal), false);
            }
        }
    }
}
