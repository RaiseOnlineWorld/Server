//! The instance's record of a placed player: the player entity, its zone connection, and the
//! bookkeeping of its leave, transfer and final save.

use super::input::LeaveReason;
use super::items::{Leaving, TxnReply};
use super::visibility::PlayerInterest;
use crate::interest::VisibleSet;
use crate::movement::{AcceptedMove, MoveHistory, MovementConfig};
use crate::persist::PersistJob;
use crate::player::{Player, PlayerActorIds};
use crate::unit::{AsUnit, Unit, UnitRef};
use crate::world::{AdmissionId, ChannelNo, LeaveReporter};
use crate::zone::udp_join::UdpSession;
use glam::Vec3;
use ro_net_tcp::TcpSender;
use ro_protocol::TcpMessage;
use ro_util::{CharacterId, ZoneId};
use std::collections::{HashSet, VecDeque};
use std::time::Instant;

/// A snapshot under way whose commit the instance has to hear of.
#[derive(Debug)]
pub(super) struct SaveWord {
    /// The last removal of premiums it carries (Phase 4 Task 14).
    pub(super) premium_removal: Option<u64>,
    /// The versions of the quests it carries (Phase 5 Task 8).
    pub(super) quests: crate::quest::log::QuestCarry,
    /// The writer's word; closed without one when the snapshot was replaced or dropped.
    pub(super) committed: tokio::sync::oneshot::Receiver<ro_db::SaveReport>,
}

