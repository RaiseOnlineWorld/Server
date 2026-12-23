//! Correction candidates (plan Phase 2 Task 37, R-04): the zone TCP messages that may move the
//! owning client's own pawn, written by the player entity from the catalog codecs (R-PROTO-6). A
//! development command sends each one to a chosen character for the live test that decides which
//! one Task 22's correction uses (`docs/phase-2/correction-test.md`).
//!
//! A candidate is offered only when the catalog resolves every field and its frame kind (R-PROTO-1,
//! K94 P3); [`lookup`] says which:
//! - `transform_0x05` ([`CorrectionCandidate::Transform0x05`], offered): s2c 0x05
//!   `actor_init_transform` (handler 0x145646CC0: `SetActorTransform`, the teleport FX
//!   `OnTpPlayerFx` for selectors 2 and 3, then a SmoothSync teleport of the owner), frame kind
//!   `tcp.frame_type.actor_init_transform`. Carries the target location, the player's facing as a
//!   quaternion and the identity scale.
//! - `facing_0x02_01` (not offered, not coded): s2c 0x02/0x01 `position_set_facing_yaw` (guessed,
//!   never captured; `SetActorRotation` then a SmoothSync teleport to the actor's current location).
//!   Its fields resolve, but the catalog has no frame kind for it, so it cannot be sent until the
//!   catalog task (Task 15) adds one; its writer comes with it.
//! - The UDP candidates (not offered, not coded): none of their parameters has a resolved meaning
//!   in the catalog yet (R-PROTO-1), so they wait for the catalog task (Task 16):
//!   - `client_adjust_position`: the engine `ModularPlayerCharacter_C.ClientAdjustPosition`
//!     (`modular_player_character_c.toml`);
//!   - `multicast_reset_location`: the pawn multicast `ModularPlayerCharacter_C.MulticastResetLocation`
//!     (`SetLocation: struct:Transform`, `modular_player_character_c.toml`; RPC index 216);
//!   - `client_set_location`: the engine `MMOPlayerController_C.ClientSetLocation`
//!     (`NewLocation: vector`, `NewRotation: rotator`, `mmo_player_controller_c.toml`; RPC index 12).

use super::Player;
use glam::Vec3;
use ro_protocol::{TcpMessage, tcp};

/// The FTransform scale of the pawn: the identity, as the prototype sends it for the self
/// transform (`C:/riseonlinepoc/server/components/zone-tcp-server.js:1138-1141`, "FVector Scale3D
/// (3 doubles = 1.0)"; layout note "1.0 typical" from the capture). Guessed
/// (`docs/phase-2/guessed-values.md`); the pawn has no scale in our model.
pub(crate) const IDENTITY_SCALE: f64 = 1.0;

/// A correction candidate the development command can send (Task 37).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectionCandidate {
    /// s2c 0x05 `actor_init_transform` to the target, with the given selector byte.
    Transform0x05,
}

/// What the development command makes of a candidate name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateLookup {
    /// A candidate it sends.
    Offered(CorrectionCandidate),
    /// A known candidate it does not send yet, and why.
    NotOffered(&'static str),
    /// No candidate of that name.
    Unknown,
}

/// The name of the s2c 0x02/0x01 candidate (no catalog frame kind yet, not coded).
pub const FACING_0X02_01: &str = "facing_0x02_01";
/// The name of the engine `ClientAdjustPosition` candidate (UDP, not coded yet).
pub const CLIENT_ADJUST_POSITION: &str = "client_adjust_position";
/// The name of the pawn multicast `MulticastResetLocation` candidate (UDP, not coded yet).
pub const MULTICAST_RESET_LOCATION: &str = "multicast_reset_location";
/// The name of the engine `ClientSetLocation` candidate (UDP, not coded yet).
pub const CLIENT_SET_LOCATION: &str = "client_set_location";

/// The candidate named `name` and whether it is offered (see the module documentation).
pub fn lookup(name: &str) -> CandidateLookup {
    if let Some(candidate) = CorrectionCandidate::from_name(name) {
        return CandidateLookup::Offered(candidate);
    }
    match name {
        FACING_0X02_01 => CandidateLookup::NotOffered(
            "s2c 0x02/0x01 has no frame kind in the catalog yet (Task 15)",
        ),
        CLIENT_ADJUST_POSITION => CandidateLookup::NotOffered(
            "the parameters of ClientAdjustPosition have no resolved meaning in the catalog yet (Task 16)",
        ),
        MULTICAST_RESET_LOCATION => CandidateLookup::NotOffered(
            "the parameter SetLocation of MulticastResetLocation has no resolved meaning in the catalog yet (Task 16)",
        ),
        CLIENT_SET_LOCATION => CandidateLookup::NotOffered(
            "the parameters of ClientSetLocation have no resolved meaning in the catalog yet (Task 16)",
        ),
        _ => CandidateLookup::Unknown,
    }
}

impl CorrectionCandidate {
    /// Every offered candidate.
    pub const ALL: [Self; 1] = [Self::Transform0x05];

    /// The candidate's name in the development command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Transform0x05 => "transform_0x05",
        }
    }

    /// The offered candidate named `name`; `None` for any other name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// Whether the candidate moves the pawn's location (the server then places the unit there too).
    pub const fn moves(self) -> bool {
        match self {
            Self::Transform0x05 => true,
        }
    }
}

/// `FRotator(0, yaw, 0)::Quaternion()` (UE `UnrealMath.cpp`, as the prototype computes it for the
/// self transform, `zone-tcp-server.js:1128-1136`): `(x, y, z, w)` with the live server's signs,
/// x = +0 and y = -0.
pub(crate) fn yaw_quaternion(yaw_deg: f32) -> (f64, f64, f64, f64) {
    let half = f64::from(yaw_deg).to_radians() / 2.0;
    (0.0, -0.0, half.sin(), half.cos())
}

impl Player {
    /// The correction of this player (R-04, Task 22): s2c 0x05 to `to`, its last accepted
    /// position, with the correction selector ([`crate::movement::correction`]).
    pub fn correction(&self, to: Vec3) -> TcpMessage {
        TcpMessage::ActorInitTransform(
            self.transform_candidate(crate::movement::correction::CORRECTION_SELECTOR, to),
        )
    }

    /// s2c 0x05 `actor_init_transform` placing this player's pawn at `target`, facing its current
    /// yaw, with `selector` as the selector byte (the official server sends 1 or 3; 2 and 3 play
    /// the teleport FX).
    pub fn transform_candidate(&self, selector: u8, target: Vec3) -> tcp::ActorInitTransform {
        let (rotation_x, rotation_y, rotation_z, rotation_w) = yaw_quaternion(self.unit.yaw_deg);
        tcp::ActorInitTransform {
            actor_kind: selector,
            actor_id: self.actor_id.get(),
            location_x: f64::from(target.x),
            location_y: f64::from(target.y),
            location_z: f64::from(target.z),
            rotation_x,
            rotation_y,
            rotation_z,
            rotation_w,
            scale_x: IDENTITY_SCALE,
            scale_y: IDENTITY_SCALE,
            scale_z: IDENTITY_SCALE,
        }
    }

    /// The message of `candidate` for this player: towards `target`, with `selector` as the
    /// 0x05 selector byte.
    pub fn correction_candidate(
        &self,
        candidate: CorrectionCandidate,
        selector: u8,
        target: Vec3,
    ) -> TcpMessage {
        match candidate {
            CorrectionCandidate::Transform0x05 => {
                TcpMessage::ActorInitTransform(self.transform_candidate(selector, target))
            }
        }
    }
}
