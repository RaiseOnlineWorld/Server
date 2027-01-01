//! Clans in an instance (Phase 6 Task 10, [`crate::social::clan`]): the requests of a client on their way
//! to the clans' owner, and what the owner tells of them.
//!
//! Nothing is decided here but what only the instance knows: who stands behind the id a client names, and
//! what that character is. The owner has the clans; its answer comes back as a projection, an event or a
//! refusal (`social.rs`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_db::clan::{ClanCurrency, Recruitment};
use ro_util::CharacterId;

use super::Instance;
use crate::moderation::punishment::Forbidden;
use crate::player::Player;
use crate::social::clan::bank_desk::BankWord;
use crate::social::clan::wire::{self, ClanCall, ClanRequest};
use crate::social::clan::{ClanDraft, ClanEvent, MemberRef, Newcomer};
use crate::social::{Asker, ClanCommand, ClanTag, MarketCommand, SocialRefusal};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

/// The clan requests of one client that one second serves (`guessed`, our bound, as for the parties).
const REQUESTS_PER_WINDOW: u32 = 10;
const REQUEST_WINDOW: Duration = Duration::from_secs(1);

/// Counts the clan requests of a player.
#[derive(Debug, Default)]
pub(super) struct RequestWindow(Option<(Instant, u32)>);

impl RequestWindow {
    /// Counts one more at `now`; how many the window holds with it.
    fn count(&mut self, now: Instant) -> u32 {
        let (since, count) = self
            .0
            .filter(|(since, _)| now.saturating_duration_since(*since) < REQUEST_WINDOW)
            .unwrap_or((now, 0));
        let count = count.saturating_add(1);
        self.0 = Some((since, count));
        count
    }
}

impl Player {
    /// What the clans' owner is told of the player when it is about to join a clan.
    fn newcomer(&self) -> Newcomer {
        Newcomer {
            character: self.character,
            name: self.name.clone(),
            nation: i32::from(u8::from(self.nation)),
            class: i32::from(u8::from(self.class)),
            level: self.level,
            awake_level: self.awake_level,
            battle_points: self.loyalty,
            battle_points_monthly: self.loyalty_monthly,
        }
    }
}

impl Instance {
    /// Apply phase: `request` of player `id` goes to the clans' owner.
    pub fn on_clan_request(&mut self, id: PlayerId, request: ClanRequest) {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let by = Asker {
            character: placed.player.character,
            admission: placed.admission,
        };
        let asked = placed.social.clan_requests.count(now);
        if asked > REQUESTS_PER_WINDOW {
            // One line per window, however many follow.
            if asked == REQUESTS_PER_WINDOW + 1 {
                self.record_client_violation(
                    id,
                    ViolationKind::FloodRate,
                    Severity::Low,
                    "clan requests too fast",
                );
            }
            return;
        }
        // R20: `Server_ClanMemberRemoved` drops a player from the clan PvP window's roster and expels nobody;
        // the partner of the player's trade window hears it (R15).
        if let ClanRequest::PvpRosterRemove(removed) = request {
            tracing::debug!(?id, removed, "clan PvP roster removal");
            self.tell_partner_member_removed(id, removed);
            return;
        }
        if let ClanRequest::Bank(request) = request {
            self.on_bank_request(id, request);
            return;
        }
        // The notice is a line to the whole clan; the name and the description everybody reads.
        let is_text = matches!(
            request,
            ClanRequest::Create { .. } | ClanRequest::Rename(_) | ClanRequest::Notice(_)
        );
        if is_text && self.is_refused(id, Forbidden::Speech) {
            return;
        }
        let sent = self.clan_command(id, request).and_then(|command| {
            let ports = self.session.transfers.social();
            let ports = ports.ok_or(SocialRefusal::Closing)?;
            if ports.clan.send(by, command) {
                Ok(())
            } else {
                Err(SocialRefusal::Busy)
            }
        });
        if let Err(reason) = sent {
            self.service_line(id, reason.text(), false);
        }
    }

