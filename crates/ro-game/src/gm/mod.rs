//! GM commands (Phase 2 Task 29; spec 14, K113 Q11, K94 P4): one command path for both carriers.
//!
//! **Carriers.**
//! - The admin API (`POST /cmd/<name>` on loopback, `ro-server::admin_commands`) builds a
//!   [`GmCommand`] and runs it with [`command::execute`], which routes it through World to the
//!   instance of its target.
//! - The in-game GM panel (Alt+J) sends `Server_Gm*` RPCs on the `SocialSystemComponent_C`
//!   sub-object ([`rpc`]). The GM's instance takes them in its apply phase: only from a full GM
//!   (account authority 0, `AUTHORITY_GAME_MASTER`; anyone else is an `UnauthorizedGm` violation,
//!   High, and nothing happens). A target in the GM's own instance is served there; any other goes
//!   to World as the same [`GmCommand`] the admin API builds ([`crate::instance::Instance::set_gm_forward`]).
//!
//! **What an instance does** ([`GmOrder`], `InstanceInput::Gm`): places a player (a teleport inside
//! the zone, [`crate::teleport::teleport_within_zone`] with [`crate::teleport::TeleportKind::Gm`]:
//! the server-side position set restarts the speed check's anchor and history at the destination,
//! and the s2c 0x05 goes to the player and to every player that sees it), starts a player's zone
//! transfer into another zone (the gate's, Task 27; [`ZoneTransfer`] for `WorldTransfers`), hands a
//! notice's clan-socket banner for its players on, disconnects a player (a leave with its
//! final save), tells where a player is, and (development only) overrides the speed check's limit
//! for a player.
//!
//! **Bounds (both carriers).** A position must be finite and within ±[`MAX_COORDINATE_CM`], a
//! notice 1 to [`MAX_NOTICE_CHARS`] characters ([`GmCommand::check`], [`GmCall::check`]).
//!
//! **Phase 3 (plan Task 32).** A monster spawn through the spawn manager ([`spawn`]), a kill
//! through Task 26's death funnel, the level, class, nation and race of a character, a free stat or
//! skill reset and a forced damage ([`character`]), a GM's items and gold as Exchanges of the item
//! core of the character's instance and the inventory view ([`items`]), and the values of a unit
//! ([`GmAction::Inspect`]). The GM panel's calls that name their target by name go to World as the
//! same [`GmCommand`] the admin API builds (one path, [`command::execute_call`]); the calls that
//! name an actor the GM sees (`Server_GmKillNpc`, `server_CommandNpckill`) and the spawns around the
//! GM are served by the GM's instance through the same [`GmAction`]. The answers the GM's client
//! hears are [`GmClientCall`]s.

mod audit;
pub mod character;
pub mod command;
pub mod debug_call;
mod execute;
mod forward;
mod given;
pub mod info;
pub mod items;
mod not_offered;
pub mod premium;
mod quests;
pub mod reward;
pub mod rpc;
mod rpc_phase3;
pub(crate) mod server_command;
pub mod spawn;
pub mod target;
mod transfer;
mod window;

use crate::player::Authority;
use glam::Vec3;
use ro_protocol::enums::EShoutItemInfoType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{CharacterId, ItemId, NpcId, ZoneId};
use tokio::sync::oneshot;

pub use audit::GmAudit;
pub use character::{CharacterChange, CheatMove, Identity};
pub use command::{GmCommand, GmError, GmOutcome};
pub use debug_call::{DebugCall, MAX_DEBUG_CALL_REPEAT};
pub use execute::{GmContext, execute};
pub use forward::{GmForward, carry_out, execute_call};
pub use given::{GivenItems, ITEMS_PER_HOUR};
pub use items::{Grant, HeldItem, InventoryView};
pub use not_offered::NotOffered;
pub use premium::PremiumOrder;
pub use quests::QuestOrder;
pub use reward::{Reward, RewardKind};
pub use rpc::{GM_RPC_PREFIX, GmCall, GmDecodeError, decode_gm_call, is_full_gm, is_gm_rpc};
pub use rpc_phase3::decode_pawn_gm_call;
pub use server_command::reload_magic_asked;
pub use server_command::{EventOrder, MAX_EVENT_MINUTES, Sanction, SanctionOrder, Teams};
pub use spawn::{MAX_GM_SPAWN_COUNT, SpawnOrder};
pub use target::{AttackValues, TargetCall};
pub use transfer::{NoZoneTransfer, ZoneTransfer};
pub use window::{WINDOW_RPCS, WindowCall};

