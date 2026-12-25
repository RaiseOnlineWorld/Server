//! The Clan Bank's windows in an instance (Phase 6 Task 12c, [`crate::social::clan::bank_desk`]): the requests of a
//! client on their way to the clans' owner, and the owner's words on their way back.
//!
//! The word that an operation was carried out can come before the player's own transaction is applied. It waits for
//! that, so the slots the client is shown are the ones it has.

use super::Instance;
use crate::moderation::punishment::Forbidden;
use crate::social::clan::bank_desk::{BankDesk, BankRequest, BankTopic, BankWord, Hands, Reply};
use crate::social::{Asker, ClanCommand, SocialRefusal};
use crate::unit::PlayerId;

/// The window of one player.
#[derive(Debug, Default)]
pub(super) struct BankWindow {
    desk: BankDesk,
    /// An operation that was carried out, until the bag has it.
    done: Option<BankWord>,
}

impl Instance {
    /// Lets the desk of the player `id` do `act` with what the player holds and whether it can act now, and
    /// carries out what follows.
    fn at_bank_desk(
        &mut self,
        id: PlayerId,
        act: impl FnOnce(&mut BankWindow, Hands<'_>, bool) -> Option<Reply>,
    ) {
        let blocked = self.forbids(id, Forbidden::Warehouse);
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &placed.player;
        let is_free = !player.is_dead() && !player.is_busy() && !placed.is_leaving();
        let hands = Hands {
            inventory: &player.inventory,
            gold: player.gold,
            items,
            zone: player.server_zone,
            blocked,
        };
        let Some(reply) = act(&mut placed.social.bank, hands, is_free) else {
            return;
        };
        self.follow_bank(id, reply);
    }

    fn follow_bank(&mut self, id: PlayerId, reply: Reply) {
        let Reply {
            calls,
            line,
            ask,
            log,
            punished,
        } = reply;
        if punished {
            // The client's line about the punishment, with its end.
            self.is_refused(id, Forbidden::Warehouse);
        }
        if let (Some(op), Some(placed)) = (log, self.players.get(id)) {
            // The clan's diary holds what changed; this line has the official number, denied tries included.
            tracing::info!(
                character_id = placed.player.character.0,
                clan_id = placed.player.clan.as_ref().map(|clan| clan.id.0),
                op = u8::from(op),
                operation = ?op,
                "clan bank"
            );
        }
        for call in calls {
            self.queue_clan_call(id, call);
        }
        if let Some(line) = line {
            self.service_line(id, line, false);
        }
        if let Some(command) = ask
            && let Some(topic) = self.not_sent(id, command)
        {
            // The queue is full: refused here, which asks for nothing more.
            let word = BankWord::Refused(topic, SocialRefusal::Busy);
            self.at_bank_desk(id, |window, hands, _| Some(window.desk.word(word, hands)));
        }
    }

    /// Sends `command` of the player `id` to the clans' owner; what it was about when it does not get there.
    fn not_sent(&self, id: PlayerId, command: ClanCommand) -> Option<BankTopic> {
        let topic = match &command {
            ClanCommand::BankOpen => BankTopic::Open,
            ClanCommand::BankLook => BankTopic::Look,
            ClanCommand::BankClose => {
                // One that gets lost costs little: the session ends with its time.
                let _ = self.send_bank(id, command);
                return None;
            }
            _ => BankTopic::Operation,
        };
        (!self.send_bank(id, command)).then_some(topic)
    }

    fn send_bank(&self, id: PlayerId, command: ClanCommand) -> bool {
        let (Some(placed), Some(ports)) = (self.players.get(id), self.session.transfers.social())
        else {
            return false;
        };
        let by = Asker {
            character: placed.player.character,
            admission: placed.admission,
        };
        ports.clan.send(by, command)
    }

    /// Apply phase: a call of the client about the Clan Bank.
    pub(super) fn on_bank_request(&mut self, id: PlayerId, request: BankRequest) {
        let now = self.tick_at;
        self.at_bank_desk(id, |window, hands, is_free| {
            Some(window.desk.request(request, hands, is_free, now))
        });
    }

    /// Apply phase: a word of the owner for the window of the player `id`.
    pub(super) fn on_bank_word(&mut self, id: PlayerId, word: BankWord) {
        self.at_bank_desk(id, |window, hands, _| {
            if matches!(word, BankWord::Done(_)) {
                window.done = Some(word);
                return None;
            }
            Some(window.desk.word(word, hands))
        });
    }

    /// Apply phase, once at the end of the tick, after the transactions of it.
    pub(super) fn clan_bank_pass(&mut self) {
        let now = self.tick_at;
        let waiting: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|(_, placed)| {
                let window = &placed.social.bank;
                !placed.player.has_pending_txn()
                    && (window.done.is_some() || window.desk.is_asking())
            })
            .map(|(id, _)| id)
            .collect();
        for id in waiting {
            self.at_bank_desk(id, |window, hands, _| match window.done.take() {
                Some(word) => Some(window.desk.word(word, hands)),
                None => window.desk.give_up(hands, now),
            });
        }
    }
}
