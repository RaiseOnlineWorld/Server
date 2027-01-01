//! The GM command shared by the admin API and the in-game GM panel (spec 14, plan Task 29
//! controller addition (3)): [`GmCommand`] names the action and its target, [`super::execute`]
//! carries it out through World to the target's instance ([`super::GmOrder`]); what it did is a
//! [`GmOutcome`], why it was not done a [`GmError`].
//!
//! A command that changes a player answers "accepted" once the target's instance has queued it;
//! the client learns of it in that instance's next replicate phase (plan T29-3: "accepted, not
//! completed"). Phase 3 (plan Task 32) adds the monster spawn, the kills, the character changes,
//! the items and gold, the inspection of a unit and the inventory view.

use super::{CharacterChange, GmRefusal, GmTarget, Grant, InventoryView, SpawnOrder, UnitReport};
use super::{notice_in_bounds, position_in_bounds};
use crate::world::{PeerCharacter, WorldError};
use glam::Vec3;
use ro_content::{Nation, PlayerClass, Race};
use ro_util::{CharacterId, Gold, ItemId, NpcId, ZoneId};

/// A GM command (spec 14): what both carriers ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum GmCommand {
    /// The players in the game.
    Players,
    /// Move `character` to `position` of `zone` (its own zone when `zone` is `None`). A position
    /// is required within the zone; another zone goes to the [`super::ZoneTransfer`] seam.
    Teleport {
        /// The moved character.
        character: CharacterId,
        /// The destination zone, if another one.
        zone: Option<ZoneId>,
        /// The destination.
        position: Option<Vec3>,
    },
    /// Place `character` at `position` of its zone.
    MoveToPosition {
        /// The moved character.
        character: CharacterId,
        /// The destination.
        position: Vec3,
    },
    /// Bring `character` to where `to` stands: the panel's `Server_GmTeleport` (a GM action, run on
    /// any server; review M-9) and the admin API's `summon` (a development route, T29-3).
    Summon {
        /// The moved character.
        character: CharacterId,
        /// The character it goes to.
        to: CharacterId,
    },
    /// A notice to every player of every instance (`global`) or of `scope`'s instance.
    Notice {
        /// The text.
        text: String,
        /// Every instance.
        global: bool,
        /// The character whose instance gets a notice that is not global.
        scope: Option<CharacterId>,
        /// The top banner (`ShowTopNotice`; the admin API's notice is one).
        top: bool,
    },
    /// Disconnect `character` (a leave with its final save).
    Disconnect {
        /// The disconnected character.
        character: CharacterId,
    },
    /// Move `character` to channel `channel` of its zone (the admin API's `channel`; Phase 2
    /// Task 28): the client's channel change path.
    Channel {
        /// The moved character.
        character: CharacterId,
        /// The channel it goes to.
        channel: crate::world::ChannelNo,
    },
    /// What World knows of `character` (the admin API's answer; the panel's
    /// `Server_GmGetUserInfo` gets none, its reply is not decoded).
    UserInfo {
        /// The asked character.
        character: CharacterId,
    },
    /// Development only: judge `character`'s moves against `run_cm_s` (`None` ends it).
    SpeedLimitOverride {
        /// The character.
        character: CharacterId,
        /// The limit in cm/s.
        run_cm_s: Option<u32>,
    },
    /// Phase 3: `count` bodies of `npc` spawn in the instance of `near`, within `radius_cm` of
    /// `at` (where `near` stands when `None`), through the spawn manager ([`super::spawn`]).
    SpawnMonster {
        /// The character whose instance gets them.
        near: CharacterId,
        /// What spawns.
        npc: NpcId,
        /// How many (1 to [`super::MAX_GM_SPAWN_COUNT`]).
        count: u16,
        /// The centre.
        at: Option<Vec3>,
        /// The radius around the centre, cm.
        radius_cm: f32,
    },
    /// Phase 3: the spawned NPC of actor id `actor_id` in the instance of `near` dies (Task 26).
    KillNpc {
        /// The character whose instance holds it.
        near: CharacterId,
        /// Its runtime actor id.
        actor_id: u64,
    },
    /// Phase 3: `character` dies (Task 26).
    KillPlayer {
        /// The character.
        character: CharacterId,
    },
    /// Phase 3: `character`'s level becomes `level` ([`super::character`]).
    SetLevel {
        /// The character.
        character: CharacterId,
        /// The new level (1 to `LevelCap`).
        level: i32,
    },
    /// Phase 3: `character`'s class becomes `class` (resynced).
    SetClass {
        /// The character.
        character: CharacterId,
        /// The new class.
        class: PlayerClass,
    },
    /// Phase 3: `character`'s nation becomes `nation` (resynced).
    SetNation {
        /// The character.
        character: CharacterId,
        /// The new nation.
        nation: Nation,
    },
    /// Phase 3: `character`'s race becomes `race` (resynced).
    SetRace {
        /// The character.
        character: CharacterId,
        /// The new race.
        race: Race,
    },
    /// Phase 3: a free stat (`stats`) or skill reset of `character` (Task 27's formulas).
    ResetStatSkill {
        /// The character.
        character: CharacterId,
        /// The stat points; otherwise the skill points.
        stats: bool,
    },
    /// Phase 3: `count` pieces of `item` for `character`, an Exchange of its instance's item core
    /// ([`super::items`]); an offline character is refused.
    GiveItem {
        /// The character.
        character: CharacterId,
        /// The item.
        item: ItemId,
        /// The pieces (at least 1).
        count: u32,
    },
    /// P11-024: the panel's `Server_GmGiveRewardEx` of experience, battle points or action points to
    /// `character` ([`super::reward`]); its gold is [`Self::GiveGold`]. An offline character is refused.
    GiveReward {
        /// The character.
        character: CharacterId,
        /// What it gets.
        reward: super::Reward,
    },
    /// Phase 3: `amount` gold for `character` (negative: taken), an Exchange of its instance's item
    /// core; an offline character is refused.
    GiveGold {
        /// The character.
        character: CharacterId,
        /// The gold.
        amount: Gold,
    },
    /// Phase 8 Task 20: `character` has to solve a captcha of `kind` ([`crate::captcha`]).
    Captcha {
        /// The character.
        character: CharacterId,
        /// The kind, 1 to 5.
        kind: ro_protocol::enums::ECaptchaType,
    },
    /// Development only (K278, [`super::debug_call`]): `repeat` sends of `call` to the own client of
    /// `character`, who must be a full GM at this call.
    DebugCall {
        /// The GM whose client gets the call.
        character: CharacterId,
        /// The call and its parameters.
        call: super::DebugCall,
        /// How many times it is sent (1 to [`super::MAX_DEBUG_CALL_REPEAT`]): the calls are unreliable.
        repeat: u8,
    },
    /// Phase 3: one HP change of `−damage` on `character` with no source (Task 24's HP-change
    /// body; [`super::character`]).
    ForceDamage {
        /// The character.
        character: CharacterId,
        /// The damage (0 or more).
        damage: i32,
    },
    /// Phase 8 Task 22c: `damage` added to the attack of `character`'s hits in memory until it leaves, 0 none
    /// ([`super::target`]; the panel's `Server_UpdateForceAttackDamageGMEvent`).
    AddAttackDamage {
        /// The character.
        character: CharacterId,
        /// The attack added (0 or more).
        damage: i32,
    },
    /// Phase 8 Task 21: the engine's cheat move `mode` on the own pawn of `character`, who must be a full GM
    /// at this call (K240 (5); the admin API's `cheat_move`).
    CheatMove {
        /// The GM whose pawn moves so.
        character: CharacterId,
        /// Fly, ghost or walk.
        mode: super::CheatMove,
    },
    /// Phase 4 Task 14: an order on the premiums of `character`'s account ([`super::premium`]); an
    /// offline character is refused.
    Premium {
        /// The character.
        character: CharacterId,
        /// What to do.
        order: super::PremiumOrder,
    },
    /// Phase 5 Task 17: an operation on the quests of `character` ([`super::QuestOrder`]); an offline
    /// character is refused.
    Quests {
        /// The character.
        character: CharacterId,
        /// What to do.
        order: super::QuestOrder,
    },
    /// Phase 3: the values of `target` ([`super::UnitReport`]).
    InspectTarget {
        /// The unit.
        target: GmTarget,
    },
    /// Phase 3: the items and gold of `character` ([`super::InventoryView`]).
    UserInventory {
        /// The character.
        character: CharacterId,
    },
    /// K291 (`/RobItem <Slot>`): the item in inventory slot `slot` of `character` is destroyed, as by the
    /// client's own `DestroyInventoryStack(slot)` (the slot counted as that call counts it, guessed).
    DestroyItem {
        /// The character.
        character: CharacterId,
        /// The inventory slot, as the client counts it.
        slot: i32,
    },
    /// K291 (`/NpcKill`): the living monster of `npc` nearest to `near` in its instance dies (Task 26);
    /// the GM's client hears `Client_CommandNpcKill`.
    KillNearest {
        /// The GM, whose instance holds it.
        near: CharacterId,
        /// The monster's number.
        npc: NpcId,
    },
    /// K291 (`/Hide`, `/UnHide`): `character`, a GM's, takes the GM mode `HideGmMode` (`hide`) or leaves it
    /// for `NoGmMode` (guessed, `docs/phase-8/gm-chat-commands.md`).
    Hide {
        /// The character.
        character: CharacterId,
        /// Hidden; otherwise shown again.
        hide: bool,
    },
    /// K291 `/spy <name>` (K368, P9-452): the macro watch of `character` is armed for the GM `gm`, or ended when
    /// it runs.
    Spy {
        /// The watched character.
        character: CharacterId,
        /// The GM who watches.
        gm: CharacterId,
    },
}