/// The largest absolute coordinate a GM move or a development command accepts, in cm: UE's
/// pre-large-world `HALF_WORLD_MAX` (`UE_OLD_HALF_WORLD_MAX` = 1 048 576). Every one of the 1764
/// world-map points of the client (K28, `C:/riseonlinepoc/data/worldmap/worldmap-pois.jsonl`,
/// 49 maps) lies within ±868 909 cm, so a real target is inside it and a typo such as 3e38 is
/// refused before it reaches the unit, the grid, the speed check and the saved position. Guessed
/// (`docs/phase-2/guessed-values.md`): the content has no level bounds yet.
pub const MAX_COORDINATE_CM: f32 = 1_048_576.0;

/// The longest GM notice text, in characters: the chat line limit (1..=255, Task 18), guessed for
/// GM notices (`docs/phase-2/guessed-values.md`).
pub const MAX_NOTICE_CHARS: usize = 255;

/// Whether `position` is finite and within ±[`MAX_COORDINATE_CM`] on every axis.
pub fn position_in_bounds(position: Vec3) -> bool {
    position.is_finite() && position.abs().max_element() <= MAX_COORDINATE_CM
}

/// Whether `text` has 1 to [`MAX_NOTICE_CHARS`] characters.
pub fn notice_in_bounds(text: &str) -> bool {
    (1..=MAX_NOTICE_CHARS).contains(&text.chars().count())
}

/// The key of a notice's text as the client's `FText` in `GlobalMessageClinet`: a Blueprint-style literal.
/// Guessed: no recording shows the record.
pub const GLOBAL_MESSAGE_KEY: &str = "ServerAnnouncement";

/// The colour of a notice in the chat window (`GlobalMessageClinet.Color`, linear RGBA): a warm yellow. Guessed.
pub const GLOBAL_MESSAGE_COLOR: [f32; 4] = [1.0, 0.8, 0.0, 1.0];

/// `GlobalMessageClinet(MessageLog, Color)`: a server announcement that the client prints in its chat window
/// in the given colour (K403 (4); `docs/phase-9/re-matrix86-modularplayer-31-45.md` #43). No recording shows
/// the official server sending it, so the moment (every GM notice), the key and the colour are `guessed`.
pub fn global_message(text: &str) -> pawn::GlobalMessageClinetParams {
    let [r, g, b, a] = GLOBAL_MESSAGE_COLOR;
    pawn::GlobalMessageClinetParams {
        message_log: Some(ro_protocol::ue::SourceText::literal(
            GLOBAL_MESSAGE_KEY,
            text,
        )),
        color: Some(ro_protocol::structs::LinearColor { r, g, b, a }),
    }
}

/// A GM notice for the clan sockets of `characters` (the players of one instance with a
/// connection): the server wiring hands it to the side services, which send the clan-socket
/// `notice-message` banner (official session 3 S3.2; [`crate::instance::Instance::set_gm_notices`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmNotice {
    /// The players it reaches.
    pub to: GmNoticeScope,
    /// The text.
    pub text: String,
    /// The top banner (`ShowTopNotice`); otherwise the other placement.
    pub top: bool,
    /// The clan socket's `shout-iteminfo` card that replaces the banner, for a rare item (K384 (6)); `None` for a
    /// plain notice.
    pub shout: Option<ItemShout>,
}