/// A player inside an instance: the player entity (Task 23) and its zone session.
#[derive(Debug)]
pub struct InstancePlayer {
    /// The player entity: canonical state of the character (R-ARCH-4).
    pub player: Player,
    /// The admission the player came in with; a leave must name it.
    pub admission: AdmissionId,
    /// The zone connection; `None` only for a player added by test support
    /// ([`Instance::add_player`]), which was never loaded through an admission and is therefore
    /// never saved (K94 P10).
    pub(super) conn: Option<PlayerConn>,
    /// The speed check's anchor (K94 P7): seeded where and when the player entered.
    pub(super) speed_anchor: AcceptedMove,
    /// The player's accepted moves since its last placement (G-P2-11 b).
    pub(super) move_history: MoveHistory,
    /// When the player was last corrected (R-04): corrections are rate-limited per player.
    pub(super) last_correction_at: Option<Instant>,
    /// How many server-side position sets the player had (Task 22 review I-5): client-move effects
    /// computed at an older epoch are dropped in apply.
    pub(super) placement_epoch: u64,
    /// When an unjudged move of this player was last logged (one line per second).
    pub(super) unjudged_move_logged: Option<Instant>,
    /// The player's helper runs (Phase 4 Task 33, [`crate::helper`]); it ends with the stay.
    pub(super) helper_run: Option<crate::helper::HelperRun>,
    /// The pace of its helper requests ([`crate::helper::pace`]).
    pub(super) helper_pace: crate::helper::HelperPace,
    /// The pace of its daily sign-in requests ([`crate::daily::sign_in`], Phase 7 Task 27).
    pub(super) sign_in_pace: crate::daily::sign_in::SignInPace,
    /// The rates of the bonus events the player was last told of (Phase 7 Task 24).
    pub(super) told_rates: crate::gain::AreaRates,
    /// The client turned its experience gain off (`Server_SetDisableXPGain`, Phase 3 Task 27).
    pub(super) xp_gain_disabled: bool,
    /// The kinds of skill the client disabled on the player (`Server_SetDisabledSkillUsage`; no
    /// Phase 3 skill reads them, registered).
    pub(super) skill_usage_disabled: Vec<ro_protocol::enums::EDisabledSkillTypes>,
    /// When the player last returned to town (Task 25): the throttle of the next request.
    pub(super) last_town_return_at: Option<Instant>,
    /// When the player's last test-shop give was taken (final review B m-6: one per
    /// [`crate::shop::test_shop::GIVE_INTERVAL`]).
    pub(super) last_test_shop_give_at: Option<Instant>,
    /// When the player's last item service started (Phase 4 Task 11c,
    /// [`crate::item::service::INTERVAL`]).
    pub(super) last_item_service_at: Option<Instant>,
    /// When an NFT costume of the player last changed its feature
    /// ([`crate::item::service::costume_rune::NFT_FEATURE_INTERVAL`]).
    pub(super) last_nft_feature_at: Option<Instant>,
    /// The walk styles the player asked for (Phase 4 Task 35).
    pub(super) walk_styles: crate::options::WalkStyles,
    /// What the player may still ask that stores something ([`crate::pace::STORED`]).
    pub(super) stored: ro_util::TokenBucket,
    /// The player is saved at the end of this tick (a level-up, a reset, a craft): once, however often
    /// it was asked for.
    pub(super) save_due: bool,
    /// The state flag (c2s 0x18) echoed last, and the pace at which the players around hear a repeated one
    /// ([`crate::pace::REPEATED_FLAGS`]).
    pub(super) echoed_flag: Option<u8>,
    pub(super) repeated_flags: ro_util::TokenBucket,
    /// The appearance mirrors the player asked for (Phase 4 Task 20).
    pub(super) mirrors: crate::appearance::Mirrors,
    /// When the player last showed an item in the chat (Phase 4 Task 35).
    pub(super) last_item_link_at: Option<Instant>,
    /// When the player last asked to see another one's equipment (Phase 8 Task 35).
    pub(super) last_equipment_look_at: Option<Instant>,
    /// Which change of its punishments the player has (Phase 6 Task 19); 0: those it was loaded with.
    pub(super) punished_version: u64,
    /// Whether this client was told that a teleport punishment (kind 9 or 24) blocks its teleports
    /// (`Client_TeleportBlockStatusRep(true)`, K365 (4)); false at the join, since the pawn is new.
    pub(super) teleport_punishment_told: bool,
    /// The protection whose password is being checked off the tick (Phase 4 Task 11c): one at a time.
    pub(super) seal_check: Option<super::item_service::AwaitedSeal>,
    /// The Christmas present box whose pool read the desk is answering (K412 (3)): one at a time.
    pub(super) pool_draw: Option<super::broken_pool::AwaitedDraw>,
    /// The stamp of the player's last upgrade attempt, in whole seconds of the server's clock: the next
    /// one waits until the second after it (Phase 4 Task 11b, `udp.upgrade.cooldown_s`).
    pub(super) last_upgrade_s: Option<i64>,
    /// The upgrade attempts since the last solved upgrade captcha, an earlier stay's included (K324,
    /// [`crate::upgrade::tally`]).
    pub(super) upgrade_tally: crate::upgrade::tally::UpgradeTally,
    /// The captcha the player owes from an earlier stay and that is not asked again yet (G-P8-60): the
    /// instance asks it once the client has joined.
    pub(super) captcha_owed: Option<ro_protocol::enums::ECaptchaType>,
    /// Why a GM or the admin API kicks the player (K393): told by `ClientWasKicked` just before the link closes.
    pub(super) kick_notice: Option<crate::zone::udp_join::KickNotice>,
    /// When the account last switched its premium, in an earlier stay of its login session too
    /// (Phase 4 Task 14): the cooldown of the next switch (`PremiumSwitchCooldownMs`).
    pub(super) last_premium_switch_at: Option<Instant>,
    /// When the character last changed its job, in an earlier stay of the account's login session too
    /// (Phase 4 Task 34, `JobChangeCooldownMs`).
    pub(super) last_job_change_at: Option<Instant>,
    /// What its gathering waits count from (Phase 5 Task 15b, [`crate::gathering`]).
    pub(super) gathering: crate::gathering::rules::GatherMemory,
    /// The snapshots under way whose commit the instance has to hear of, oldest first.
    pub(super) save_words: Vec<SaveWord>,
    /// The quest jobs whose answers are awaited, oldest first (Phase 5 Task 8, `quest_jobs.rs`).
    pub(super) quest_jobs: VecDeque<super::quest_jobs::AwaitedQuestJob>,
    /// The accept that waits for script time (Phase 5 Task 9a, `quest.rs`): one at a time.
    pub(super) waiting_accept: Option<super::quest::WaitingAccept>,
    /// The turn-in that is asked again (Phase 5 Task 11, `quest_turn_in.rs`): one at a time.
    pub(super) waiting_turn_in: Option<super::quest_turn_in::WaitingTurnIn>,
    /// The last daily quest resets of the character and its account (Phase 5 Task 13, `quest_time.rs`).
    pub(super) quest_resets: ro_db::QuestResets,
    /// A GM ordered a reset of the quests that waits for a save (Phase 5 Task 17, `quest_gm.rs`).
    pub(super) is_quest_reset_ordered: bool,
    /// When the player may teleport to a quest slot again (Phase 5 Task 18, `quest_slot.rs`).
    pub(super) slot_teleport_ready_at: Option<Instant>,
    /// The nation a paid nation change took the character from, and when its session ends for it (K411 (13),
    /// `character_service.rs`).
    pub(super) nation_left: Option<super::character_service::NationLeft>,
    /// The player's zone transfer under way (Phase 2 Task 27), from the accepted gate request until
    /// the player leaves or World refuses it.
    pub(super) transfer: Option<PendingTransfer>,
    /// The GM order that started the pending channel change or move, answered when World answers
    /// it (Phase 2 Task 28 fix round 1). Answered [`crate::gm::GmReply::NotHere`] when the player
    /// leaves first (`Instance::remove_player`, G-Q-73): the GM then learns it left.
    pub(super) transfer_reply: Option<tokio::sync::oneshot::Sender<crate::gm::GmReply>>,
    /// When the client's last 0x02 state was taken; the entry time before the first (K108).
    pub(super) last_movement_state: Instant,
    /// What the player sees and where it is filed in the interest grid (Task 14).
    pub(super) interest: PlayerInterest,
    /// Actor NetGUIDs given by test support to a player without a connection
    /// ([`Instance::assign_actor_ids`]), so that other connections can open its pawn.
    pub(super) test_actor_ids: Option<PlayerActorIds>,
    /// The actor ids of the instance this player asked for in a c2s 0x03/0x05 without seeing them
    /// (one violation per id, Phase 2 Task 20). It grows by one id per distinct actor refused over
    /// the player's stay (actor ids are never reused, so players that left keep their entries) and
    /// is dropped with the player; unknown ids are never added.
    pub(super) refused_actor_requests: HashSet<u64>,
    /// Development only (Phase 2 Task 29): the speed check judges against this limit in cm/s
    /// instead of the effective speed (`POST /cmd/speed_limit_override`).
    pub(super) speed_limit_override: Option<f32>,
    /// The answers of the persistence writer to this player's item transactions that are still
    /// awaited, oldest first (`items.rs`).
    pub(super) txn_replies: VecDeque<TxnReply>,
    /// The player's leave that waits for its pending exchanges (handover barrier, spec 11.4).
    pub(super) leaving: Option<Leaving>,
    /// A removal of its expired items was refused: the next ones are asked for one by one
    /// (`item_expiry.rs`).
    pub(super) expire_apart: bool,
    /// It is registered for an event, as the event service last said (Phase 7 Task 14).
    pub(super) is_registered: bool,
    /// Its registration closes the market to it (`locks_market`, K410 (8)).
    pub(super) is_market_locked: bool,
    /// It asked to end its registration, and no answer has come yet.
    pub(super) has_given_up: bool,
    /// It waits for a dungeon group, as the dungeon desk last said.
    pub(super) is_in_pool: bool,
    /// The rewards that wait for the player (Phase 7 Task 7, `rewards.rs`).
    pub(super) rewards: super::rewards::WaitingRewards,
    /// The expired items whose own removal the database refused as a conflict: not asked for again
    /// until the next entry, which loads what is stored (`item_expiry.rs`, P9-325, K171).
    pub(super) expire_refused: std::collections::BTreeSet<ro_util::ItemSerial>,
    /// The player's death until its revive (Phase 3 Task 26, [`crate::death`]).
    pub(super) death: Option<crate::death::DeathRecord>,
    /// The player's run of kills of one other player (Phase 3 Task 26, Q1,
    /// [`crate::death::pvp::KillStreak`]).
    pub(super) kill_streak: Option<crate::death::pvp::KillStreak>,
    /// The revive offer the dead player holds (Phase 3 Task 31 fix round 2,
    /// [`crate::death::skill_revive`]): one at a time, the latest wins.
    pub(super) revive_offer: Option<crate::death::skill_revive::ReviveOffer>,
    /// What the social services told of the player (Phase 6 Task 4, [`crate::social`]).
    pub(super) social: super::social::PlayerSocial,
}