impl GmCommand {
    /// The command's name, for the audit line.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Players => "players",
            Self::Teleport { .. } => "teleport",
            Self::MoveToPosition { .. } => "move_to_position",
            Self::Summon { .. } => "summon",
            Self::Notice { .. } => "notice",
            Self::Disconnect { .. } => "kick",
            Self::Channel { .. } => "channel",
            Self::UserInfo { .. } => "user_info",
            Self::SpeedLimitOverride { .. } => "speed_limit_override",
            Self::SpawnMonster { .. } => "spawn",
            Self::KillNpc { .. } | Self::KillPlayer { .. } => "kill",
            Self::SetLevel { .. } => "level",
            Self::SetClass { .. } => "class",
            Self::SetNation { .. } => "nation",
            Self::SetRace { .. } => "race",
            Self::ResetStatSkill { .. } => "reset_stat_skill",
            Self::GiveItem { .. } => "give_item",
            Self::GiveGold { .. } => "gold",
            Self::GiveReward { .. } => "reward",
            Self::ForceDamage { .. } => "force_damage",
            Self::AddAttackDamage { .. } => "add_attack_damage",
            Self::CheatMove { .. } => "cheat_move",
            Self::Captcha { .. } => "captcha",
            Self::DebugCall { .. } => "debug_call",
            Self::Premium { order, .. } => order.name(),
            Self::Quests { order, .. } => order.name(),
            Self::InspectTarget { .. } => "inspect",
            Self::UserInventory { .. } => "inventory",
            Self::DestroyItem { .. } => "rob_item",
            Self::KillNearest { .. } => "npc_kill",
            Self::Hide { hide: true, .. } => "hide",
            Self::Hide { hide: false, .. } => "unhide",
            Self::Spy { .. } => "spy",
        }
    }

    /// The instance order of a Phase 3 command (plan Task 32) and the character whose instance
    /// carries it out; `None` for a Phase 2 command.
    pub fn phase3_order(&self) -> Option<(CharacterId, super::GmAction)> {
        use super::GmAction;
        let change = |character: CharacterId, change: CharacterChange| {
            (character, GmAction::Change { character, change })
        };
        Some(match *self {
            Self::SpawnMonster {
                near,
                npc,
                count,
                at,
                radius_cm,
            } => (
                near,
                GmAction::Spawn(SpawnOrder {
                    near,
                    npc,
                    count,
                    at,
                    radius_cm,
                }),
            ),
            Self::KillNpc { near, actor_id } => (
                near,
                GmAction::Kill {
                    target: GmTarget::Npc { near, actor_id },
                },
            ),
            Self::KillPlayer { character } => change(character, CharacterChange::Kill),
            Self::SetLevel { character, level } => change(character, CharacterChange::Level(level)),
            Self::SetClass { character, class } => change(character, CharacterChange::Class(class)),
            Self::SetNation { character, nation } => {
                change(character, CharacterChange::Nation(nation))
            }
            Self::SetRace { character, race } => change(character, CharacterChange::Race(race)),
            Self::ResetStatSkill { character, stats } => {
                change(character, CharacterChange::ResetPoints { stats })
            }
            Self::ForceDamage { character, damage } => {
                change(character, CharacterChange::ForceDamage(damage))
            }
            Self::AddAttackDamage { character, damage } => {
                change(character, CharacterChange::AddAttackDamage(damage))
            }
            Self::CheatMove { character, mode } => {
                change(character, CharacterChange::CheatMove(mode))
            }
            Self::GiveReward { character, reward } => {
                change(character, CharacterChange::Reward(reward))
            }
            Self::Captcha { character, kind } => change(character, CharacterChange::Captcha(kind)),
            Self::DebugCall {
                character,
                call,
                repeat,
            } => change(character, CharacterChange::DebugCall { call, repeat }),
            Self::Premium { character, order } => {
                change(character, CharacterChange::Premium(order))
            }
            Self::Quests { character, order } => change(character, CharacterChange::Quests(order)),
            Self::GiveItem {
                character,
                item,
                count,
            } => (
                character,
                GmAction::Grant {
                    character,
                    grant: Grant::Item { item, count },
                },
            ),
            Self::GiveGold { character, amount } => (
                character,
                GmAction::Grant {
                    character,
                    grant: Grant::Gold(amount),
                },
            ),
            Self::InspectTarget { target } => (target.character(), GmAction::Inspect { target }),
            Self::UserInventory { character } => (character, GmAction::Inventory { character }),
            Self::DestroyItem { character, slot } => {
                (character, GmAction::DestroyItem { character, slot })
            }
            Self::KillNearest { near, npc } => (near, GmAction::KillNearest { near, npc }),
            Self::Hide { character, hide } => (character, GmAction::Hide { character, hide }),
            Self::Spy { character, gm } => (character, GmAction::Spy { character, gm }),
            _ => return None,
        })
    }

    /// Whether only a development server runs it (R-SEC-2). A summon is a GM action of the panel;
    /// only the admin API's `summon` route is development-only, by its registration.
    pub const fn development_only(&self) -> bool {
        matches!(
            self,
            Self::SpeedLimitOverride { .. } | Self::DebugCall { .. }
        )
    }

    /// The bounds both carriers share (review M-1): a position finite and within
    /// ±[`super::MAX_COORDINATE_CM`], a notice of 1 to [`super::MAX_NOTICE_CHARS`] characters.
    ///
    /// # Errors
    /// [`GmError::OutOfBounds`] or [`GmError::NoticeLength`].
    pub fn check(&self) -> Result<(), GmError> {
        match self {
            Self::Teleport {
                position: Some(position),
                ..
            }
            | Self::MoveToPosition { position, .. } => check_position(*position),
            Self::Notice { text, .. } => check_notice(text),
            Self::SpawnMonster {
                near,
                npc,
                count,
                at,
                radius_cm,
            } => SpawnOrder {
                near: *near,
                npc: *npc,
                count: *count,
                at: *at,
                radius_cm: *radius_cm,
            }
            .check(),
            Self::SetLevel { level, .. } => CharacterChange::Level(*level).check(),
            Self::SetNation { nation, .. } => CharacterChange::Nation(*nation).check(),
            Self::ForceDamage { damage, .. } => CharacterChange::ForceDamage(*damage).check(),
            Self::AddAttackDamage { damage, .. } => {
                CharacterChange::AddAttackDamage(*damage).check()
            }
            Self::Premium { order, .. } => order.check(),
            Self::Captcha { kind, .. } => CharacterChange::Captcha(*kind).check(),
            Self::DebugCall { repeat, .. } => super::debug_call::check_repeat(*repeat),
            Self::GiveItem { item, count, .. } => Grant::Item {
                item: *item,
                count: *count,
            }
            .check(),
            Self::GiveGold { amount, .. } => Grant::Gold(*amount).check(),
            Self::GiveReward { reward, .. } => reward.check(),
            Self::DestroyItem { slot, .. } if u16::try_from(*slot).is_err() => {
                Err(GmError::OutOfRange("slot"))
            }
            _ => Ok(()),
        }
    }
}