/// A rare item told to everybody as the clan socket's `shout-iteminfo` card (K384 (6), RE K384.1,
/// `docs/phase-9/re-k384-1-chat-itemshare-clan-shout-iteminfo.md`): who, which item, how and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemShout {
    /// `player_name`: the name of the player.
    pub player_name: String,
    /// `item_num`: the item it got.
    pub item: ItemId,
    /// `shout_type`: how it got it.
    pub kind: EShoutItemInfoType,
    /// `target_name`: the station (`BlackSmith`, `Exchange`, `Crafting`), or [`DROP_TARGET`] for a box.
    pub target_name: String,
    /// `base_zoneid`: the zone.
    pub zone: ZoneId,
    /// `zone_id`: the wire number of the zone's channel (`zone + channel - 1`).
    pub zone_number: ZoneId,
    /// `zone_name`: the channel's display name ("Dorion 7").
    pub zone_name: String,
}

/// `target_name` of an upgrade's card: the blacksmith (official, RE K384.1: the upgrade cards carry it).
pub const UPGRADE_TARGET: &str = "BlackSmith";
/// `target_name` of a box's card: the card of a monster's drop was never recorded (only the stations'), so the
/// text is ours (`guessed`, K384 (6)).
pub const DROP_TARGET: &str = "Drop";

/// Whose clan sockets a [`GmNotice`] reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GmNoticeScope {
    /// The clan sockets of these players (the players of one instance).
    Characters(Vec<CharacterId>),
    /// Every verified clan socket, whether its player is in an instance or not (the global
    /// notice and the admin API's notice).
    Everyone,
}

/// An order to one instance, with the place its answer goes.
#[derive(Debug)]
pub struct GmOrder {
    /// What to do.
    pub action: GmAction,
    /// The answer.
    pub reply: oneshot::Sender<GmReply>,
}