impl InstancePlayer {
    /// A player placed at its unit's position at `at`: the speed anchor and the move history are
    /// seeded there (K94 P7).
    pub(super) fn placed(
        player: Player,
        admission: AdmissionId,
        conn: Option<PlayerConn>,
        at: Instant,
        movement: &MovementConfig,
    ) -> Self {
        // A character saved dead enters dead (Task 26 fix round 1, G-P3-95).
        let mut player = player;
        let death = crate::death::dead_entry(&mut player, at);
        let speed_anchor = AcceptedMove {
            position: player.unit.position,
            at,
        };
        let cap_cm_per_s = player.unit.effective_speed().cm_per_s;
        Self {
            player,
            admission,
            conn,
            speed_anchor,
            move_history: MoveHistory::new(
                movement.history_len,
                movement.history_slack,
                speed_anchor,
                cap_cm_per_s,
            ),
            last_correction_at: None,
            placement_epoch: 0,
            unjudged_move_logged: None,
            helper_run: None,
            helper_pace: crate::helper::HelperPace::default(),
            sign_in_pace: crate::daily::sign_in::SignInPace::default(),
            told_rates: crate::gain::AreaRates::default(),
            xp_gain_disabled: false,
            skill_usage_disabled: Vec::new(),
            last_town_return_at: None,
            last_test_shop_give_at: None,
            last_item_service_at: None,
            last_nft_feature_at: None,
            walk_styles: crate::options::WalkStyles::default(),
            stored: crate::pace::STORED.bucket(),
            save_due: false,
            echoed_flag: None,
            repeated_flags: crate::pace::REPEATED_FLAGS.bucket(),
            mirrors: crate::appearance::Mirrors::default(),
            last_item_link_at: None,
            last_equipment_look_at: None,
            punished_version: 0,
            teleport_punishment_told: false,
            seal_check: None,
            pool_draw: None,
            last_upgrade_s: None,
            upgrade_tally: crate::upgrade::tally::UpgradeTally::default(),
            captcha_owed: None,
            kick_notice: None,
            last_premium_switch_at: None,
            last_job_change_at: None,
            gathering: crate::gathering::rules::GatherMemory::default(),
            save_words: Vec::new(),
            quest_jobs: VecDeque::new(),
            waiting_accept: None,
            is_registered: false,
            is_market_locked: false,
            has_given_up: false,
            is_in_pool: false,
            waiting_turn_in: None,
            quest_resets: ro_db::QuestResets::default(),
            is_quest_reset_ordered: false,
            slot_teleport_ready_at: None,
            nation_left: None,
            transfer: None,
            transfer_reply: None,
            last_movement_state: at,
            interest: PlayerInterest::default(),
            test_actor_ids: None,
            refused_actor_requests: HashSet::new(),
            speed_limit_override: None,
            txn_replies: VecDeque::new(),
            leaving: None,
            expire_apart: false,
            rewards: super::rewards::WaitingRewards::default(),
            expire_refused: std::collections::BTreeSet::new(),
            death,
            kill_streak: None,
            revive_offer: None,
            social: super::social::PlayerSocial::default(),
        }
    }

