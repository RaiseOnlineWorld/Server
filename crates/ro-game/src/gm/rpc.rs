//! The in-game GM panel's RPCs (Phase 2 Task 29; R-14): `Server_Gm*` calls on the
//! `SocialSystemComponent_C` sub-object of the GM's controller (declared on the native
//! `SocialSystemNativeComponet`; their field indices are in `SocialSystemComponent_C`'s class net
//! cache, `docs/phase-2/blockers.md` R-14 #3).
//!
//! Phase 2 serves the action RPCs of the panel's user and server pages (R-14 #5, plan T29-2):
//! - `Server_GmTeleport(strPlayerName, isSummon)`: `isSummon` brings the named player to the GM,
//!   otherwise the GM goes to the player (meaning from the name, guessed);
//! - `Server_GmUpdateUserPositionByValue(strPlayerName, position)`: places the named player;
//! - `Server_GmNotice(Message, ShowTopNotice)` to the GM's instance, `Server_GmNoticeGlobal` to
//!   every instance;
//! - `Server_GmDisconnectPlayer(strPlayerName)`;
//! - `Server_GmChangeGmMode(NewGmMode)`: the GM's in-session GM mode (K121 U-7), multicast to the
//!   GM's own client and to the players that see it (`MulticatNewGmMode`).
//!
//! Phase 3 (plan Task 32) serves the monster page and the character, item and inventory calls of
//! the user page: `Server_GmSpawnMonster` and the pawn's `GMMonsterSpawn`, `Server_GmKillNpc`,
//! `server_CommandNpckill`, `Server_GmKillPlayer`, `Server_GmChangeLevel`, `…Class`, `…Nation`,
//! `…Race`, `Server_GmResetPlayerStatSkill`, `Server_UpdateForceDamageGMEvent`,
//! `Server_GmGiveRewardItem` and `Server_GmGetUserInventory` ([`super::spawn`],
//! [`super::character`], [`super::items`]). A parameter whose meaning rests on its name only and
//! that no served behaviour needs is decoded and not used (R-PROTO-1, each module names them).
//!
//! Phase 7 Task 24 serves the bonus events of the server page: `Server_GmActiveGameBonusEvent` for the
//! game master's channel and `Server_GmGlobalActiveGameBonusEvent` for the server
//! ([`crate::event::bonus`]). `UpdateZoneBonusByZoneID` has no caller in the client; a full GM's call is
//! logged, anyone else's is a violation.
//!
//! Phase 9 (K383): `Server_GmSummonParty`, the panel's form of the typed `/PartyTeleport`.
//!
//! Phase 8 (Task 21): the user info (`Client_OutputUserInfoDetails` answers; guessed, never captured),
//! the authority, the zone list, the time, the map count, the typed commands
//! ([`super::server_command`]) and the bag expansion; Task 22c the values of one target and the added attack
//! ([`super::target`]). Every other GM RPC ([`is_gm_rpc`]: the `Server_Gm*` calls and [`GM_RPC_NAMES`]) stays
//! unserved (logged by the wire log) in its later phase; it is still a [`GmCall::Unserved`], so a
//! client that is no full GM sending one is an `UnauthorizedGm` violation (review M-3: the panel
//! sends them only for authority 0, R-14 #1).

use super::command::{GmError, check_notice, check_position};
use super::not_offered::NotOffered;
use super::target::{TARGET_RPCS, TargetCall};
use super::window::{WINDOW_RPCS, WindowCall};
use crate::event::bonus::{BonusCommand, BonusRefusal};
use crate::player::Authority;
use crate::violation::{Severity, ViolationKind};
use ro_content::BonusKind;
use ro_net_ue::Bits;
use ro_protocol::enums::{EGmModeType, EQuestOperationType, GmBonusEventTypes, Nation};
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as ssc;
use ro_protocol::ue::{Name, ObjectRef, Vector};
use ro_protocol::{DecodeError, EncodeError, FString};