/// What a [`GmOrder`] asks an instance to do.
#[derive(Debug, Clone, PartialEq)]
pub enum GmAction {
    /// Place `character` at `position` in this instance's zone.
    Place {
        /// The moved character.
        character: CharacterId,
        /// Where it goes.
        position: Vec3,
    },
    /// Move `character` into another zone (Task 29's [`ZoneTransfer`] seam, Task 27): the same
    /// zone transfer a gate into another zone starts, arriving at `position`, or at a spot drawn
    /// among the destination zone's town points of the character's nation when `None`.
    Transfer {
        /// The moved character.
        character: CharacterId,
        /// The destination zone (its main number); never this instance's own.
        zone: ZoneId,
        /// Where it arrives.
        position: Option<Vec3>,
    },
    /// Where `character` is.
    Locate {
        /// The asked character.
        character: CharacterId,
    },
    /// Count the players of the instance with a connection and, with `banner`, hand the clan-socket
    /// banner for them to the side services.
    Notice {
        /// The text.
        text: String,
        /// The top banner (`ShowTopNotice`).
        top: bool,
        /// The instance hands the banner for its own players on; false when World sends one
        /// banner for every clan socket itself (a global notice).
        banner: bool,
    },
    /// Disconnect `character`: it leaves with its final save and its connection closes.
    Disconnect {
        /// The disconnected character.
        character: CharacterId,
    },
    /// Move `character` to channel `channel` of its zone: the same checks and flow as the client's
    /// channel change (Phase 2 Task 28), the cooldown included. The instance answers once World has
    /// answered the change.
    ChangeChannel {
        /// The moved character.
        character: CharacterId,
        /// The channel it goes to.
        channel: crate::world::ChannelNo,
    },
    /// A GM's move of `character` into channel `channel` of its zone, arriving at `position` (a
    /// summon, a go-to or a position update between two channels of one zone; Task 28 fix round 1):
    /// the channel change's transfer without the cooldown, which it neither checks nor starts
    /// ([`crate::world::TransferKind::GmChannelMove`]). The instance answers once World has
    /// answered the move.
    ChannelMove {
        /// The moved character.
        character: CharacterId,
        /// The channel it goes to.
        channel: crate::world::ChannelNo,
        /// Where it arrives.
        position: Vec3,
    },
    /// Development only: the speed check judges `character` against `run_cm_s` instead of its
    /// effective speed (`None` ends the override). Nothing is sent to the client.
    SpeedLimitOverride {
        /// The character.
        character: CharacterId,
        /// The limit in cm/s, or `None` to end the override.
        run_cm_s: Option<u32>,
    },
    /// Phase 3 Task 32: spawn monsters through the spawn manager ([`spawn`]).
    Spawn(SpawnOrder),
    /// Phase 3 Task 32: `target` dies through Task 26's death funnel (no killer).
    Kill {
        /// The unit.
        target: GmTarget,
    },
    /// Phase 3 Task 32: a change of `character` ([`character`]). A class, nation or race change
    /// changes nothing here: it is answered with its database change ([`GmReply::IdentityPlan`],
    /// K163), which World writes before it orders [`GmAction::ApplyIdentity`].
    Change {
        /// The character.
        character: CharacterId,
        /// What changes.
        change: CharacterChange,
    },
    /// Phase 3 Task 32: an item or gold for `character`, an Exchange of its instance's item core
    /// ([`items`]).
    Grant {
        /// The character.
        character: CharacterId,
        /// What it gets.
        grant: Grant,
    },
    /// Phase 3 Task 32: the values of `target` ([`UnitReport`]).
    Inspect {
        /// The unit.
        target: GmTarget,
    },
    /// Phase 3 Task 32: the items and gold of `character` ([`InventoryView`]).
    Inventory {
        /// The character.
        character: CharacterId,
    },
    /// Phase 8 Task 21: name, class, race and nation of `character`.
    Card {
        /// The character.
        character: CharacterId,
    },
    /// Phase 3 Task 32 fix round 1: the identity of `character` the database holds now (K163):
    /// applied, the stats recomputed, the character resynced.
    ApplyIdentity {
        /// The character.
        character: CharacterId,
        /// Its committed identity.
        identity: character::Identity,
    },
    /// Phase 3 Task 32: the answer of a GM panel call World carried out, for the GM's own client.
    Tell {
        /// The GM.
        character: CharacterId,
        /// The RPC its client hears.
        call: GmClientCall,
    },
    /// Phase 8 Task 12: a warning line of the server in the chat of `character`, once its client is in
    /// the world ([`GmReply::NoConnection`] before that).
    Line {
        /// The character.
        character: CharacterId,
        /// The text.
        text: String,
    },
    /// K291 (`/RobItem`): the item in inventory slot `slot` of `character` is destroyed through the
    /// client's own destroy path (`DestroyInventoryStack`): its checks, its answer, its transaction.
    DestroyItem {
        /// The character.
        character: CharacterId,
        /// The inventory slot, as `DestroyInventoryStack` counts it.
        slot: i32,
    },
    /// K291 (`/NpcKill`): the living NPC of template `npc` nearest to `near` dies (Task 26's death
    /// funnel, no killer); `near`'s client hears `Client_CommandNpcKill`.
    KillNearest {
        /// The GM.
        near: CharacterId,
        /// The NPC template.
        npc: NpcId,
    },
    /// K291 (`/Hide`, `/UnHide`): the GM mode of `character`, a GM's, becomes `HideGmMode` (`hide`) or,
    /// from `HideGmMode`, `NoGmMode`; multicast as the panel's change.
    Hide {
        /// The character.
        character: CharacterId,
        /// Hidden; otherwise shown again.
        hide: bool,
    },
    /// K368 (P9-452): the macro watch of `character` for the GM `gm`, armed or ended (`ClientSpyMod`).
    Spy {
        /// The watched character.
        character: CharacterId,
        /// The GM who watches.
        gm: CharacterId,
    },
}

/// A unit a GM order names: a player by its character, or a spawned NPC by its runtime actor id in
/// the instance of a character (an arena key never leaves its instance, `npc::NpcKey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GmTarget {
    /// A player.
    Player(CharacterId),
    /// A spawned NPC.
    Npc {
        /// The character whose instance holds it.
        near: CharacterId,
        /// Its runtime actor id (K94 P5).
        actor_id: u64,
    },
}

