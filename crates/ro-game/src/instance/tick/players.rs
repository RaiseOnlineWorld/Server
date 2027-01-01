//! Apply-phase helpers of player admission, UDP sessions, development replies and player state
//! (inventory, skill bar) (R-ARCH-2).

use super::client_violation;
use crate::instance::input::{DevSendOutcome, InputIndex, PlayerJoin};
use crate::instance::{Closing, Instance, InstanceInput, InstancePlayer, PlayerConn};
use crate::player::SkillShortcut;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::tcp_session::{self, EntryIds};
use crate::zone::udp_join::{SessionError, UdpSession, outbound};
use crate::zone::{OutboundDatagram, conn_violation, login_refused};
use ro_net_tcp::TcpSender;
use ro_protocol::TcpMessage;
use ro_protocol::wire_dump::Peer;
use ro_util::CharacterId;
use std::time::Instant;

impl Instance {
    /// Takes the zone login of input `input` into the instance (apply phase): allocates the entry's
    /// actor id and session slot, builds the player and queues its login burst first on its
    /// connection; only then does World's admission pass to the instance (`hand_over`). A login the
    /// instance cannot take (it is shutting down, or a server-side fault) is answered with s2c 0x01
    /// refused and closed; its admission's guard reports `NotLoaded` to World (K94 P10). The player's
    /// periodic saves count from `now`, the tick's time (K94 P13), and its speed anchor is seeded at
    /// its start point then (K94 P7).
    pub(super) fn admit(&mut self, input: InputIndex, start_time_s: u32, now: Instant) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::PlayerJoin(_))) {
            return;
        }
        let Some(InstanceInput::PlayerJoin(join)) = slot.take() else {
            return;
        };
        let PlayerJoin {
            mut admission,
            session_key,
            tcp_out,
        } = *join;
        let character = admission.character;
        // P9-466 (K372 (4)): an arrival from another zone or channel stands on this level's navmesh. A
        // login from the character list stands where it logged out; a room's start place is the room's.
        if !admission.is_fresh_entry && admission.room.is_none() {
            let stored = admission.row.position.as_vec3();
            let arrived = self.player_arrival(stored);
            if arrived != stored {
                tracing::debug!(
                    character_id = character.0,
                    from_x = stored.x,
                    from_y = stored.y,
                    to_x = arrived.x,
                    to_y = arrived.y,
                    "arrival moved onto the navmesh"
                );
                admission.row.position = arrived.round().as_ivec3();
            }
        }
        // A panic while the join is applied names the character (G-P8-30).
        let _handling = crate::instance::Handling::of(character);
        if self.stopping {
            // The instance ends after this tick: a player taken now would leave unreported.
            tracing::info!(
                character_id = character.0,
                "join refused: the instance is shutting down"
            );
            self.refuse_join(character, tcp_out);
            return;
        }
        if self.by_character.contains_key(&character) {
            // World admits a character again only after the previous player's leave report,
            // which follows its removal: a bug.
            tracing::error!(
                character_id = character.0,
                admission = admission.admission.get(),
                "join of a character that is already in the instance refused"
            );
            self.refuse_join(character, tcp_out);
            return;
        }
        let actor_id = match self.actor_ids.allocate() {
            Ok(id) => id,
            Err(error) => {
                tracing::error!(character_id = character.0, %error, "join refused");
                self.refuse_join(character, tcp_out);
                return;
            }
        };
        let session_slot = match self.session_slots.allocate() {
            Ok(slot) => slot,
            Err(error) => {
                tracing::error!(character_id = character.0, %error, "join refused");
                self.refuse_join(character, tcp_out);
                return;
            }
        };
        let ids = EntryIds {
            actor_id,
            session_idx: session_slot,
            start_time_s,
            now_unix_s: self.unix_s(),
        };
        // The running events as the director last told them: a castle war shows in 0x35 (P9-492).
        let running = self
            .zone
            .as_ref()
            .map_or(&[][..], |zone| zone.event_status.as_slice());
        // A death match or Snowball War room announces its mode and set (C8 sweep).
        let events = self
            .session
            .events
            .with_running(running)
            .with_room(self.room_mode());
        let (player, burst) = match tcp_session::enter(
            &admission,
            session_key,
            ids,
            events,
            &self.session,
            &self.def,
        ) {
            Ok(entered) => entered,
            Err(error) => {
                tracing::error!(character_id = character.0, %error, "join refused");
                self.session_slots.release(session_slot);
                self.refuse_join(character, tcp_out);
                return;
            }
        };
        // Phase 4 Task 9: before World's admission passes on, so a refusal reports `NotLoaded`.
        if !self.may_hold(character, &player.inventory) {
            self.session_slots.release(session_slot);
            self.refuse_join(character, tcp_out);
            return;
        }
        let handed = admission.hand_over();
        let admission_id = handed.admission;
        let movement = self.session.movement;
        let mut placed = InstancePlayer::placed(
            player,
            admission_id,
            Some(PlayerConn {
                tcp: tcp_out,
                outbox: burst,
                leave: handed.leave.fenced_by(self.persist.clone()),
                session_slot,
                udp: None,
                joined_at: now,
                next_save_at: now.checked_add(self.save_interval).unwrap_or(now),
            }),
            now,
            &movement,
        );
        placed.last_premium_switch_at = handed.last_premium_switch;
        placed.last_job_change_at = handed.last_job_change;
        // An upgrade captcha owed in an earlier stay is still owed (K324).
        placed.upgrade_tally =
            crate::upgrade::tally::UpgradeTally::counted(handed.upgrades_counted);
        // So is a captcha it left open, asked again once the client has joined (G-P8-60).
        placed.captcha_owed = handed.captcha_owed;
        // And the count of the gathering captcha (F 17072): a zone change or a new login does not start it again.
        placed.gathering.gathered_since_captcha = handed.gathered_counted;
        if handed.is_fresh_entry {
            placed.sign_in_pace.entered_fresh();
        }
        // Gathering waits after a channel change too (Phase 5 Task 15b).
        placed.gathering.channel_change_at = handed.last_channel_change;
        placed.quest_resets = handed.quest_resets;
        let logged_out_at = placed.player.logged_out_at;
        let inserted = self.insert_player(placed, now);
        match inserted {
            Ok(id) => {
                tracing::info!(
                    character_id = character.0,
                    admission = admission_id.get(),
                    actor_id = actor_id.get(),
                    session_idx = session_slot,
                    "player entered the instance"
                );
                self.jail_entered(character, logged_out_at);
                self.settle_loaded_quests(id);
                // A quest may have run out, or the day of the reset passed, while the player was away.
                self.quest_times(id);
            }
            // Checked above; nothing ran in between. Should it happen, the dropped leave reporter
            // reports the admission (`Failed`).
            Err(error) => tracing::error!(character_id = character.0, %error, "join refused"),
        }
    }

    /// Answers the development command of input `input` (apply phase).
    pub(super) fn dev_reply(&mut self, input: InputIndex) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::DevSendPosition(_))) {
            return;
        }
        let Some(InstanceInput::DevSendPosition(dev)) = slot.take() else {
            return;
        };
        let outcome = match self
            .player_id(dev.character)
            .and_then(|id| self.players.get(id))
        {
            None => DevSendOutcome::NotHere,
            Some(placed) if placed.conn.is_none() => DevSendOutcome::NoConnection,
            Some(placed) => {
                tracing::info!(
                    character_id = dev.character.0,
                    candidate = dev.candidate.name(),
                    selector = dev.selector,
                    "development correction candidate queued"
                );
                DevSendOutcome::Sent {
                    actor_id: placed.player.actor_id.get(),
                }
            }
        };
        // The command may have given up waiting (timeout): nothing to answer then.
        let _ = dev.reply.send(outcome);
    }

    /// Answers the observer question of input `input` (apply phase; nothing changes): the
    /// characters whose players see the asked character's pawn now.
    pub(super) fn observers_reply(&mut self, input: InputIndex) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::ObserversOf(_))) {
            return;
        }
        let Some(InstanceInput::ObserversOf(ask)) = slot.take() else {
            return;
        };
        let answer = self.player_id(ask.character).and_then(|id| {
            let observers = self.observers()?;
            Some(
                observers
                    .observers_of(UnitRef::Player(id))
                    .iter()
                    .filter_map(|viewer| self.players.get(*viewer))
                    .map(|viewer| viewer.player.character)
                    .collect(),
            )
        });
        // The asker may have given up waiting (timeout): nothing to answer then.
        let _ = ask.reply.send(answer);
    }

    /// Answers a zone login the instance does not take with s2c 0x01 refused, then closes the
    /// connection (both in the replicate phase). The caller drops the admission, whose guard reports
    /// `NotLoaded` to World (K94 P10).
    fn refuse_join(&mut self, character: CharacterId, tcp: TcpSender) {
        self.closing.push(Closing {
            character,
            tcp,
            outbox: vec![login_refused()],
            close: true,
        });
    }

    /// Takes the UDP connection of input `input` as its player's session (apply phase). The
    /// attach must name the player's current admission; otherwise, or when the instance serves no
    /// UDP, the endpoint is told to close the link. A newer attach replaces the session.
    pub(super) fn attach_udp(&mut self, input: InputIndex) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::UdpAttach(_))) {
            return;
        }
        let Some(InstanceInput::UdpAttach(attach)) = slot.take() else {
            return;
        };
        let crate::instance::UdpAttach {
            character,
            admission,
            link,
            addr,
            conn,
            out,
        } = *attach;
        let out = outbound(out, self.id);
        let refuse = |why: &'static str| {
            tracing::info!(character_id = character.0, link = link.0, %addr, why, "udp attach refused");
            let _ = out.try_push(OutboundDatagram::Close { link });
        };
        let Some(zone) = self.zone.as_deref() else {
            refuse("the instance serves no UDP (no zone set up)");
            return;
        };
        let Some(id) = self.by_character.get(&character).copied() else {
            refuse("the character is not in the instance");
            return;
        };
        let current = self
            .players
            .get(id)
            .is_some_and(|p| p.admission == admission && p.conn.is_some());
        if !current {
            refuse("not the player's current admission");
            return;
        }
        let wire = self.session.wire.tap(Peer::Character(character.0));
        let mut session = match UdpSession::attach(character, link, conn, out.clone(), zone, wire) {
            Ok(session) => session,
            Err(error) => {
                tracing::error!(character_id = character.0, %error, "udp session not started");
                let _ = out.try_push(OutboundDatagram::Close { link });
                return;
            }
        };
        for row in &self.session.content.client_rows {
            session.queue_client_row(row);
        }
        let old = self
            .players
            .get_mut(id)
            .and_then(|p| p.conn.as_mut())
            .and_then(|c| c.udp.replace(Box::new(session)));
        if let Some(old) = old {
            self.end_session(&old, true);
        }
        // The lists the client asks for after its join name the quests by these ids.
        self.learn_quests(id);
        // A new client connection sees nothing yet: it views once its join is written.
        self.reset_viewer(id);
        tracing::info!(
            character_id = character.0,
            link = link.0,
            "udp session attached; welcome sent"
        );
    }

    /// Feeds the datagram of input `input` to its player's UDP session (apply phase). The first
    /// `AuthorizeEnterGame` of the session queues Task 23's 0x31 on the player's TCP connection.
    pub(super) fn udp_datagram(&mut self, input: InputIndex, now: Instant) {
        let Some(Some(InstanceInput::Udp {
            character,
            link,
            client_id,
            datagram,
        })) = self.inputs.get(input.get())
        else {
            return;
        };
        let (character, link, client_id) = (*character, *link, *client_id);
        // A panic while the datagram is applied names the character (G-P8-30).
        let _handling = crate::instance::Handling::of(character);
        let datagram = datagram.clone();
        let Some(id) = self.by_character.get(&character).copied() else {
            return;
        };
        let Some(zone) = self.zone.as_deref_mut() else {
            return;
        };
        let Some(record) = self.players.get_mut(id) else {
            return;
        };
        let player = &record.player;
        let Some(conn) = record.conn.as_mut() else {
            return;
        };
        let Some(session) = conn.udp.as_mut() else {
            return;
        };
        if session.link() != link {
            // A late datagram of a replaced link.
            return;
        }
        session.set_client_id(client_id);
        let mut rpcs = Vec::new();
        let mut gm_claim = None;
        let mut is_ready = false;
        let ended = match session.on_datagram(&datagram, now, player, zone) {
            Ok(received) => {
                for violation in &received.violations {
                    self.policy.note(violation, now);
                    self.violations.record(violation, now);
                }
                if received.skipped_calls > 0 {
                    tracing::debug!(
                        character_id = character.0,
                        calls = received.skipped_calls,
                        "client calls over the limit skipped"
                    );
                    let violation = Violation {
                        kind: ViolationKind::FloodRate,
                        severity: Severity::Medium,
                        context: ViolationContext {
                            character: Some(character),
                            opcode: None,
                            detail: "more client calls than the limit allows",
                        },
                    };
                    self.policy.note(&violation, now);
                    self.violations.record(&violation, now);
                }
                for refusal in &received.refusals {
                    self.policy.note_refusal(refusal, character, now);
                }
                gm_claim = received.gm_claim;
                session.record_refusals(&received.refusals, now, self.violations.counters());
                // The datagram's requests go through the inbound seam once the session is done
                // with it (`instance::inbound`).
                rpcs = received.rpcs;
                is_ready = received.enter_game_authorized;
                if received.enter_game_authorized {
                    // Task 23: the 0x31 follows the UDP AuthorizeEnterGame, once per session.
                    match player.inventory_sync() {
                        Ok(sync) => conn.outbox.push(TcpMessage::InventoryFullSync(sync)),
                        Err(error) => {
                            tracing::error!(character_id = character.0, %error, "0x31 not sent");
                        }
                    }
                }
                None
            }
            Err(error) => {
                if error.is_client_fault()
                    && let SessionError::Conn(refused) = &error
                {
                    let (kind, detail) = conn_violation(refused);
                    let violation = Violation {
                        kind,
                        ..client_violation(character, detail)
                    };
                    // The ladder sees it like every other violation (P9-449).
                    self.policy.note(&violation, now);
                    self.violations.record(&violation, now);
                }
                tracing::info!(character_id = character.0, link = link.0, %error, "udp session closed");
                let mut ended = conn.udp.take();
                // K403 (3): a link closed for the client's own fault hears why first.
                if error.is_client_fault()
                    && let Some(session) = ended.as_deref_mut()
                {
                    session.say_security_violation(now);
                }
                ended
            }
        };
        if !rpcs.is_empty() {
            self.dispatch_rpcs(id, rpcs, now);
        }
        if is_ready {
            self.jail_ready(character);
        }
        if let Some(claims_gm) = gm_claim {
            self.judge_gm_claim(id, claims_gm);
        }
        if let Some(session) = ended {
            self.end_session(&session, true);
        }
    }

    /// The items or the gold of `player` changed ([`Effect::InventoryChanged`]): the carried weight
    /// follows (K99), and when it moved the player's s2c 0x12 is pushed in the same apply pass
    /// (Task 19). The records of the change itself are its notice's ([`crate::item::notice`]); the
    /// gold record is Task 23's.
    pub(super) fn inventory_changed(
        &mut self,
        player: PlayerId,
        changes: &[crate::item::SlotChange],
        gold: Option<ro_util::Gold>,
    ) {
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        let before = placed.player.weight.carried;
        match placed
            .player
            .inventory
            .total_weight(items)
            .ok()
            .and_then(|weight| i32::try_from(weight).ok())
        {
            Some(weight) => placed.player.weight.carried = weight,
            None => tracing::error!(
                character_id = placed.player.character.0,
                "carried weight not computed after an inventory change"
            ),
        }
        if placed.player.weight.carried != before {
            match placed.player.weight_update() {
                Ok(update) => {
                    let msg = TcpMessage::ItemWeightUpdate(update);
                    if let Some(conn) = placed.conn.as_mut() {
                        conn.outbox.push(msg);
                    }
                }
                Err(error) => tracing::error!(
                    character_id = placed.player.character.0,
                    %error,
                    "weight push not written"
                ),
            }
        }
        tracing::debug!(
            character_id = placed.player.character.0,
            slots = changes.len(),
            gold = gold.map(|g| g.0),
            carried_weight = placed.player.weight.carried,
            "inventory changed"
        );
    }

    /// Replaces a player's skill bar (RPC 304, [`Effect::SetShortcuts`]); the next save stores it.
    pub(super) fn set_shortcuts(&mut self, id: PlayerId, shortcuts: Vec<SkillShortcut>) {
        if let Some(placed) = self.players.get_mut(id) {
            tracing::debug!(
                character_id = placed.player.character.0,
                entries = shortcuts.len(),
                "skill bar replaced"
            );
            placed.player.skill_bar = shortcuts;
        }
    }
}