    fn clan_command(
        &self,
        id: PlayerId,
        request: ClanRequest,
    ) -> Result<ClanCommand, SocialRefusal> {
        let character = |id: i32| CharacterId(i64::from(id));
        Ok(match request {
            ClanRequest::Create { name, description } => {
                // A founder needs no level (K401 (2)), only to be here.
                self.players.get(id).ok_or(SocialRefusal::NotPlaying)?;
                ClanCommand::Create(ClanDraft {
                    name,
                    symbol: 0,
                    recruitment: Recruitment {
                        description,
                        ..Recruitment::default()
                    },
                })
            }
            ClanRequest::Disband => ClanCommand::Disband,
            ClanRequest::Leave => ClanCommand::Leave,
            ClanRequest::Leader(who) => ClanCommand::SetLeader(MemberRef::Id(character(who))),
            ClanRequest::Invite(who) => {
                // Only who plays here can be seen and invited.
                let target = self
                    .player_id(character(who))
                    .and_then(|target| self.players.get(target))
                    .ok_or(SocialRefusal::NotHere)?;
                ClanCommand::Invite {
                    to: Box::new(target.player.newcomer()),
                    by_socket: false,
                }
            }
            ClanRequest::Accept(who) => ClanCommand::AcceptInvite(character(who)),
            ClanRequest::Decline(who) => ClanCommand::DeclineInvite(character(who)),
            ClanRequest::Kick(who) => ClanCommand::Kick(who),
            // Answered in `on_clan_request` without the clans' owner (R20); never a clan command.
            ClanRequest::PvpRosterRemove(_) => return Err(SocialRefusal::NotHere),
            ClanRequest::Assistant { name, on } => ClanCommand::SetAssistant {
                who: MemberRef::Name(name),
                on,
            },
            ClanRequest::Donate(amount) => ClanCommand::Donate {
                currency: ClanCurrency::BattlePoints,
                amount: i64::from(amount),
            },
            ClanRequest::Notice(notice) => ClanCommand::Notice(notice),
            // The zone's request names no payment: the item's way, as before the clan's Rise Cash (guessed).
            ClanRequest::Rename(name) => ClanCommand::RenameWithItem(name),
            ClanRequest::Members => ClanCommand::Members,
            // Its desk makes the command (`clan_bank.rs`).
            ClanRequest::Bank(_) => return Err(SocialRefusal::Invalid),
        })
    }

    /// A king sent gold to `character`, who plays here (WP-2.2): the market reads its box again, so the gift shows in
    /// My Orders at once.
    pub(super) fn gift_waits(&self, character: CharacterId) {
        let Some(id) = self.player_id(character) else {
            return;
        };
        let (Some(placed), Some(ports)) = (self.players.get(id), self.session.transfers.social())
        else {
            return;
        };
        let by = Asker {
            character,
            admission: placed.admission,
        };
        if !ports.market.send(by, MarketCommand::Reread(character)) {
            tracing::warn!(
                character_id = character.0,
                "the gift of a treasury shows at the next read of the box"
            );
        }
    }

    /// The character of player `id` has another name: its clan's owner reads it again.
    pub(super) fn clan_member_changed(&self, id: PlayerId) {
        let (Some(placed), Some(ports)) = (self.players.get(id), self.session.transfers.social())
        else {
            return;
        };
        let by = Asker {
            character: placed.player.character,
            admission: placed.admission,
        };
        // Its merchant and its orders stand under the name too.
        let again = MarketCommand::Reread(by.character);
        if !ports.market.send(by, again) {
            tracing::warn!(
                character_id = by.character.0,
                "the market keeps the seller's old name until its next change"
            );
        }
        if placed.player.clan.is_some() && !ports.clan.send(by, ClanCommand::ReadAgain) {
            tracing::warn!(
                character_id = by.character.0,
                "the clan keeps the member's old name until its next start"
            );
        }
    }

    /// Apply phase: the player `id` leaves the instance; its clan shows when it was here last. A full queue
    /// costs only that moment.
    pub(super) fn clan_member_gone(&mut self, id: PlayerId) {
        let (Some(placed), Some(ports)) = (self.players.get(id), self.session.transfers.social())
        else {
            return;
        };
        let by = Asker {
            character: placed.player.character,
            admission: placed.admission,
        };
        if placed.player.clan.is_some() {
            let _ = ports.clan.send(by, ClanCommand::Gone);
        }
    }

    /// The clan of player `id` is `clan` now: it and whoever sees it are told when that is news, and its
    /// values follow the bonuses of the clan.
    pub(super) fn set_clan(&mut self, id: PlayerId, clan: Option<Arc<ClanTag>>) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if placed.player.clan == clan {
            return;
        }
        let (looks_new, has_other_bonuses) = match (&placed.player.clan, &clan) {
            (Some(old), Some(new)) => (!old.looks_like(new), old.bonuses != new.bonuses),
            (old, new) => {
                let has = |tag: &Option<Arc<ClanTag>>| {
                    tag.as_ref().is_some_and(|tag| !tag.bonuses.is_empty())
                };
                (true, has(old) || has(new))
            }
        };
        let before = placed.player.clan_identity();
        placed.player.clan = clan;
        // A player in the castle war's zone takes its seat once its clan is known (K390 (3)).
        self.seat_in_the_war(id);
        // And in the Five Clan fight's zone (K394).
        self.seat_in_five_clan(id);
        if has_other_bonuses {
            self.clan_bonuses_changed(id);
        }
        if !looks_new {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let record = placed.player.clan_membership();
        let calls = wire::looks(&before, &placed.player.clan_identity());
        for viewer in self.observers_of(UnitRef::Player(id)) {
            if viewer != id {
                self.queue_tcp(viewer, record.clone());
            }
        }
        self.queue_tcp(id, record);
        for call in calls {
            self.queue_clan_call(id, call);
        }
    }