impl GmTarget {
    /// The character whose instance carries the order out.
    pub const fn character(self) -> CharacterId {
        match self {
            Self::Player(character)
            | Self::Npc {
                near: character, ..
            } => character,
        }
    }
}

/// A record a GM's order sends to a client (Phase 3 Task 32): the answer of a GM panel call on the
/// GM's own client, or the class records of a changed character (each RPC's parameters are read
/// from their names, `docs/phase-3/guessed-values.md`).
#[derive(Debug, Clone, PartialEq)]
pub enum GmClientCall {
    /// `SpawnMonsterMessage` on the GM's pawn after its `GMMonsterSpawn`.
    SpawnMonster(pawn::SpawnMonsterMessageParams),
    /// `Client_CommandNpcKill(Monstername)` on the GM's `SocialSystemComponent` after its
    /// `server_CommandNpckill`.
    NpcKilled(social::ClientCommandNpcKillParams),
    /// `Client_GMForceDamageEvent(TargetUserName, nDamage)` after its
    /// `Server_UpdateForceDamageGMEvent`.
    ForceDamage(social::ClientGmForceDamageEventParams),
    /// `Client_GMAddAttackDamageEvent(TargetUserName, nDamage)` after its
    /// `Server_UpdateForceAttackDamageGMEvent` (Phase 8 Task 22c).
    AddAttackDamage(social::ClientGmAddAttackDamageEventParams),
    /// `Client_GetTargetAttackRateDeffence` after the GM's `GetTargetAttackRateDeffence` (Phase 8 Task 22c).
    TargetAttack(social::ClientGetTargetAttackRateDeffenceParams),
    /// `Client_GetTargetResistances` after the GM's `GetTargetResistances` (Phase 8 Task 22c).
    TargetResistances(social::ClientGetTargetResistancesParams),
    /// `ClientCheatFly`, `ClientCheatGhost` or `ClientCheatWalk` on the full GM's own pawn (Phase 8 Task 21).
    CheatMove(CheatMove),
    /// `Client_OutputInventoryDetails` after its `Server_GmGetUserInventory`.
    InventoryDetails(Box<social::ClientOutputInventoryDetailsParams>),
    /// `ClassChangeClinet(NewClass)` and `ChangePlayerClass(Class)` on the pawn of the character
    /// whose class a GM changed (not the GM's: the changed character's own client).
    ClassChanged(pawn::ClassChangeClinetParams, pawn::ChangePlayerClassParams),
    /// `Client_OutputUserInfoDetails` after the GM's `Server_GmGetUserInfo`.
    UserInfo(social::ClientOutputUserInfoDetailsParams),
    /// `Client_Client_GetActiveZoneList` after its `Server_GmGetActiveZoneList`.
    ZoneList(Box<social::ClientClientGetActiveZoneListParams>),
    /// `Client_UpdatePlayerAuthority` and its twin `ClientUpdatePlayerAuthority` on the client whose
    /// authority a GM changed (Phase 8 Task 21): it closes itself, because the two values it holds differ.
    /// The player's rights in the instance change with the order ([`GmAction::Tell`]).
    AuthorityChanged(Authority),
    /// `Client_GetItemDataOnServer` after the GM's `Server_GetItemDataOnServer`.
    ItemPage(Box<social::ClientGetItemDataOnServerParams>),
    /// `Client_GetSetItemDataOnServer` after its `Server_GetSetItemDataOnServer`.
    SetPage(Box<social::ClientGetSetItemDataOnServerParams>),
    /// `Client_GetItemDropInfoOnServer` after its `Server_GetItemDropInfoOnServer`.
    DropPage(Box<social::ClientGetItemDropInfoOnServerParams>),
    /// `Client_CommandBan(CharacterName)` on the `SocialSystemComponent` of every player in the game after a
    /// full GM's `/Banned` ([`BanNotice`], K377 (2)): the client prints "NOTICE : /// <name> has been banned".
    Banned(social::ClientCommandBanParams),
    /// `Client_CommandUnBan(CharacterName)` on the `SocialSystemComponent` of every player in the game after a
    /// full GM's `/UnBanned` ([`BanNotice`], K377 (2)): the client prints the matching unban line.
    Unbanned(social::ClientCommandUnBanParams),
    /// `Client_UpdatePunishment` on the pawn of a player on Exile Island ([`crate::jail`]): its own client, not
    /// the GM's. `Client_TeleportBlockStatusRep(true)` comes with the sentence's kind 9, from the instance's
    /// look at the punishments (K365 (4)).
    Jailed(Box<pawn::ClientUpdatePunishmentParams>),
}

