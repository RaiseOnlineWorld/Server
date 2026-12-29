//! The revive requests of a dead player (plan Phase 3 Task 26; R3-08, `hdko-magic-engine.md` §3.5).
//!
//! **What the official server did** (official session 2026-12-12, `official-session-mining.md` §9,
//! one death, observed; frames from `ro-pcap walk-zone` and `walk-tcp`, Task 26 fix round 1):
//! 11.28 s after the death (the player's choice) the client sent `RegeneServer` (frame 186269); the
//! server answered `RespawnClient` (no parameters, frame 186271), then on TCP the player's own HP
//! s2c 0x08/0x00 at its maximum (4154/4154), the blink s2c 0x09 (`state_tag` 3, value 4: the spawn
//! protection, which ended 15.18 s later) and the s2c 0x05 self transform in town with selector 3
//! (all frame 186274); then the client sent `Server_ClientReviveReady` (frame 186275), which got no
//! answer. HP was refilled; MP was kept (860 before the death, 902 at the first tick 16.2 s after
//! the respawn).
//!
//! **The requests** ([`ReviveRpc`]): `RegeneServer` is the dead dialog's town revive (the dialog's
//! Blueprint names it beside `ServerRegeneSkillIsOkey`; observed above), `Server_ClientReviveReady`
//! is the client's signal after the respawn, accepted without an answer (observed).
//! `ServerRegeneSkillIsOkey(succes)` answers a skill revive offer (`ClinetRegenePlayerWait`, Task 31's
//! resurrection, [`crate::death::skill_revive`]): a separate client flow that never answers the
//! town revive (HDKO's revival-point trap). `HizliKalk` ("quick stand up") is no revive: the
//! click-to-move of a sitting player, which stands it up (Phase 4 Task 23; `docs/phase-4/re-combat.md`
//! RE-16, server Blueprint entry 188251); it arrives with these calls and is served beside them.
//! `CharacterHelperComponent_C.TownForce` is no revive either: the client sent it once, at the moment its
//! player died while the assistant ran, and the player stayed dead for 18 minutes (official recording
//! 2026-12-22, G-P4-197; the town button sends c2s 0x05/0x01). It is served as the town return, which
//! drops a dead player's request (K385 section F).
//!
//! **The landing** (K98 O-3): a spot drawn with the instance's RNG (R-ARCH-8) within the
//! RandomRadius of a town point of the player's nation in the level, as the town return's
//! ([`crate::teleport::town::TownPoint::draw_landing`], facing a random whole degree); the transform carries the town return's selector 3,
//! as the captured respawn's did (frame 186274). The spot is put on the level's ground like the town
//! return's (K306). A level without a town point of the nation with ground under it (none
//! in the zones the content serves) revives the player where it lies (guessed, registered).

use crate::movement::Placement;
use crate::teleport::town::TownPoint;
use ro_content::GroundGrids;

/// A revive request of a dead player's client (UDP RPCs on its pawn), decoded once where it arrives
/// (`zone::udp_join`) and served by the instance (apply phase).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviveRpc {
    /// `RegeneServer()`: the dead dialog's town revive.
    Regene,
    /// `Server_ClientReviveReady()`: the client is ready to revive.
    ReviveReady,
    /// `HizliKalk()`: "quick stand up" of a sitting player ([`crate::posture`]).
    QuickStand,
    /// `ServerRegeneSkillIsOkey(succes)`: the dead player's answer to a skill revive offer.
    SkillReviveAnswer {
        /// Whether it accepts.
        accept: bool,
    },
}

impl ReviveRpc {
    /// The RPC's name, for logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Regene => "RegeneServer",
            Self::ReviveReady => "Server_ClientReviveReady",
            Self::QuickStand => "HizliKalk",
            Self::SkillReviveAnswer { .. } => "ServerRegeneSkillIsOkey",
        }
    }
}

/// Which revive RPC a client call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviveRpcName {
    /// `RegeneServer`.
    Regene,
    /// `Server_ClientReviveReady`.
    ReviveReady,
    /// `HizliKalk`.
    QuickStand,
    /// `ServerRegeneSkillIsOkey`.
    SkillReviveAnswer,
}

/// The revive RPC of a client call on `class` named `name`, if it is one (all on the player's pawn).
pub fn rpc_name(class: &str, name: &str) -> Option<ReviveRpcName> {
    if class != "ModularPlayerCharacter_C" {
        return None;
    }
    match name {
        "RegeneServer" => Some(ReviveRpcName::Regene),
        "Server_ClientReviveReady" => Some(ReviveRpcName::ReviveReady),
        "HizliKalk" => Some(ReviveRpcName::QuickStand),
        "ServerRegeneSkillIsOkey" => Some(ReviveRpcName::SkillReviveAnswer),
        _ => None,
    }
}

/// Where a town revive puts the player and the way it faces: a spot within a town point of `points`, drawn with `rng`,
/// moved onto the level's navmesh `nav` (Phase 8 Task 18) and put on the ground of `level` (K306); `None` when the
/// level has no town point of the player's nation.
pub fn town_spot(
    points: &[TownPoint],
    ground: &GroundGrids,
    level: Option<&str>,
    nav: &dyn crate::nav::NavValidator,
    rng: &mut impl rand::Rng,
) -> Option<Placement> {
    TownPoint::draw_landing(points, ground, level, nav, rng)
}
