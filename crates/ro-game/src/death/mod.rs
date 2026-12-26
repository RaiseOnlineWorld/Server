//! Death and revive of players and monsters (plan Phase 3 Task 26; K141, K142, K151, R3-08).
//!
//! **One death funnel** (study S29, `hdko-npc-ai.md` §6.3 "Take"). Every damage path (a basic swing,
//! a skill, an over-time tick, a monster's hit) lowers HP through the one HP change of Task 24
//! (`instance::combat`), which proposes exactly one [`crate::effect::Effect::Kill`] per death. Its
//! apply is the only place a unit dies; a latch per death makes a second kill of the same body a
//! no-op (a player already [`crate::unit::Life::Dead`], a monster already a corpse).
//!
//! **A player's death** (official session 2026-12-12, `official-session-mining.md` §9, observed):
//! the lethal hit's records are Task 24's; then the pawn's `DeathNotify` (a NetMulticast: the
//! owner's connection and every connection that holds the pawn's channel; `NewHp` 0, so not sent),
//! then the experience records of the loss ([`exp_loss`], `Effect::LoseExp`, applied by Task 27).
//! At this death by a monster the official server sent the dying player no s2c 0x84, no
//! `ClinetDeatNotice` and no `ClinetNativeDeatNotice`, so a death by a monster sends neither notice
//! (a death by a player does: see below). What a death removes (the skill buffs, observed: one
//! 0x13/0x02 + 0x11 pair per buff; the item and scroll buffs run on, K323, guessed) is Task 28's
//! rule. A dead player does not move, attack, cast,
//! use an item, take a town return, a gate or a channel change ([`Player::is_dead`]).
//!
//! **A monster's death** (Tasks 18, 20, 24): the corpse, the kill records (s2c 0x15/0x02 HP 0 and
//! s2c 0x06), the channel left open (no `Destroyed` close), and `NPC_C.DeathNotify` on every
//! connection that holds the monster's channel (35 calls in the official session 2026-12-12, 3 in
//! the capture of 2026-12-06; `NewHp` 0, not sent). The reward funnel [`crate::effect::Effect::KillCredit`]
//! runs once per body life ([`Credited`]), in the order experience (Task 27), loyalty, loot (Task
//! 30), the `on_unit_killed` hook (spec §8): `guessed (HDKO)`, `CombatReward.cpp:100-110`.
//!
//! **Revive** ([`revive`]): the dead dialog's town button sends `RegeneServer`; the server answers
//! `RespawnClient`, refills HP (MP is kept), restarts the zone's spawn protection and places the
//! player at the nation's town point (observed). A skill revive is a separate client flow (Task 31,
//! [`skill_revive`]: the offer `ClinetRegenePlayerWait`, the accept `ServerRegeneSkillIsOkey`, the
//! revive in place): the two never answer each other, and the town button still works while an
//! offer is pending.
//!
//! **A player's death by a player** sends every player of the instance its own
//! `ClinetNativeDeatNotice` ([`Player::death_notice`]; the Death Valley capture D6A-V holds 14, all
//! PvP, the golden `death_golden` writes them again; who receives them is guessed: every player of
//! the instance). Its Blueprint twin `ClinetDeatNotice` is never sent (phase 8, G-P3-97).
//!
//! **PvP** ([`pvp`], Q1): the client's kill-credit gates of `OnDeathNative_Implementation`
//! (0x1457A2840): the attacker's count of consecutive kills of the same victim and the limit
//! `SameVictimKillLimit` (0x14BEEB754, K151); the loyalty of the zone's PvP columns.

pub mod exp_loss;
pub mod pvp;
pub mod revive;
pub mod skill_revive;

use std::time::Instant;

use ro_protocol::FString;
use ro_protocol::enums::{EDeathNoticeType, PlayerResHpType};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::npc_c;
use ro_protocol::ue::Vector;
use ro_util::Exp;

use crate::npc::NpcKey;
use crate::player::Player;
use crate::unit::{Life, PlayerId, UnitRef};

/// The entry of a character with HP 0 or less (a death the save kept; G-P3-95): it enters dead,
/// as the client's own `isDead` (HP ≤ 0, `formulas-progression-loot.md` §0.3) has it, with posture
/// `PlayerUserDead` and a death record without a killer and without a loss (the death that saved
/// it took its loss already). Its pawn's `DeathNotify` follows the UDP join (`zone::udp_join`), so
/// the client opens its dead dialog and `RegeneServer` revives it (guessed, registered). `None`, and
/// nothing changes, for a character with HP.
pub fn dead_entry(player: &mut Player, at: Instant) -> Option<DeathRecord> {
    if player.unit.health > 0 {
        return None;
    }
    player.unit.health = 0;
    player.unit.life = Life::Dead { since: at };
    crate::posture::write(player, PlayerResHpType::PlayerUserDead);
    Some(DeathRecord {
        since: at,
        killer: None,
        lost_exp: Exp(0),
    })
}