impl GmClientCall {
    /// The RPC's name, for the logs.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::SpawnMonster(_) => pawn::SpawnMonsterMessageParams::NAME,
            Self::NpcKilled(_) => social::ClientCommandNpcKillParams::NAME,
            Self::ForceDamage(_) => social::ClientGmForceDamageEventParams::NAME,
            Self::AddAttackDamage(_) => social::ClientGmAddAttackDamageEventParams::NAME,
            Self::TargetAttack(_) => social::ClientGetTargetAttackRateDeffenceParams::NAME,
            Self::TargetResistances(_) => social::ClientGetTargetResistancesParams::NAME,
            Self::CheatMove(mode) => mode.rpc(),
            Self::InventoryDetails(_) => social::ClientOutputInventoryDetailsParams::NAME,
            Self::ClassChanged(..) => pawn::ClassChangeClinetParams::NAME,
            Self::UserInfo(_) => social::ClientOutputUserInfoDetailsParams::NAME,
            Self::ZoneList(_) => social::ClientClientGetActiveZoneListParams::NAME,
            Self::AuthorityChanged(_) => social::ClientUpdatePlayerAuthorityParams::NAME,
            Self::ItemPage(_) => social::ClientGetItemDataOnServerParams::NAME,
            Self::SetPage(_) => social::ClientGetSetItemDataOnServerParams::NAME,
            Self::DropPage(_) => social::ClientGetItemDropInfoOnServerParams::NAME,
            Self::Jailed(_) => pawn::ClientUpdatePunishmentParams::NAME,
            Self::Banned(_) => social::ClientCommandBanParams::NAME,
            Self::Unbanned(_) => social::ClientCommandUnBanParams::NAME,
        }
    }
}

/// A ban given or lifted by a full GM's typed `/Banned` or `/UnBanned`, for every player in the game (K377 (2):
/// officially everybody on the server reads it). World hands it to every instance
/// ([`crate::world::WorldHandle::announce_ban`]); each writes the record to the `SocialSystemComponent` of each of
/// its joined players ([`GmClientCall::Banned`], [`GmClientCall::Unbanned`]), whose client prints it in its chat
/// log (`docs/phase-9/re-g-p8-56a-commandban-chatwindow.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanNotice {
    /// The name of the banned or freed character, as stored.
    pub name: String,
    /// Whether the ban was given (`/Banned`) or lifted (`/UnBanned`).
    pub is_banned: bool,
}

impl BanNotice {
    /// The record for one player's client.
    pub fn call(&self) -> GmClientCall {
        let character_name = Some(ro_protocol::FString::new(&self.name));
        if self.is_banned {
            GmClientCall::Banned(social::ClientCommandBanParams { character_name })
        } else {
            GmClientCall::Unbanned(social::ClientCommandUnBanParams { character_name })
        }
    }
}

/// The values of a unit a GM inspects (the admin API's `inspect`).
#[derive(Debug, Clone, PartialEq)]
pub struct UnitReport {
    /// The name: the character's, or the NPC template's.
    pub name: String,
    /// The runtime actor id.
    pub actor_id: u64,
    /// The NPC template of a spawned NPC.
    pub npc: Option<NpcId>,
    /// The level.
    pub level: i32,
    /// HP and its maximum.
    pub health: (i32, i32),
    /// MP and its maximum.
    pub mana: (i32, i32),
    /// Whether it is alive.
    pub alive: bool,
    /// Where it stands.
    pub position: Vec3,
}

