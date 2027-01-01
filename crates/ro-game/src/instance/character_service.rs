//! The character services in the instance (Phase 4 Task 34, [`crate::character_service`]; apply phase):
//! the requests, their transactions and what follows a commit.

use std::sync::Arc;
use std::time::Instant;

use glam::{IVec3, Vec3};
use ro_content::creation::default_appearance;
use ro_content::{Content, MagicId, Nation, PlayerClass, Race};
use ro_protocol::ue::ObjectRef;
use ro_util::{ItemId, ZoneId};

use super::input::LeaveReason;
use super::player_record::Destination;
use super::{Instance, InstancePlayer};
use crate::buff::BuffEnd;
use crate::character_service::codes::{
    BattlePointCode, JobCode, NameCode, NationCode, RaceCode, SkillTransferCode,
};
use crate::character_service::plan::{self, Planned};
use crate::character_service::records::{COUPON_REFUSED, ServiceCall};
use crate::character_service::{
    CharacterRequest, CharacterService, NATION_CHANGE_SESSION_END, job,
};
use crate::death::DeathCall;
use crate::gm::character::Identity;
use crate::gm::is_full_gm;
use crate::item::service::admitted;
use crate::item::{ItemCall, TxnNotice};
use crate::magic::type9::StealthEnd;
use crate::player::Player;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};
use crate::world::ChannelNo;

/// A nation change whose player is to leave (K411 (13)): the nation it left, the one it has now and when its session
/// ends. A paid change of its own account, or its clan's whole change (K423 (6)), which World follows with the leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NationLeft {
    /// The nation before the change.
    pub(super) from: Nation,
    /// The nation after it. A clan's change leaves the player's own nation as it was in memory: it leaves first.
    pub(super) to: Nation,
    /// When the session ends ([`NATION_CHANGE_SESSION_END`] after the result).
    pub(super) ends_at: Instant,
}

/// Puts the place a save writes of `player` at `zone`, `position` (K411 (12)): its own, or inside a room the place
/// it came from, which a save writes instead. The channel is the zone's first, or none for a room's return.
fn move_saved_place(player: &mut Player, zone: ZoneId, position: Vec3) {
    match player.room.as_mut() {
        Some(seat) => {
            seat.home.zone = zone;
            seat.home.channel = None;
            seat.home.place.position = position;
        }
        None => {
            player.zone = zone;
            player.channel = ChannelNo::FIRST.get();
            player.unit.position = position;
        }
    }
}

/// K411 (12): `player`, which left the nation `left.from` for `left.to` and leaves the instance, is saved in Dorion at
/// the town of `left.to` when the place its save writes (the issued transfer's `destination`, else where it stands) is
/// a map of `left.from`, as the database put the account's other characters there; the destination is dropped then.
/// Whatever way it leaves (review instance-1), and after its clan's change too (K423 (6)).
pub(super) fn leave_old_nation_map(
    content: &Content,
    player: &mut Player,
    left: NationLeft,
    destination: &mut Option<Destination>,
) {
    let Some(exit) = plan::nation_map_exit(content, left.from, left.to) else {
        return;
    };
    let saved_in = destination.map_or_else(
        || {
            player
                .room
                .as_ref()
                .map_or(player.zone, |seat| seat.home.zone)
        },
        |to| to.zone,
    );
    if !exit.zones.contains(&saved_in.0) {
        return;
    }
    *destination = None;
    let position = IVec3::from_array(exit.position).as_vec3();
    move_saved_place(player, ZoneId(exit.zone), position);
}

/// The job change to `to` (`None`: no class), or the result that refuses it.
fn plan_job(
    placed: &InstancePlayer,
    content: &Content,
    to: Option<PlayerClass>,
    now: Instant,
) -> Result<Planned, ServiceCall> {
    let planned = match to {
        _ if admitted(placed, now).is_err() => Err(JobCode::Busy),
        Some(to) => plan::job(&placed.player, content, to, placed.last_job_change_at, now),
        None => Err(JobCode::Failed),
    };
    planned.map_err(|code| placed.player.job_result(code))
}