/// [`GmError::OutOfBounds`] unless `position` is within the bounds.
pub(super) fn check_position(position: Vec3) -> Result<(), GmError> {
    if position_in_bounds(position) {
        Ok(())
    } else {
        Err(GmError::OutOfBounds)
    }
}

/// [`GmError::NoticeLength`] unless `text` is within the bounds.
pub(super) fn check_notice(text: &str) -> Result<(), GmError> {
    if notice_in_bounds(text) {
        Ok(())
    } else {
        Err(GmError::NoticeLength)
    }
}

/// What a command did.
#[derive(Debug, Clone, PartialEq)]
pub enum GmOutcome {
    /// The players in the game.
    Players(Vec<PeerCharacter>),
    /// The target's instance accepted the change; its client learns of it in that instance's next
    /// replicate phase.
    Accepted,
    /// The notice went to this many players.
    NoticeSent {
        /// Players that got it.
        players: usize,
    },
    /// What World knows of the character.
    UserInfo(PeerCharacter),
    /// Phase 3: the bodies a spawn created.
    Spawned {
        /// How many.
        count: u16,
    },
    /// Phase 3: the values of an inspected unit.
    Inspected(Box<UnitReport>),
    /// Phase 3: the items and gold of a character.
    Inventory(Box<InventoryView>),
    /// Phase 8 Task 21: a line for the GM.
    Text(String),
}