/// Why an instance refused a Phase 3 GM order; nothing changed. The text goes to the admin API's
/// caller: no secret in it.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum GmRefusal {
    /// The event service does not start the bonus event.
    #[error(transparent)]
    BonusEvent(crate::world::event::director::StartRefusal),
    /// The catalog has no event for the kind of bonus.
    #[error("no event is set up for this bonus")]
    NoBonusEvent,
    /// The NPC has no combat-ready stat row, so no body of it can spawn.
    #[error("npc {0} has no combat values: nothing spawns")]
    NotSpawnable(i32),
    /// The spawned NPCs' actor ids are used up (K148).
    #[error("no actor id is left for a spawned npc")]
    NoActorId,
    /// No spawned NPC of the instance has the actor id.
    #[error("no spawned npc with actor id {0}")]
    NoSuchNpc(u64),
    /// The unit is dead already.
    #[error("the target is dead")]
    Dead,
    /// The player has a captcha to solve already.
    #[error("a captcha is open for the player already")]
    CaptchaOpen,
    /// A development call goes only to the client of a full GM (K278, K240 (5)): the authority the
    /// instance holds now, at this call.
    #[error("only a full GM's own client gets a development call")]
    DebugCallNotAGm,
    /// A cheat move goes only to the own pawn of a full GM (Phase 8 Task 21, K240 (5), K131): the authority
    /// the instance holds now, at this call.
    #[error("only a full GM's own pawn flies, ghosts or walks by a cheat move")]
    CheatMoveNotAGm,
    /// The set values of a target lie on a monster only: a player's come from its stats and items (Phase 8
    /// Task 22c, guessed).
    #[error("a player's values come from its stats and items: only a monster's are set")]
    NotAMonster,
    /// A value of a set is out of its bounds (Phase 8 Task 22c; checked before, so it does not happen).
    #[error("a value is out of its bounds")]
    OutOfBounds,
    /// The HP of a set is above the unit's maximum (Phase 8 Task 22c).
    #[error("hp {asked} is above the maximum {maximum}")]
    AboveMaximumHealth {
        /// The asked HP.
        asked: i32,
        /// The unit's maximum.
        maximum: i32,
    },
    /// The player's ROW Assistant plays; nobody may sit at the machine.
    #[error("the player's assistant runs: no captcha")]
    AssistantRuns,
    /// The client has not loaded the map.
    #[error("the client of the player is not in the game yet")]
    NotJoined,
    /// The level is above `LevelCap` (K139).
    #[error("level {level} is above the level cap {cap}")]
    AboveLevelCap {
        /// The asked level.
        level: i32,
        /// `LevelCap`.
        cap: i64,
    },
    /// The character wears an item that asks for a base stat (the stat reset's gate 1).
    #[error("the character wears an item that asks for a base stat")]
    WornRequiresStats,
    /// The stat recalc has no row for the asked class or race, or the reset formula no category.
    #[error("the stat recalc has no row for it")]
    NoStatRow,
    /// The character is busy: a pending exchange or a zone transfer.
    #[error("the character is busy")]
    Busy,
    /// The item core refused the grant.
    #[error("the item core refused it: {0}")]
    Txn(crate::item::TxnError),
    /// The character's records could not be written (logged).
    #[error("the character's records could not be written")]
    Records,
    /// The item core did not start the grant (the persistence queue refused it; logged).
    #[error("the item core did not start it")]
    NotStarted,
    /// The race, nation and class would be no `content.class_start` row (K163).
    #[error("the race, nation and class do not form a creatable combination")]
    NotCreatable,
    /// A character of the account has no counterpart in the new nation (K163).
    #[error("character {0} has no counterpart in the new nation")]
    NoCounterpart(i64),
    /// A character of the account leads a clan (K306 (4)): it hands the leadership over first. An ordinary
    /// member leaves its clan with the nation change.
    #[error(
        "character {0} leads a clan: it must hand over the leadership before the nation can change"
    )]
    LeadsAClan(i64),
    /// The reset has nothing to reset (no skill point is held and free points are left).
    #[error("nothing to reset")]
    NothingToReset,
    /// The reset is switched off for the character or the server.
    #[error("the reset is switched off")]
    ResetDisabled,
    /// The premium was not given (Phase 4 Task 14).
    #[error(transparent)]
    PremiumNotGiven(crate::premium::GiveError),
    /// The account has no premium of the kind.
    #[error("the account has no premium of kind {0}")]
    NoSuchPremium(u8),
    /// The premium cannot become the active one: the code the client's own switch gets.
    #[error("the premium cannot be switched to: {0:?}")]
    PremiumSwitch(ro_protocol::enums::ESwitchPremiumResultCode),
    /// The inventory has no such slot (K291, `/RobItem`).
    #[error("the inventory has no slot {0}")]
    NoSuchSlot(i32),
    /// The slot holds no item (K291, `/RobItem`).
    #[error("slot {0} holds no item")]
    EmptySlot(i32),
    /// No living NPC of the template is in the instance (K291, `/NpcKill`).
    #[error("no living npc {0} is here")]
    NoSuchMonster(i32),
    /// The character is not a GM's: only a GM's character is hidden (K291, guessed).
    #[error("only the character of a GM is hidden")]
    NotAGmCharacter,
    /// The character is not hidden (K291, `/UnHide`).
    #[error("the character is not hidden")]
    NotHidden,
    /// No event room runs in the GM's instance (the commands of an event room, Phase 8 Task 21).
    #[error("no event room runs where the GM stands")]
    NoEventRoom,
    /// The fight of the room does not run now: before its start, in a pause, or after its end.
    #[error("the fight of the room does not run now")]
    EventNotRunning,
    /// The room has no teams, or none of the asked ones (`/RebaseUsers`).
    #[error("the room has no such team")]
    NoTeams,
}