/// What the instance keeps of a player's death until its revive (study S29: HDKO's `whoKilledMe`
/// and `lostExp`, `hdko/docs/server/DeathSystem.md` "Ownership").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathRecord {
    /// When the player died (the tick's time of the kill's apply).
    pub since: Instant,
    /// Who killed it, if anyone.
    pub killer: Option<UnitRef>,
    /// The experience the death took (K142): the base of a skill revive's refund (Task 31).
    pub lost_exp: Exp,
}

/// The reward funnel of one monster's body life ran (the latch of [`crate::effect::Effect::KillCredit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Credited {
    /// The loot owner the damage list selected (D-4 as rewritten by F15), if any.
    pub owner: Option<PlayerId>,
    /// When the funnel ran.
    pub at: Instant,
}

/// An RPC of death and revive the instance queues on a player's UDP connection (apply phase),
/// written in the replicate phase once the join is written (`zone::udp_join`).
#[derive(Debug, Clone, PartialEq)]
pub enum DeathCall {
    /// `DeathNotify` on the connection's own pawn.
    OwnDeath(pawn::DeathNotifyParams),
    /// `DeathNotify` on another player's pawn channel (the multicast's other connections).
    RemoteDeath(PlayerId, pawn::DeathNotifyParams),
    /// `NPC_C.DeathNotify` on a spawned NPC's channel.
    NpcDeath(NpcKey, npc_c::DeathNotifyParams),
    /// `RespawnClient` on the connection's own pawn: the town revive.
    Respawn,
    /// `SendClinetLoyaltyChange` on the connection's own pawn: the loyalty after a PvP kill.
    LoyaltyChange(pawn::SendClinetLoyaltyChangeParams),
    /// `ClinetNativeDeatNotice` on the connection's own pawn: a player's death by a player
    /// ([`Player::death_notice`]).
    Notice(Box<pawn::ClinetNativeDeatNoticeParams>),
    /// `ClinetRegenePlayerWait` on the dead player's own pawn: a revive offer (Task 31 fix round 2,
    /// [`skill_revive`]).
    ReviveOffer(pawn::ClinetRegenePlayerWaitParams),
    /// `ClinetUpdateAngerGauge` on the dead player's own pawn (Phase 7 Task 20,
    /// [`crate::combat::anger`]).
    AngerGauge(pawn::ClinetUpdateAngerGaugeParams),
}

impl DeathCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::OwnDeath(_) | Self::RemoteDeath(..) | Self::NpcDeath(..) => "DeathNotify",
            Self::Respawn => "RespawnClient",
            Self::LoyaltyChange(_) => "SendClinetLoyaltyChange",
            Self::Notice(_) => "ClinetNativeDeatNotice",
            Self::ReviveOffer(_) => "ClinetRegenePlayerWait",
            Self::AngerGauge(_) => pawn::ClinetUpdateAngerGaugeParams::NAME,
        }
    }
}

impl Player {
    /// `DeathNotify(NewHp)` of the player's pawn: its HP, 0 at the death (official session
    /// 2026-12-12: the parameter is not sent, the value 0; catalog `ModularPlayerCharacter_C`).
    pub fn death_notify(&self) -> pawn::DeathNotifyParams {
        pawn::DeathNotifyParams {
            new_hp: Some(self.unit.health),
        }
    }
}

impl Player {
    /// `ClinetNativeDeatNotice` of this player's death by `killer`: the notice kind
    /// `DeathNoticeCoordinates`, the dead player's name, the killer's name, where the player died,
    /// both nations. Observed: the 14 notices of the Death Valley capture D6A-V (`walk-zone`, Task
    /// 26 fix round 1), each of a player killed by a player of the other nation, all with
    /// `NoticeType` 0 (not sent), the two names, the death's location and both nations.
    pub fn death_notice(&self, killer: &Player) -> pawn::ClinetNativeDeatNoticeParams {
        let at = self.unit.position;
        pawn::ClinetNativeDeatNoticeParams {
            notice_type: Some(EDeathNoticeType::DeathNoticeCoordinates),
            deat_player_name: Some(FString::new(&self.name)),
            killer_actor: Some(FString::new(&killer.name)),
            location_pf: Some(Vector {
                x: f64::from(at.x),
                y: f64::from(at.y),
                z: f64::from(at.z),
            }),
            bpp_deat_nation_pf: Some(self.nation),
            bpp_killer_nation_pf: Some(killer.nation),
        }
    }
}

impl crate::npc::Npc {
    /// `NPC_C.DeathNotify(NewHp)` of the monster's channel: its HP, 0 at the death (35 + 3 captured
    /// calls, `NewHp` not sent; catalog `NPC_C`).
    pub fn death_notify(&self) -> npc_c::DeathNotifyParams {
        npc_c::DeathNotifyParams {
            new_hp: Some(self.unit.health),
        }
    }
}