    /// Whether the player is registered for an event, as the event service last said (Phase 7 Task 14).
    pub fn is_registered(&self) -> bool {
        self.is_registered
    }

    /// Whether the player's leave waits for its pending exchanges (handover barrier).
    pub fn is_leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// Whether the client turned its experience gain off (Phase 3 Task 27).
    pub fn xp_gain_disabled(&self) -> bool {
        self.xp_gain_disabled
    }

    /// Whether the client disabled the kind of skill `kind` on the player
    /// (`Server_SetDisabledSkillUsage`).
    pub fn skill_usage_disabled(&self, kind: ro_protocol::enums::EDisabledSkillTypes) -> bool {
        self.skill_usage_disabled.contains(&kind)
    }

    /// Why the player leaves, while its leave waits for its pending exchanges.
    pub(super) fn leaving_reason(&self) -> Option<LeaveReason> {
        self.leaving.map(|leaving| leaving.reason)
    }

    /// The speed limit a development override sets for the speed check, if any (Phase 2 Task 29).
    pub fn speed_limit_override(&self) -> Option<f32> {
        self.speed_limit_override
    }

    /// The NetGUIDs of the player's actors in the instance's cache, once they exist: its UDP
    /// session assigned them at its join (or test support did).
    pub(super) fn actor_ids(&self) -> Option<PlayerActorIds> {
        self.conn
            .as_ref()
            .and_then(|c| c.udp.as_deref())
            .and_then(UdpSession::actor_ids)
            .or(self.test_actor_ids)
    }