/// The answer of an instance to a [`GmOrder`].
#[derive(Debug, Clone, PartialEq)]
pub enum GmReply {
    /// Done.
    Done,
    /// Where the asked character is.
    Located {
        /// The instance's zone.
        zone: ZoneId,
        /// The character's position.
        position: Vec3,
    },
    /// The notice went to this many players.
    NoticeSent {
        /// Players that got it.
        players: usize,
    },
    /// The character is not in this instance.
    NotHere,
    /// The instance or World refused the channel change or move (Phase 2 Task 28).
    ChannelChangeRefused(crate::world::channel_change::ChannelChangeRefusal),
    /// The character's zone transfer or channel change is under way already: nothing was asked.
    TransferUnderWay,
    /// The character has no zone TCP connection (test support): nothing could reach its client,
    /// so nothing changed.
    NoConnection,
    /// A [`GmAction::Transfer`] the instance did not start, or a channel change or move World
    /// refused for another reason than the change's rules, and why (no secret in it).
    TransferRefused {
        /// Why.
        reason: &'static str,
    },
    /// Phase 3 Task 32: the bodies spawned.
    Spawned {
        /// How many.
        count: u16,
    },
    /// Phase 3 Task 32: the values of the inspected unit.
    Inspected(Box<UnitReport>),
    /// Phase 3 Task 32: the items and gold of the character.
    Inventory(Box<InventoryView>),
    /// Phase 8 Task 21: the card of the character, as `Client_OutputUserInfoDetails` shows it.
    Card(Box<social::ClientOutputUserInfoDetailsParams>),
    /// Phase 3 Task 32: the instance refused the order; nothing changed.
    Refused(GmRefusal),
    /// Phase 3 Task 32 fix round 1: the database change of an identity change (K163), for World to
    /// write; nothing changed yet.
    IdentityPlan(Box<ro_db::IdentityChange>),
}