impl Instance {
    /// Apply phase: one character service request of player `id`.
    pub(super) fn on_character_request(&mut self, id: PlayerId, request: CharacterRequest) {
        let content = Arc::clone(&self.session.content);
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let ready = admitted(placed, now).is_ok();
        let planned = match request {
            CharacterRequest::Name(to) => if ready {
                plan::name(player, &content, to.as_deref())
            } else {
                Err(NameCode::Busy)
            }
            .map_err(|code| player.name_result(code, None)),
            CharacterRequest::Nation(p) => if ready {
                plan::nation(
                    player,
                    &content,
                    p.new_character_nation.unwrap_or(Nation::All),
                )
            } else {
                Err(NationCode::Busy)
            }
            .map_err(|code| player.nation_result(code, None)),
            CharacterRequest::Race(p) => if ready {
                // An absent enum parameter is 0 (the engine does not send a zero parameter).
                let to = p.new_character_race.unwrap_or(Race::HumanWarriorFemale);
                plan::race(player, &content, to)
            } else {
                Err(RaceCode::Busy)
            }
            .map_err(|code| player.race_result(code, None)),
            CharacterRequest::JobIndex(index) => {
                let to = job::class_of_button(player.class, index);
                plan_job(placed, &content, to, now)
            }
            CharacterRequest::JobClass(p) => plan_job(placed, &content, p.new_character_class, now),
            CharacterRequest::SkillTransfer => {
                self.recover_skills(id, ready);
                return;
            }
            CharacterRequest::BuyBattlePoints { package, target } => {
                self.buy_battle_points(id, package, target.as_ref(), ready);
                return;
            }
            CharacterRequest::Coupon(p) => {
                let item = ItemId(p.item_id.unwrap_or(0));
                self.use_coupon(id, item, p.itemslot.unwrap_or(0), ready);
                return;
            }
            CharacterRequest::ReloadPremium(target) => {
                self.reload_premium(id, target.as_ref());
                return;
            }
        };
        match planned {
            Ok(planned) => self.start_service(id, planned),
            Err(refusal) => {
                tracing::debug!(?id, rpc = refusal.name(), "character service refused");
                self.queue_item_call(id, ItemCall::CharacterService(Box::new(refusal)));
            }
        }
    }

    fn start_service(&mut self, id: PlayerId, planned: Planned) {
        self.service_started(id);
        let notice = TxnNotice::CharacterService(Box::new(planned.service));
        self.start_noticed_txn(id, planned.txn, notice);
    }

    /// `Server_BuyBattlePoints` (K220 (1)). The transaction takes the gold and writes the points only
    /// where the database holds 0 of them, so the save before it brings what memory lost since the last
    /// one. A save beside it adds a difference and takes nothing away ([`crate::player::points`]).
    fn buy_battle_points(
        &mut self,
        id: PlayerId,
        package: i32,
        target: Option<&ObjectRef>,
        ready: bool,
    ) {
        let content = Arc::clone(&self.session.content);
        let for_another = target
            .filter(|pawn| pawn.net_guid != ObjectRef::new(0).net_guid)
            .is_some_and(|pawn| self.player_of_pawn(pawn) != Some(id));
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let price = plan::package_price(&content, package);
        // The client's window sends one of the three packages and no player (R-SEC-3).
        let impossible = if price.is_none() {
            Some("battle point purchase names an unknown package")
        } else if for_another {
            Some("battle point purchase names another player")
        } else {
            None
        };
        let planned = match price {
            None => Err(BattlePointCode::NoPackage),
            Some(_) if for_another => Err(BattlePointCode::NoPackage),
            Some(_) if !ready => Err(BattlePointCode::Busy),
            Some(price) => plan::battle_points(player, &content, package, price),
        };
        match planned {
            Ok(planned) => {
                self.save_progression(id);
                self.start_service(id, planned);
            }
            Err(code) => {
                tracing::debug!(?id, package, ?code, "battle point purchase refused");
                let refusal = player.battle_points_result(code, price);
                if let Some(detail) = impossible {
                    let kind = ViolationKind::UnexpectedMessage;
                    self.record_client_violation(id, kind, Severity::Low, detail);
                }
                self.queue_item_call(id, ItemCall::CharacterService(Box::new(refusal)));
            }
        }
    }