    /// What the player sees (empty while interest management is off).
    pub fn visible(&self) -> &VisibleSet {
        &self.interest.visible
    }

    /// Whether the player's client is ready to see others (interest management, Task 14).
    pub fn is_view_ready(&self) -> bool {
        self.interest.ready
    }

    /// The subjects waiting to appear to the player beyond the open budget, nearest first.
    pub fn pending_appears(&self) -> &[UnitRef] {
        &self.interest.pending
    }

    /// Where and when the current window of the speed check started (K94 P7).
    pub fn speed_anchor(&self) -> &AcceptedMove {
        &self.speed_anchor
    }

    /// When the client's last 0x02 movement state was taken (the entry time before the first).
    pub fn last_movement_state(&self) -> Instant {
        self.last_movement_state
    }

    /// The player's accepted moves since its last placement (G-P2-11 b).
    pub fn move_history(&self) -> &MoveHistory {
        &self.move_history
    }

    /// When the player was last corrected (R-04), if ever.
    pub fn last_correction_at(&self) -> Option<Instant> {
        self.last_correction_at
    }

    /// How many server-side position sets the player had (the placement epoch, Task 22).
    pub fn placement_epoch(&self) -> u64 {
        self.placement_epoch
    }

    /// When the player last returned to town (Task 25), if it did in this stay.
    pub fn last_town_return_at(&self) -> Option<Instant> {
        self.last_town_return_at
    }

    /// When the player's last item service started, if it had one in this stay (Phase 4 Task 11c).
    pub fn last_item_service_at(&self) -> Option<Instant> {
        self.last_item_service_at
    }

    /// When an NFT costume of the player last changed its feature, if one did in this stay (F 14752).
    pub fn last_nft_feature_at(&self) -> Option<Instant> {
        self.last_nft_feature_at
    }

    /// The character's last job change this server knows of, if any (Phase 4 Task 34).
    pub fn last_job_change_at(&self) -> Option<Instant> {
        self.last_job_change_at
    }

    /// The upgrade attempts since the last solved upgrade captcha (K324).
    pub fn upgrade_tally(&self) -> crate::upgrade::tally::UpgradeTally {
        self.upgrade_tally
    }

    /// The player's death, while it is dead (Phase 3 Task 26).
    pub fn death(&self) -> Option<&crate::death::DeathRecord> {
        self.death.as_ref()
    }

    /// The revive offer the dead player holds (Phase 3 Task 31 fix round 2).
    pub fn revive_offer(&self) -> Option<&crate::death::skill_revive::ReviveOffer> {
        self.revive_offer.as_ref()
    }

    /// The player's run of kills of one other player (Phase 3 Task 26).
    pub fn kill_streak(&self) -> Option<crate::death::pvp::KillStreak> {
        self.kill_streak
    }

    /// Whether the player's zone transfer is under way (Phase 2 Task 27).
    pub fn transfer_pending(&self) -> bool {
        self.transfer.is_some()
    }

    /// The spot the player's zone transfer puts it at, drawn when it started (or the GM's); `None` without a
    /// transfer, and for a channel change, which keeps the position.
    pub fn transfer_arrival(&self) -> Option<Vec3> {
        self.transfer.as_ref().and_then(|t| t.arrival)
    }

    /// The character this player plays.
    pub fn character(&self) -> CharacterId {
        self.player.character
    }

    /// When the player's next periodic save is due (`None` for a player that is never saved).
    pub fn next_save_at(&self) -> Option<Instant> {
        self.conn.as_ref().map(|c| c.next_save_at)
    }
}

impl AsUnit for InstancePlayer {
    fn unit(&self) -> &Unit {
        &self.player.unit
    }

    fn unit_mut(&mut self) -> &mut Unit {
        &mut self.player.unit
    }
}

