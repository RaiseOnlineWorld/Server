//! The gift windows of a room's result ([`crate::event::gifts`]): once the result is paid, each member that got
//! items is shown them, with the winner, the event's name and the room's kind.

use ro_content::event::reward::PoolLine;
use ro_db::RewardItem;
use ro_util::CharacterId;

use super::super::Instance;
use crate::event::gifts::{gift_widget, pool_winners, winner_text};
use crate::event::notice::EventCall;
use crate::event::run::RunKey;

impl Instance {
    /// Apply phase: the director tells what each member was paid. A player that is not a member of the run, or
    /// not here, is not shown anything.
    pub(super) fn show_gifts(&mut self, key: RunKey, gifts: &[(CharacterId, Vec<RewardItem>)]) {
        let Some(running) = self.running(key) else {
            return;
        };
        let setup = std::sync::Arc::clone(running.run.setup());
        let winner = running.run.winner();
        let members: Vec<CharacterId> = gifts
            .iter()
            .map(|(character, _)| *character)
            .filter(|character| running.run.member(*character).is_some())
            .collect();
        let name_of = |character: CharacterId| {
            let id = self.player_id(character)?;
            self.players
                .get(id)
                .map(|placed| placed.player.name.clone())
        };
        let winner = winner_text(winner, &setup.team_names, name_of);
        let content = std::sync::Arc::clone(&self.session.content);
        for (character, paid) in gifts {
            if !members.contains(character) {
                continue;
            }
            let window = gift_widget(
                &winner,
                &setup.name,
                setup.zone_room_type,
                paid,
                &content.items,
            );
            self.tell(*character, EventCall::Gifts(Box::new(window)));
        }
    }
}

impl Instance {
    /// Apply phase: the director names the winners of the room's pool (P9-556). Every member of the run that is
    /// here is told them with `Client_GiveResultEventCompeteMatchReward` (`guessed`: who receives it); a winner
    /// that is no member here is left out of the list, and a list without a winner is not sent.
    pub(super) fn show_pool_winners(&mut self, key: RunKey, winners: &[(CharacterId, PoolLine)]) {
        let Some(running) = self.running(key) else {
            return;
        };
        let members: Vec<CharacterId> = running
            .run
            .members()
            .map(|member| member.player.character)
            .collect();
        let named: Vec<(String, PoolLine)> = winners
            .iter()
            .filter(|(character, _)| members.contains(character))
            .filter_map(|(character, line)| {
                let id = self.player_id(*character)?;
                let placed = self.players.get(id)?;
                Some((placed.player.name.clone(), *line))
            })
            .collect();
        if named.is_empty() {
            return;
        }
        let call = EventCall::PoolWinners(Box::new(pool_winners(&named)));
        for member in members {
            self.tell(member, call.clone());
        }
    }
}