    /// `Server_CharacterSkillTransferRequest` (K232 (1)): the Skill Recovery Scroll. `ready` is false while
    /// another exchange, a trade or a zone transfer is under way, so a second request in the same tick finds
    /// the first one waiting, and a nation change is either done or not begun.
    fn recover_skills(&mut self, id: PlayerId, ready: bool) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let planned = if ready {
            plan::skill_transfer(player, &content)
        } else {
            Err(SkillTransferCode::Busy)
        };
        match planned {
            Ok(planned) => self.start_service(id, planned),
            Err(code) => {
                tracing::debug!(?id, ?code, "skill recovery refused");
                let refusal = player.skill_transfer_result(code);
                self.queue_item_call(id, ItemCall::CharacterService(Box::new(refusal)));
                self.service_line(id, code.text(), false);
            }
        }
    }

    /// `Server_ExchangePremiumCoupon`. While its transaction waits, no save writes the premiums
    /// (`Player::premium_write_pending`).
    fn use_coupon(&mut self, id: PlayerId, item: ItemId, slot: i32, ready: bool) {
        let content = Arc::clone(&self.session.content);
        let now_s = self.unix_s();
        let planned = self
            .players
            .get(id)
            .filter(|_| ready)
            .and_then(|placed| plan::coupon(&placed.player, &content, item, slot, now_s));
        let Some(planned) = planned else {
            self.service_line(id, COUPON_REFUSED, false);
            return;
        };
        self.start_service(id, planned);
    }

    /// After the commit of `service`: memory follows, then the client's result. The item records went
    /// first (`TxnNotice::applied`).
    pub(super) fn service_committed(&mut self, id: PlayerId, service: &CharacterService) {
        match service {
            CharacterService::Name { to, .. } => {
                if let Some(placed) = self.players.get_mut(id) {
                    let old_name = std::mem::replace(&mut placed.player.name, to.clone());
                    tracing::info!(
                        character_id = placed.player.character.0,
                        old_name,
                        new_name = to,
                        "name changed"
                    );
                }
            }
            CharacterService::Nation { to, .. } => {
                let from = self.players.get(id).map(|placed| placed.player.nation);
                self.apply_identity(id, *to);
                self.end_session_later(id, from);
            }
            CharacterService::Race { to, .. } => {
                // K411 (14): the look is the default one, before the resync shows the new race.
                self.reset_appearance(id, to.race);
                self.apply_identity(id, *to);
                // The transaction wrote the race alone: the look is saved now, not at the next periodic save, so a
                // stop in between never leaves the new race with the old race's look (R-ARCH-7; review
                // r2-persistence-4).
                self.save_progression(id);
            }
            CharacterService::Job { to } => self.job_changed(id, *to),
            // The rows went with the transaction, and the list with its commit.
            CharacterService::SkillTransfer { moved } => {
                tracing::info!(?id, moved, "quest skills moved to the present nation");
                self.service_line(id, SkillTransferCode::Done.text(), true);
            }
            CharacterService::Coupon {
                kind,
                seconds,
                now_s,
            } => self.premium_bought(id, *kind, *seconds, *now_s),
            CharacterService::BattlePoints { points, cost, .. } => {
                if let Some(placed) = self.players.get_mut(id) {
                    // The economy log holds the gold only (review M-3).
                    tracing::info!(
                        character_id = placed.player.character.0,
                        points,
                        price = cost.0,
                        "battle points bought"
                    );
                    // A kill while the purchase waited has moved them already.
                    placed.player.credit_battle_points(*points, 0);
                    let shown = DeathCall::LoyaltyChange(placed.player.loyalty_change());
                    self.queue_death_call(id, shown);
                }
            }
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let result = match service {
            CharacterService::Name { used, .. } => player.name_result(NameCode::Done, Some(*used)),
            CharacterService::Nation { used, .. } => {
                player.nation_result(NationCode::Done, Some(*used))
            }
            CharacterService::Race { used, .. } => player.race_result(RaceCode::Done, Some(*used)),
            CharacterService::Job { .. } => player.job_result(JobCode::Done),
            CharacterService::SkillTransfer { .. } => {
                player.skill_transfer_result(SkillTransferCode::Done)
            }
            CharacterService::BattlePoints { cost, .. } => {
                player.battle_points_result(BattlePointCode::Done, Some(*cost))
            }
            CharacterService::Coupon { .. } => return,
        };
        if matches!(
            service,
            CharacterService::Name { .. } | CharacterService::Nation { .. }
        ) {
            let changed = crate::world::PlayerChanged {
                character: player.character,
                name: player.name.clone(),
                nation: i32::from(u8::from(player.nation)),
            };
            self.session.transfers.player_changed(changed);
            self.clan_member_changed(id);
        }
        self.queue_item_call(id, ItemCall::CharacterService(Box::new(result)));
    }

    /// K411 (13): the session of player `id`, which left the nation `from`, ends [`NATION_CHANGE_SESSION_END`] from
    /// now. A second change meanwhile keeps the first end and the first nation.
    fn end_session_later(&mut self, id: PlayerId, from: Option<Nation>) {
        let now = self.tick_at;
        let ends_at = now.checked_add(NATION_CHANGE_SESSION_END).unwrap_or(now);
        if let (Some(from), Some(placed)) = (from, self.players.get_mut(id))
            && placed.nation_left.is_none()
        {
            let to = placed.player.nation;
            placed.nation_left = Some(NationLeft { from, to, ends_at });
        }
    }

    /// K423 (6), K391 (2): the clan of the player of `character` and `admission` moved to the other nation. World has
    /// ended its login session and drops it right after: its leave saves it in Dorion when it stands on a map of the
    /// nation left ([`leave_old_nation_map`]), as the database put the clan's other characters there. A nation change
    /// of its own waiting for its end keeps its nations. Nothing when the player is another admission or not here.
    pub(super) fn clan_nation_changed(
        &mut self,
        character: ro_util::CharacterId,
        admission: crate::world::AdmissionId,
    ) {
        let now = self.tick_at;
        let ends_at = now.checked_add(NATION_CHANGE_SESSION_END).unwrap_or(now);
        let placed = self
            .player_id(character)
            .and_then(|id| self.players.get_mut(id))
            .filter(|placed| placed.admission == admission);
        let Some(placed) = placed else {
            return;
        };
        if placed.nation_left.is_some() {
            return;
        }
        let Some((from, to)) =
            crate::social::clan::other_nation(i32::from(u8::from(placed.player.nation)))
        else {
            return;
        };
        placed.nation_left = Some(NationLeft { from, to, ends_at });
    }

    /// After apply: the sessions whose nation change was [`NATION_CHANGE_SESSION_END`] ago end (K411 (13), F 31136).
    /// A player whose exchange still waits for its commit leaves once it is answered.
    pub(super) fn end_sessions_after_nation_change(&mut self, now: Instant) {
        let due: Vec<(PlayerId, Nation)> = self
            .players
            .iter()
            .filter_map(|(id, placed)| {
                let left = placed.nation_left?;
                let is_due = left.ends_at <= now && !placed.player.has_pending_txn();
                is_due.then_some((id, left.from))
            })
            .collect();
        for (id, from) in due {
            self.end_session_after_nation_change(id, from);
        }
    }

    /// Ends the session of player `id`, which left the nation `from`: it leaves as a kick, so World ends its login
    /// session and the client returns to the login screen (K411 (13)); the leave saves it in Dorion when it stands on
    /// a map of `from` (K411 (12), [`leave_old_nation_map`]).
    fn end_session_after_nation_change(&mut self, id: PlayerId, from: Nation) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        tracing::info!(
            character_id = placed.player.character.0,
            from = u8::from(from),
            "the session ends after a nation change"
        );
        self.remove_player(id, LeaveReason::Kicked);
    }

    /// K411 (14): player `id`'s look becomes the default one of `race`; the caller asks for the save that writes it.
    fn reset_appearance(&mut self, id: PlayerId, race: Race) {
        let content = Arc::clone(&self.session.content);
        if let Some(placed) = self.players.get_mut(id) {
            let player = &mut placed.player;
            player.appearance = default_appearance(race, &content.appearance, &player.appearance);
        }
    }

    /// The new class with what goes with the old one ([`Self::apply_identity`]); the wait to the next job
    /// change starts. The gear stays on, also where it asks for a stat the character no longer has
    /// (`guessed`, K208).
    fn job_changed(&mut self, id: PlayerId, to: Identity) {
        let now = self.tick_at;
        if let Some(placed) = self.players.get_mut(id) {
            placed.last_job_change_at = Some(now);
            if let Some(conn) = placed.conn.as_mut() {
                conn.leave.job_changed(now);
            }
        }
        self.apply_identity(id, to);
    }

    /// The effects the character's own class skills put on it end with the class (K208, `guessed`): buffs,
    /// steps over time, a stealth, a detection. The ones of items and premiums, and what others cast on
    /// it, stay.
    pub(super) fn end_class_effects(&mut self, id: PlayerId) {
        let content = Arc::clone(&self.session.content);
        let unit = UnitRef::Player(id);
        let of_class = |magic: MagicId| {
            let def = content.magic.get(magic);
            def.is_some_and(|def| def.base.class.is_some())
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        // The speed buff a ride set aside, too (Phase 4 Task 13).
        placed
            .player
            .animals
            .speed_aside
            .take_if(|buff| buff.caster == unit && of_class(buff.magic));
        let state = &mut placed.player.unit;
        state
            .combat
            .over_time
            .retain(|slot| slot.owner != unit || !of_class(slot.magic));
        let stealth = state.combat.stealth.is_some_and(|s| of_class(s.magic));
        let detection = state.combat.detection.is_some_and(|d| of_class(d.magic));
        let ended: Vec<_> = state
            .buffs
            .iter()
            .filter(|buff| buff.caster == unit && of_class(buff.magic))
            .map(|buff| (buff.kind, buff.magic))
            .collect();
        for (kind, magic) in ended {
            self.remove_buff(unit, kind, magic, BuffEnd::JobChanged);
        }
        if stealth {
            self.end_stealth(unit, StealthEnd::JobChanged);
        }
        if detection {
            self.end_detection(unit);
        }
    }

    /// `Server_ReloadPremiumFromDB` of a full GM: the client of the player `target` is shown its
    /// premiums again. Memory is the current copy while the player is in the game (K171), so the
    /// database holds nothing newer (`guessed`: the official server reads it).
    fn reload_premium(&mut self, id: PlayerId, target: Option<&ObjectRef>) {
        let allowed = self
            .players
            .get(id)
            .is_some_and(|p| is_full_gm(p.player.authority));
        let target = target.and_then(|pawn| self.player_of_pawn(pawn));
        match target {
            Some(target) if allowed => self.show_premiums(target),
            _ => tracing::debug!(?id, allowed, "premium reload refused"),
        }
    }
}