/// The zone connection of a player.
pub(super) struct PlayerConn {
    /// The TCP connection's outbound queue; written in the replicate phase with `try_send` only.
    pub(super) tcp: TcpSender,
    /// The messages queued for the connection in this tick's apply phase, in order.
    pub(super) outbox: Vec<TcpMessage>,
    /// Reports the leave of the player's admission to World, once.
    pub(super) leave: LeaveReporter,
    /// The player's session slot (`session_idx`), freed when it leaves.
    pub(super) session_slot: u32,
    /// The player's UDP session (Task 33, `zone::udp_join`): from its `UdpAttach` until the link
    /// ends; its link is the player's current one.
    pub(super) udp: Option<Box<UdpSession>>,
    /// When the player entered (injected clock); the play time of a save counts from here.
    pub(super) joined_at: Instant,
    /// When the next periodic save is due: `save_interval` after the join, then every
    /// `save_interval`, so the players' saves are spread over the interval (K94 P13). Persistence
    /// bookkeeping, not game state.
    pub(super) next_save_at: Instant,
}

impl std::fmt::Debug for PlayerConn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerConn")
            .field("queued", &self.outbox.len())
            .field("session_slot", &self.session_slot)
            .field("udp_link", &self.udp.as_ref().map(|u| u.link()))
            .finish_non_exhaustive()
    }
}

/// A player that left in this tick's apply phase; the persist phase queues its final save, whose
/// outcome is the leave report.
pub(super) struct Departure {
    pub(super) player: Player,
    pub(super) admission: AdmissionId,
    pub(super) reason: LeaveReason,
    pub(super) leave: LeaveReporter,
    pub(super) joined_at: Instant,
    /// Where an issued zone transfer leads (Phase 2 Task 27): the final save writes it instead of
    /// the player's place, so a client that never arrives logs in at the destination.
    pub(super) destination: Option<Destination>,
}

/// A player's zone transfer under way (Phase 2 Task 27), or its channel change (Task 28), which is
/// a transfer into another channel of the player's own zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PendingTransfer {
    /// The destination zone.
    pub(super) zone: ZoneId,
    /// What the move is (Task 28 fix round 1): a channel change or a GM's channel move is refused
    /// with a log line only, a zone transfer with s2c 0x38.
    pub(super) kind: crate::world::TransferKind,
    /// The arrival spot: drawn when a zone transfer started, or the GM's; `None` for the player's
    /// channel change, which keeps its position (the final save writes where it is when it
    /// leaves).
    pub(super) arrival: Option<Vec3>,
    /// When World was asked.
    pub(super) requested_at: Instant,
    /// The destination channel and when World's transfer was issued (`TeleportUserSucces` queued);
    /// `None` while World has not answered.
    pub(super) issued: Option<(ChannelNo, Instant)>,
    /// The gate's cost, charged when World issues the transfer (Phase 3 Task 23); 0 for a GM's
    /// move and a channel change.
    pub(super) cost: ro_util::Gold,
    /// Whether a GM moves the player: a stun does not hold it back then.
    pub(super) is_gm_order: bool,
}

impl PendingTransfer {
    /// Where the final save puts the player once the transfer is issued. `None` on the way into a room
    /// (Phase 7 Task 4a): the player is saved where it stands, its saved zone never points into a room.
    pub(super) fn destination(&self) -> Option<Destination> {
        if self.kind == crate::world::TransferKind::RoomEntry {
            return None;
        }
        self.issued.map(|(channel, _)| Destination {
            zone: self.zone,
            channel,
            position: self.arrival,
        })
    }
}

/// The place an issued zone transfer saves the player at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Destination {
    pub(super) zone: ZoneId,
    pub(super) channel: ChannelNo,
    /// `None`: the player's own position (a channel change).
    pub(super) position: Option<Vec3>,
}

/// A final save the persistence queue refused as full; offered again every tick, never dropped.
pub(super) struct UnsentFinalSave {
    pub(super) job: PersistJob,
    /// When its refusal was last logged (the refusal line is rate-limited per character).
    pub(super) logged_at: Instant,
}

/// The connection of a player that left in this tick's apply phase: the replicate phase writes
/// what was queued for it and, when the server ends it, closes it after that.
pub(super) struct Closing {
    pub(super) character: CharacterId,
    pub(super) tcp: TcpSender,
    pub(super) outbox: Vec<TcpMessage>,
    pub(super) close: bool,
}