/// Why a GM RPC's parameters were refused (R-PROTO-7): a client violation, never a panic.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GmDecodeError {
    /// The parameters do not decode.
    #[error("{0}")]
    Decode(#[from] DecodeError),
    /// A string parameter is not valid text.
    #[error("`{0}` is not valid text")]
    Text(&'static str),
    /// A parameter that must be set is absent, or a position is not finite.
    #[error("`{0}` is absent or out of range")]
    Value(&'static str),
}

/// The class the GM RPCs arrive on.
pub const GM_RPC_CLASS: &str = "SocialSystemComponent_C";

/// The name prefix of the GM panel's RPCs on [`GM_RPC_CLASS`]: the catalog's 25 `Server_Gm*` RPCs
/// of the class (`catalog/udp/rpcs/social_system_component_c.toml`), from `Server_GmTeleport` to
/// `Server_GmUpdatePlayerAuthority`.
pub const GM_RPC_PREFIX: &str = "Server_Gm";

/// The GM RPCs of [`GM_RPC_CLASS`] without the [`GM_RPC_PREFIX`] (Phase 3 Task 32's row list; the
/// panel's user, monster and skill-editor pages send them, `poc/docs/gm-features.md` §5): only a full GM's
/// are looked at. The four lucky draw buttons of the event manager page are [`NotOffered`] (P9-499).
pub const GM_RPC_NAMES: [&str; 5] = [
    ssc::ServerExecuteServerCommandParams::NAME,
    ssc::ServerSocialCommandGetMapCountParams::NAME,
    ssc::ServerCommandNpckillParams::NAME,
    ssc::ServerUpdateForceDamageGmEventParams::NAME,
    ssc::UpdateZoneBonusByZoneIdParams::NAME,
];

/// Whether the RPC `name` of `class` is a GM RPC: the panel's on [`GM_RPC_CLASS`] ([`GM_RPC_PREFIX`],
/// [`GM_RPC_NAMES`], [`WINDOW_RPCS`], [`TARGET_RPCS`]), the pawn's `GMMonsterSpawn` and the calls this server
/// does not offer ([`NotOffered`]).
pub fn is_gm_rpc(class: &str, name: &str) -> bool {
    (class == GM_RPC_CLASS
        && (name.starts_with(GM_RPC_PREFIX)
            || GM_RPC_NAMES.contains(&name)
            || WINDOW_RPCS.contains(&name)
            || TARGET_RPCS.contains(&name)))
        || (class == pawn::GmMonsterSpawnParams::CLASS && name == pawn::GmMonsterSpawnParams::NAME)
        || (class == pawn::RobBagExpansionSlotsParams::CLASS
            && name == pawn::RobBagExpansionSlotsParams::NAME)
        || NotOffered::is_one(class, name)
}

/// A decoded GM RPC of the panel.
#[derive(Debug, Clone, PartialEq)]
pub enum GmCall {
    /// `Server_GmTeleport`: bring `name` to the GM (`summon`) or the GM to `name`.
    Teleport {
        /// The other character's name.
        name: String,
        /// Bring the named character to the GM (guessed from the parameter name).
        summon: bool,
    },
    /// `Server_GmUpdateUserPositionByValue`: place `name` at `position`.
    UpdatePosition {
        /// The moved character's name.
        name: String,
        /// The destination (cm).
        position: glam::Vec3,
    },
    /// `Server_GmNotice` (`global` false) or `Server_GmNoticeGlobal` (`global` true).
    Notice {
        /// The text.
        text: String,
        /// To every instance, not only the GM's.
        global: bool,
        /// `ShowTopNotice`: show it as the top banner (not used: the notice carrier is the chat
        /// window's GM message, docs/phase-2/guessed-values.md).
        top: bool,
    },
    /// `Server_GmDisconnectPlayer`: disconnect `name`.
    Disconnect {
        /// The disconnected character's name.
        name: String,
    },
    /// `Server_GmGetUserInfo`: logged, no reply (the reply is not decoded).
    GetUserInfo {
        /// The asked character's name.
        name: String,
    },
    /// `Server_GmChangeGmMode`: the GM's new GM mode.
    ChangeGmMode(EGmModeType),
    /// `Server_GmSpawnMonster(ProtoID, Count, Radius, …)` (`echo` `None`) or the pawn's
    /// `GMMonsterSpawn(GMName, ProtoID, Count, Radius, IsMapMonster, …)` (`echo` its map-monster
    /// flag, which `SpawnMonsterMessage` echoes back): spawn around the GM.
    SpawnMonster {
        /// `ProtoID`: the NPC.
        npc: i32,
        /// `Count`.
        count: i32,
        /// `Radius`, cm.
        radius_cm: f64,
        /// The pawn call's `IsMapMonster`, echoed in its answer; `None` for the panel's call.
        echo: Option<bool>,
    },
    /// `Server_GmKillNpc(pTarget, ForceKill, AllSsid)`: the NPC or player the GM targets dies
    /// (`ForceKill` asks for nothing more: every GM's kill is forced).
    KillTarget {
        /// `pTarget`.
        target: ObjectRef,
        /// `AllSsid`: every living NPC of its kind in the GM's instance (the reach is guessed).
        all: bool,
    },
    /// `server_CommandNpckill(Target)`: the NPC the GM targets dies; `Client_CommandNpcKill`
    /// answers.
    CommandNpcKill {
        /// `Target`.
        target: ObjectRef,
    },
    /// `Server_GmKillPlayer(strPlayerName)`.
    KillPlayer {
        /// The target's name.
        name: String,
    },
    /// `Server_GmChangeLevel(strPlayerName, NewLevel, NewAwakeLevel)` (the awake level is not
    /// served).
    ChangeLevel {
        /// The target's name.
        name: String,
        /// `NewLevel`.
        level: u8,
    },
    /// `Server_GmChangeClass(strPlayerName, ClassIndex)`.
    ChangeClass {
        /// The target's name.
        name: String,
        /// `ClassIndex`.
        class: i32,
    },
    /// `Server_GmChangeNation(strPlayerName, NewNation)`.
    ChangeNation {
        /// The target's name.
        name: String,
        /// `NewNation`.
        nation: Nation,
    },
    /// `Server_GmChangeRace(strPlayerName, RaceIndex)`.
    ChangeRace {
        /// The target's name.
        name: String,
        /// `RaceIndex`.
        race: i32,
    },
    /// `Server_GmResetPlayerStatSkill(strPlayerName, bIsStat)`.
    ResetStatSkill {
        /// The target's name.
        name: String,
        /// `bIsStat`: the stat points; otherwise the skill points.
        stats: bool,
    },
    /// `Server_UpdateForceDamageGMEvent(TargetUserName, nDamage)`.
    ForceDamage {
        /// The target's name.
        name: String,
        /// `nDamage`.
        damage: i32,
    },
    /// `Server_UpdateForceAttackDamageGMEvent(TargetUserName, nAddAttackDamage)` (Phase 8 Task 22c,
    /// [`super::target`]): the attack added to the named player.
    AddAttackDamage {
        /// The target's name.
        name: String,
        /// `nAddAttackDamage`.
        damage: i32,
    },
    /// The values of the one unit the GM targets (Phase 8 Task 22c, [`super::target`]).
    Target(TargetCall),
    /// `Server_GmGiveRewardItem(strPlayerName, ItemId, iRewardCount, RuneSlotData,
    /// iRewardDuration, ExpirationTime, RentalTime, Flag)`.
    GiveItem {
        /// The target's name.
        name: String,
        /// `ItemId`.
        item: i32,
        /// `iRewardCount`.
        count: i32,
        /// Whether the parameters read from their names only (runes, the times, the flag) are all
        /// at their empty values; a give that sets one is not served ([`super::items`]).
        plain: bool,
    },
    /// `Server_GmGiveRewardEx(strPlayerName, iRewardType, iRewardCount)` (P11-024, [`super::reward`]).
    GiveReward {
        /// The target's name.
        name: String,
        /// `iRewardType`: 1 experience, 2 gold, 3 battle points, 4 action points; any other is refused.
        kind: u8,
        /// `iRewardCount`.
        amount: i64,
    },
    /// `Server_GmGetUserInventory(strPlayerName)`: `Client_OutputInventoryDetails` answers.
    GetUserInventory {
        /// The target's name.
        name: String,
    },
    /// `Server_GmUpdatePlayerAuthority(strPlayerName, NewAuthority)`.
    UpdateAuthority {
        /// The target's name.
        name: String,
        /// `NewAuthority`.
        authority: Authority,
    },
    /// `Server_GmGetActiveZoneList(ProcessIndex)`: `Client_Client_GetActiveZoneList` answers.
    ActiveZones {
        /// `ProcessIndex`, echoed.
        process_index: i32,
    },
    /// `Server_GmGetGameTime()`: a line answers.
    GameTime,
    /// `Server_SocialCommand_GetMapCount()`: a line answers.
    MapCount,
    /// `Server_ExecuteServerCommand(Command, Message)` ([`super::server_command`]).
    Command {
        /// `Command`.
        name: String,
        /// `Message`.
        message: String,
    },
    /// The pawn's `RobBagExpansionSlots(iBagIndex)`: **gives** the calling GM a bag expansion (RE8-26 (b)).
    BagExpansion {
        /// `iBagIndex`: the first or the second one (0 or 1; the base is guessed).
        index: i32,
    },
    /// A call of the item, set, drop, skill and trigger pages.
    Window(Box<WindowCall>),
    /// A call this server does not offer: a full GM gets a line that says why.
    NotOffered(NotOffered),
    /// `Server_GmActiveGameBonusEvent` (`global` false) or `Server_GmGlobalActiveGameBonusEvent`.
    BonusEvent {
        /// `eBonusType`; `None` = the first line of the list, which closes the running ones.
        kind: Option<BonusKind>,
        /// `iBonusRate`, percent.
        percent: i32,
        /// `iMinuteDelay`: the length ("Duration" on the page), minutes.
        minutes: i32,
        /// On the whole server, not only in the GM's channel.
        global: bool,
    },
    /// `Server_GmQuestOperation(strPlayerName, OpType)` (Phase 5 Task 17, [`super::QuestOrder`]).
    QuestOperation {
        /// The target's name.
        name: String,
        /// `OpType`; an absent one is `None`, which is refused.
        operation: EQuestOperationType,
    },
    /// `Server_GmSummonParty(strPlayerName)`: every member of the named player's party that plays comes
    /// to the GM, as the typed `/PartyTeleport` ([`super::forward`], G-P8-56; `docs/phase-8/re-gm.md`).
    SummonParty {
        /// The name of a member of the party.
        name: String,
    },
    /// Any other GM RPC ([`is_gm_rpc`]): not served yet (its later phase serves it, or its
    /// parameters' meanings are open), its parameters not read. Only the authority gate looks at
    /// it.
    Unserved(&'static str),
}

impl GmCall {
    /// Whether the server serves the call.
    pub const fn is_served(&self) -> bool {
        !matches!(self, Self::Unserved(_))
    }

    /// The bounds both carriers share (review M-1): a position finite and within
    /// ±[`super::MAX_COORDINATE_CM`], a notice of 1 to [`super::MAX_NOTICE_CHARS`] characters.
    ///
    /// # Errors
    /// [`GmError::OutOfBounds`] or [`GmError::NoticeLength`].
    pub fn check(&self) -> Result<(), GmError> {
        match self {
            Self::UpdatePosition { position, .. } => check_position(*position),
            Self::Notice { text, .. } => check_notice(text),
            Self::SpawnMonster {
                count, radius_cm, ..
            } => super::spawn::count(*count)
                .and(super::spawn::radius_f64(*radius_cm))
                .map(|_| ()),
            Self::ChangeLevel { level: 0, .. } => Err(GmError::OutOfRange("level")),
            Self::ChangeClass { class, .. } => super::character::class(*class).map(|_| ()),
            Self::ChangeRace { race, .. } => super::character::race(*race).map(|_| ()),
            Self::ChangeNation { nation, .. } => super::CharacterChange::Nation(*nation).check(),
            Self::ForceDamage { damage, .. } => {
                super::CharacterChange::ForceDamage(*damage).check()
            }
            Self::AddAttackDamage { damage, .. } => {
                super::CharacterChange::AddAttackDamage(*damage).check()
            }
            Self::Target(call) => call.check(),
            Self::BagExpansion { index } if !(0..=1).contains(index) => {
                Err(GmError::OutOfRange("bag"))
            }
            Self::QuestOperation { operation, .. } => super::QuestOrder::of(*operation).map(|_| ()),
            Self::GiveItem { count, .. } if *count < 1 => Err(GmError::OutOfRange("count")),
            Self::GiveItem { plain: false, .. } => Err(GmError::NotServed(
                "a give with runes, a time or a flag (their meanings are open)",
            )),
            Self::GiveReward { kind, amount, .. } => super::reward::check(*kind, *amount),
            Self::BonusEvent {
                kind,
                percent,
                minutes,
                ..
            } => BonusCommand::read(*kind, *percent, *minutes)
                .map(|_| ())
                .map_err(|refusal| {
                    GmError::OutOfRange(match refusal {
                        BonusRefusal::Percent => "bonus rate",
                        BonusRefusal::Minutes => "bonus duration",
                    })
                }),
            _ => Ok(()),
        }
    }

    /// What the call orders about Exile Island; `None` for every other call. `ro-server` carries it out
    /// (`jail.rs`), because the sentence is the database's.
    pub fn jail_order(&self, gm: ro_util::CharacterId) -> Option<crate::jail::JailOrder> {
        let Self::Command { name, message } = self else {
            return None;
        };
        match super::server_command::read(gm, name, message) {
            Ok(super::server_command::Typed::Jail(order)) => Some(order),
            _ => None,
        }
    }

    /// The punishment a typed command gives or lifts (`/Mute`, `/DisableAttack`, `/Banned` and their `Un…`, K293
    /// (1)); `None` for every other call. `ro-server` carries it out (`gm_panel.rs`), through Phase 6's one way in.
    pub fn sanction_order(
        &self,
        gm: ro_util::CharacterId,
    ) -> Option<super::server_command::SanctionOrder> {
        let Self::Command { name, message } = self else {
            return None;
        };
        match super::server_command::read(gm, name, message) {
            Ok(super::server_command::Typed::Sanction(order)) => Some(order),
            _ => None,
        }
    }

    /// How many pieces of items the call gives, for the hourly limit ([`super::GivenItems`]).
    pub fn pieces_given(&self) -> u32 {
        match self {
            Self::GiveItem { count, .. } => u32::try_from(*count).unwrap_or(0),
            Self::BagExpansion { .. } => 1,
            Self::Command { name, .. } => {
                u32::from(super::server_command::known(name) == Some("GiveItem"))
            }
            _ => 0,
        }
    }

    /// What the call says about a client whose account is no full GM. The panel is not visible to a
    /// player; a command of the chat can be typed by anybody.
    pub(crate) fn refusal_of_a_player(&self) -> (ViolationKind, Severity) {
        match self {
            Self::Command { name, .. } if super::server_command::known(name).is_some() => {
                (ViolationKind::UnexpectedMessage, Severity::Low)
            }
            Self::Command { .. } => (ViolationKind::UnexpectedMessage, Severity::Medium),
            _ => (ViolationKind::UnauthorizedGm, Severity::High),
        }
    }

    /// How many characters the notice of this call has (its text is never logged, R-SEC-1); `None`
    /// for any other call.
    pub fn notice_chars(&self) -> Option<usize> {
        match self {
            Self::Notice { text, .. } => Some(text.chars().count()),
            _ => None,
        }
    }

    /// The name of the RPC this call came from (what a log line carries instead of the call).
    pub const fn rpc(&self) -> &'static str {
        match self {
            Self::Unserved(rpc) => rpc,
            Self::SpawnMonster { echo: None, .. } => ssc::ServerGmSpawnMonsterParams::NAME,
            Self::SpawnMonster { echo: Some(_), .. } => pawn::GmMonsterSpawnParams::NAME,
            Self::KillTarget { .. } => ssc::ServerGmKillNpcParams::NAME,
            Self::CommandNpcKill { .. } => ssc::ServerCommandNpckillParams::NAME,
            Self::KillPlayer { .. } => ssc::ServerGmKillPlayerParams::NAME,
            Self::ChangeLevel { .. } => ssc::ServerGmChangeLevelParams::NAME,
            Self::ChangeClass { .. } => ssc::ServerGmChangeClassParams::NAME,
            Self::ChangeNation { .. } => ssc::ServerGmChangeNationParams::NAME,
            Self::ChangeRace { .. } => ssc::ServerGmChangeRaceParams::NAME,
            Self::ResetStatSkill { .. } => ssc::ServerGmResetPlayerStatSkillParams::NAME,
            Self::ForceDamage { .. } => ssc::ServerUpdateForceDamageGmEventParams::NAME,
            Self::AddAttackDamage { .. } => ssc::ServerUpdateForceAttackDamageGmEventParams::NAME,
            Self::Target(call) => call.rpc(),
            Self::GiveItem { .. } => ssc::ServerGmGiveRewardItemParams::NAME,
            Self::GiveReward { .. } => ssc::ServerGmGiveRewardExParams::NAME,
            Self::QuestOperation { .. } => ssc::ServerGmQuestOperationParams::NAME,
            Self::SummonParty { .. } => ssc::ServerGmSummonPartyParams::NAME,
            Self::GetUserInventory { .. } => ssc::ServerGmGetUserInventoryParams::NAME,
            Self::Teleport { .. } => ssc::ServerGmTeleportParams::NAME,
            Self::UpdatePosition { .. } => ssc::ServerGmUpdateUserPositionByValueParams::NAME,
            Self::Notice { global: false, .. } => ssc::ServerGmNoticeParams::NAME,
            Self::Notice { global: true, .. } => ssc::ServerGmNoticeGlobalParams::NAME,
            Self::Disconnect { .. } => ssc::ServerGmDisconnectPlayerParams::NAME,
            Self::GetUserInfo { .. } => ssc::ServerGmGetUserInfoParams::NAME,
            Self::ChangeGmMode(_) => ssc::ServerGmChangeGmModeParams::NAME,
            Self::NotOffered(which) => which.rpc(),
            Self::Window(call) => call.rpc(),
            Self::UpdateAuthority { .. } => ssc::ServerGmUpdatePlayerAuthorityParams::NAME,
            Self::ActiveZones { .. } => ssc::ServerGmGetActiveZoneListParams::NAME,
            Self::GameTime => ssc::ServerGmGetGameTimeParams::NAME,
            Self::MapCount => ssc::ServerSocialCommandGetMapCountParams::NAME,
            Self::Command { .. } => ssc::ServerExecuteServerCommandParams::NAME,
            Self::BagExpansion { .. } => pawn::RobBagExpansionSlotsParams::NAME,
            Self::BonusEvent { global: false, .. } => ssc::ServerGmActiveGameBonusEventParams::NAME,
            Self::BonusEvent { global: true, .. } => {
                ssc::ServerGmGlobalActiveGameBonusEventParams::NAME
            }
        }
    }
}

/// Whether an account of `authority` may use the GM panel: a full GM only (K94 P4, R-14 #1:
/// `AuthorityTypes` 0, `AUTHORITY_GAME_MASTER`; a limited GM, 250, may not).
pub fn is_full_gm(authority: Authority) -> bool {
    authority == Authority::AuthorityGameMaster
}

/// Decodes the GM RPC `name` of `class` from its parameter bits: `Ok(None)` for an RPC that is no
/// GM panel call, [`GmCall::Unserved`] for a GM panel call Phase 2 does not serve (parameters not
/// read). A string that is not valid text, an absent mode or position, or a position that is not
/// finite is refused (R-PROTO-7); the bounds of a served call are [`GmCall::check`]'s.
///
/// # Errors
/// The parameters do not decode, or a value is out of its domain.
pub fn decode_gm_call(
    class: &str,
    name: &'static str,
    payload: &Bits,
) -> Result<Option<GmCall>, GmDecodeError> {
    if class == pawn::GmMonsterSpawnParams::CLASS {
        return Ok(super::rpc_phase3::decode_pawn_gm_call(name, payload)?);
    }
    if class != GM_RPC_CLASS {
        return Ok(None);
    }
    if let Some(which) = NotOffered::decode(class, name, payload)? {
        return Ok(Some(GmCall::NotOffered(which)));
    }
    if let Some(call) = WindowCall::decode(name, payload)? {
        return Ok(Some(GmCall::Window(Box::new(call))));
    }
    if let Some(call) = TargetCall::decode(name, payload)? {
        return Ok(Some(GmCall::Target(call)));
    }
    if let Some(call) = super::rpc_phase3::decode_phase3(name, payload)? {
        return Ok(Some(call));
    }
    let call = match name {
        ssc::ServerGmTeleportParams::NAME => {
            let p = params::<ssc::ServerGmTeleportParams>(payload)?;
            GmCall::Teleport {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
                summon: p.is_summon,
            }
        }
        ssc::ServerGmUpdateUserPositionByValueParams::NAME => {
            let p = params::<ssc::ServerGmUpdateUserPositionByValueParams>(payload)?;
            // The engine leaves a parameter out when it equals its default: an absent position is the zero
            // vector, a point of the world like any other (the GM checks of the call still apply).
            let v = p.position.unwrap_or(Vector {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            });
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a world position fits f32; a value beyond it becomes infinite and is refused below"
            )]
            let position = glam::Vec3::new(v.x as f32, v.y as f32, v.z as f32);
            if !position.is_finite() {
                return Err(GmDecodeError::Value("position"));
            }
            GmCall::UpdatePosition {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
                position,
            }
        }
        ssc::ServerGmNoticeParams::NAME => {
            let p = params::<ssc::ServerGmNoticeParams>(payload)?;
            GmCall::Notice {
                text: text(p.message.as_ref(), "Message")?,
                global: false,
                top: p.show_top_notice,
            }
        }
        ssc::ServerGmNoticeGlobalParams::NAME => {
            let p = params::<ssc::ServerGmNoticeGlobalParams>(payload)?;
            GmCall::Notice {
                text: text(p.message.as_ref(), "Message")?,
                global: true,
                top: p.show_top_notice,
            }
        }
        ssc::ServerGmDisconnectPlayerParams::NAME => {
            let p = params::<ssc::ServerGmDisconnectPlayerParams>(payload)?;
            GmCall::Disconnect {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
            }
        }
        ssc::ServerGmGetUserInfoParams::NAME => {
            let p = params::<ssc::ServerGmGetUserInfoParams>(payload)?;
            GmCall::GetUserInfo {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
            }
        }
        ssc::ServerGmChangeGmModeParams::NAME => {
            let p = params::<ssc::ServerGmChangeGmModeParams>(payload)?;
            // An absent mode is the engine's default, 0 = `NoGmMode`: the GM leaves its GM mode.
            GmCall::ChangeGmMode(p.new_gm_mode.unwrap_or(EGmModeType::NoGmMode))
        }
        ssc::ServerGmUpdatePlayerAuthorityParams::NAME => {
            let p = params::<ssc::ServerGmUpdatePlayerAuthorityParams>(payload)?;
            GmCall::UpdateAuthority {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
                // An absent authority is the engine's default, 0 = `AUTHORITY_GAME_MASTER`; whether the
                // caller may grant it is checked where the call is carried out.
                authority: p.new_authority.unwrap_or(Authority::AuthorityGameMaster),
            }
        }
        ssc::ServerGmGetActiveZoneListParams::NAME => {
            let p = params::<ssc::ServerGmGetActiveZoneListParams>(payload)?;
            GmCall::ActiveZones {
                process_index: p.process_index.unwrap_or(0),
            }
        }
        ssc::ServerGmGetGameTimeParams::NAME => {
            params::<ssc::ServerGmGetGameTimeParams>(payload)?;
            GmCall::GameTime
        }
        ssc::ServerSocialCommandGetMapCountParams::NAME => {
            params::<ssc::ServerSocialCommandGetMapCountParams>(payload)?;
            GmCall::MapCount
        }
        ssc::ServerExecuteServerCommandParams::NAME => {
            let p = params::<ssc::ServerExecuteServerCommandParams>(payload)?;
            let Some(Name::Text { name, .. }) = p.command else {
                // A name of the engine's own list is none of the client's commands, and an absent one (the
                // default, no name) names no command either: refused.
                return Err(GmDecodeError::Value("Command"));
            };
            GmCall::Command {
                name: text(Some(&name), "Command")?,
                message: text(p.message.as_ref(), "Message")?,
            }
        }
        ssc::ServerGmActiveGameBonusEventParams::NAME => {
            let p = params::<ssc::ServerGmActiveGameBonusEventParams>(payload)?;
            bonus_event(p.e_bonus_type, p.i_bonus_rate, p.i_minute_delay, false)
        }
        ssc::ServerGmGlobalActiveGameBonusEventParams::NAME => {
            let p = params::<ssc::ServerGmGlobalActiveGameBonusEventParams>(payload)?;
            bonus_event(p.e_bonus_type, p.i_bonus_rate, p.i_minute_delay, true)
        }
        ssc::ServerGmQuestOperationParams::NAME => {
            let p = params::<ssc::ServerGmQuestOperationParams>(payload)?;
            GmCall::QuestOperation {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
                operation: p.op_type.unwrap_or(EQuestOperationType::None),
            }
        }
        ssc::ServerGmSummonPartyParams::NAME => {
            let p = params::<ssc::ServerGmSummonPartyParams>(payload)?;
            GmCall::SummonParty {
                name: text(p.str_player_name.as_ref(), "strPlayerName")?,
            }
        }
        _ if is_gm_rpc(class, name) => GmCall::Unserved(name),
        _ => return Ok(None),
    };
    Ok(Some(call))
}