    /// The recalc with the clan's bonuses as they are now. Their ends are followed by the recalc itself
    /// ([`Player::gear_expired`]).
    fn clan_bonuses_changed(&mut self, id: PlayerId) {
        if let Some(change) = self.refresh_player_stats(id)
            && change.any
        {
            self.push_weight(id);
            self.push_stats(id, change);
        }
        // The client's own window of the clan's bonuses: told by the next social pass.
        if let Some(placed) = self.players.get_mut(id) {
            placed.social.bonuses = BonusesShown {
                on: None,
                is_due: true,
            };
        }
    }

    /// Something of its clan for player `id`.
    pub(super) fn on_clan_event(&mut self, id: PlayerId, event: ClanEvent) {
        let call = match event {
            ClanEvent::Invited { by, by_name } => wire::invite(by, &by_name),
            ClanEvent::Answered { who, accepted } => wire::answered(who, accepted),
            ClanEvent::Notice(text) => Some(wire::notice(&text)),
            ClanEvent::NoticeRefused(code) => Some(wire::notice_error(code)),
            ClanEvent::RenameRefused(code) => Some(wire::rename_refused(code)),
            ClanEvent::Renamed(name) => Some(wire::renamed(&name)),
            ClanEvent::Members { state, playing } => Some(wire::members(&state, &playing)),
            ClanEvent::BankClosed(reason) => {
                self.on_bank_word(id, BankWord::Closed(reason));
                return;
            }
            ClanEvent::Word(text) => {
                self.service_line(id, text, true);
                return;
            }
            ClanEvent::Line { kind, name } => {
                self.queue_tcp(id, wire::line(kind, &name));
                return;
            }
            ClanEvent::Credited {
                battle_points,
                action_points,
            } => {
                if let Some(placed) = self.players.get_mut(id) {
                    let player = &mut placed.player;
                    player.credit_battle_points(battle_points, 0);
                    player.action_points = player.action_points.saturating_add(action_points);
                }
                self.show_points(id, battle_points != 0, action_points != 0);
                return;
            }
        };
        if let Some(call) = call {
            self.queue_clan_call(id, call);
        }
    }

    /// Apply phase, end: `Client_UpdateClanBonusses` to each client that has not been told its clan's bonuses
    /// as they are (Phase 6 Task 12c): once its UDP join is written, when the clan gives something or a
    /// change of them is due. An end of a bonus is told with the next change (`guessed`): the client has the
    /// end as `NextUpdateTime`.
    pub(super) fn show_clan_bonuses(&mut self) {
        let now_unix_s = self.clock.unix_millis() / 1_000;
        let due: Vec<(PlayerId, crate::zone::UdpLinkId)> = self
            .players
            .iter()
            .filter_map(|(id, placed)| {
                let link = self.joined_link(id)?;
                let shown = &placed.social.bonuses;
                let gives = placed
                    .player
                    .clan
                    .as_ref()
                    .is_some_and(|c| !c.bonuses.is_empty());
                ((shown.is_due || gives) && shown.on != Some(link)).then_some((id, link))
            })
            .collect();
        for (id, link) in due {
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            placed.social.bonuses = BonusesShown {
                on: Some(link),
                is_due: false,
            };
            let running = placed
                .player
                .clan
                .as_ref()
                .map_or(&[][..], |clan| clan.bonuses.as_slice());
            let call = wire::bonuses(running, now_unix_s, placed.player.server_zone);
            self.queue_clan_call(id, call);
        }
    }

    /// Queues `call` for the client of player `id`; dropped without a UDP session.
    pub(super) fn queue_clan_call(&mut self, id: PlayerId, call: ClanCall) {
        if let Some(session) = self.udp_session_mut(id) {
            session.queue_clan_call(call);
        }
    }
}

/// Which client was told the clan's bonuses of a player (`Client_UpdateClanBonusses`).
#[derive(Debug, Default)]
pub(super) struct BonusesShown {
    /// The UDP link whose client has them as they are now.
    on: Option<crate::zone::UdpLinkId>,
    /// They changed and the client is to hear it, even of none.
    is_due: bool,
}
