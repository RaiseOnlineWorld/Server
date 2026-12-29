//! The wheels of the spin board for the GameRAP self page (`Server_GetSpinboardGroups`,
//! [`crate::daily::spin_board::groups`]). The answer comes from the static content: no service is asked.

use super::super::Instance;
use crate::daily::spin_board::groups::groups_answer;
use crate::event::notice::EventCall;
use crate::unit::PlayerId;

impl Instance {
    /// Apply phase: a player's page asks for the wheels. Each answer is a packet, so a player has the pace of the
    /// lucky draw's requests (`guessed`); one within it is not answered.
    pub(super) fn spin_groups_request(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let by = placed.character();
        let now = self.tick_at;
        let asked = &mut self.events.spin_groups_asked;
        asked.retain(|_, at| now.saturating_duration_since(*at) < super::lucky::REQUEST_INTERVAL);
        if asked.contains_key(&by) {
            return;
        }
        asked.insert(by, now);
        let answer = groups_answer(&self.session.content.spin_board);
        self.tell(by, EventCall::SpinGroups(Box::new(answer)));
    }
}