/// The bonus event of the three numbers; an absent one is its default, 0 (`GMBONUSEVENT_NONE`).
fn bonus_event(
    kind: Option<GmBonusEventTypes>,
    percent: Option<i32>,
    minutes: Option<i32>,
    global: bool,
) -> GmCall {
    GmCall::BonusEvent {
        kind: kind.and_then(BonusKind::from_client),
        percent: percent.unwrap_or(0),
        minutes: minutes.unwrap_or(0),
        global,
    }
}

/// The `RepContext` of a client call: object references are read, never resolved.
struct CallRefs;

impl RepContext for CallRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// The parameters of RPC `R`; every bit of the payload must be read.
pub(super) fn params<R: Rpc>(payload: &Bits) -> Result<R, DecodeError> {
    let mut r = payload.reader();
    let value = R::read_params(&mut r, &mut CallRefs)?;
    if r.remaining() != 0 {
        return Err(DecodeError::InvalidLength {
            field: R::INFO.name,
        });
    }
    Ok(value)
}

/// The text of a string parameter; an absent string is empty.
pub(super) fn text(value: Option<&FString>, field: &'static str) -> Result<String, GmDecodeError> {
    value.map_or(Ok(String::new()), |s| {
        s.to_text().map_err(|_| GmDecodeError::Text(field))
    })
}