/// Why a command was not carried out. The text goes to the admin API's caller: no secret in it.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GmError {
    /// The character is not in the game.
    #[error("character {0} is not in the game")]
    NotInGame(i64),
    /// The character left its instance before the command reached it.
    #[error("character {0} left its instance")]
    Left(i64),
    /// The character has no zone TCP connection: nothing could reach its client.
    #[error("character {0} has no zone TCP connection")]
    NoConnection(i64),
    /// No player of this name plays.
    #[error("no player named `{0}` plays")]
    UnknownName(String),
    /// A teleport within the zone needs a position.
    #[error("a teleport within the zone needs a position")]
    NoPosition,
    /// A position that is not finite or beyond the world bound.
    #[error(
        "a position must be finite and within ±{} cm",
        super::MAX_COORDINATE_CM
    )]
    OutOfBounds,
    /// A notice text that is empty or too long.
    #[error("a notice needs 1 to {} characters", super::MAX_NOTICE_CHARS)]
    NoticeLength,
    /// A notice that is not global needs a character whose instance gets it.
    #[error("a notice that is not global needs a character whose instance gets it")]
    NoScope,
    /// A move refused: another instance (another zone, or another channel of the same zone) needs
    /// the zone change (Task 27) or the channel change (Task 28), or the instance refused the move
    /// (a dead character, also for a placement within its own zone: final re-review N-1 and its
    /// follow-up).
    #[error("move into zone {zone} refused: {reason}")]
    CrossZone {
        /// The asked zone.
        zone: i32,
        /// Why.
        reason: String,
    },
    /// The channel change was refused (Phase 2 Task 28).
    #[error("channel change refused: {0}")]
    ChannelChange(crate::world::channel_change::ChannelChangeRefusal),
    /// The character's zone transfer or channel change is under way already (Phase 2 Task 28).
    #[error("a zone transfer of character {0} is under way")]
    TransferUnderWay(i64),
    /// The destination channel of a channel change or a GM's channel move has no free seat
    /// (Phase 2 Task 28 fix round 1).
    #[error("channel {channel} of zone {zone} is full")]
    ChannelFull {
        /// The zone (its main number).
        zone: i32,
        /// The full channel.
        channel: u16,
    },
    /// A development command in production (R-SEC-2).
    #[error("development command refused in production")]
    DevelopmentOnly,
    /// A value outside its bounds (Phase 3: a count, a radius, a level, a class, a race, a nation,
    /// a damage, a gold amount).
    #[error("`{0}` is out of its range")]
    OutOfRange(&'static str),
    /// An item or gold change of a character that is not in the game: it would bypass its
    /// instance's item core, the economy log and the anti-dupe rules (Phase 3 Task 32).
    #[error(
        "character {0} is not in the game: log in first (items and gold change only in the game)"
    )]
    LogInFirst(i64),
    /// The character's instance refused the order; nothing changed (Phase 3).
    #[error("{0}")]
    Refused(GmRefusal),
    /// A part of a GM call whose parameters' meanings are open is not served (R-PROTO-1).
    #[error("not served: {0}")]
    NotServed(&'static str),
    /// The GM gave as much as one may within an hour (Phase 8 Task 21); nothing was given.
    #[error("no more than {0} pieces within an hour; the admin of the server can give more")]
    HourlyLimit(u32),
    /// Whoever sent it is no full GM any more.
    #[error("only a full GM may do that")]
    NotAGm,
    /// The change of an authority was refused.
    #[error("{0}")]
    Authority(ro_db::AuthorityRefusal),
    /// The order about Exile Island was refused.
    #[error("{0}")]
    Jail(ro_db::jail::JailRefusal),
    /// A punishment was refused by Phase 6's one way in (`ro_db::moderation`).
    #[error("{0}")]
    Punishment(ro_db::moderation::PunishmentRefusal),
    /// World or an instance is gone.
    #[error("{0}")]
    Unavailable(String),
}

impl From<WorldError> for GmError {
    fn from(e: WorldError) -> Self {
        Self::Unavailable(e.to_string())
    }
}
