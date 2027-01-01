//! Why the cast validation refused a cast ([`super::cast::validate`]; plan Phase 3 Tasks 25, 25b):
//! one variant per gate, its s2c 0x20 `failed_type` and whether the request is one the client never
//! sends (a typed violation, R-SEC-3). Split out of `cast.rs` (R-RUST-12), unchanged.

use ro_protocol::enums::{
    ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType, SkillFailedType,
};
use ro_protocol::facts;
use ro_protocol::tcp::WriteLogFromServer;

use crate::combat::target::TargetRefusal;
use crate::player::Player;

/// Why the chain refused a cast; every refusal is answered with s2c 0x20.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastRefusal {
    /// The skill has no first effect type or its first effect row is missing (step a, c).
    NoEffect,
    /// Gate 0: the skill's leg is not built (a type-3 direct type without a model, G-P3-84).
    LegNotBuilt,
    /// Gate 0: the skill's first effect is a row of types 5 to 9 or 18 this server does not execute
    /// (Task 31, [`super::unbuilt`]).
    NotBuilt(super::unbuilt::Unbuilt),
    /// Gate 1: the area skill rule refuses the skill here.
    AreaRule,
    /// Gate 2: a landing without an open cast.
    NoOpenCast,
    /// Gate 2: a landing of another skill than the open one.
    OtherSkillOpen,
    /// Gate 2: the caster moved during the cast.
    Interrupted,
    /// Gate 2: a stun or a freeze landed on the caster during the cast (patch 17.0.0, row 15).
    LockedDuringCast,
    /// Gate 2: a landing later than one state interval after the client gave the cast up (c2s 0x16).
    GivenUp,
    /// Gate 2: the skill's content cast time is beyond what the clock can measure (an open whose
    /// timeout, or a landing whose lenient floor, the clock cannot hold; final review A I-3).
    CastTimeOutOfRange,
    /// Gate 3: the caster cannot act (stunned or frozen; blinded, K281, but for an item's use, K282).
    CannotAct,
    /// Gate 3: a weapon skill of a silenced caster (`BuffType` 32).
    Silenced,
    /// Gate 3: a warp of a caster that cannot teleport (`BuffType` 218).
    NoTeleport,
    /// Gate 3: the caster is dead.
    Dead,
    /// Gate 3 (K323): the caster rides; only its mount and pet skills and the use of an item that is
    /// no attack pass ([`super::gates::mounted`]).
    Mounted,
    /// Gate 3 (Phase 8 Task 19): a punishment of the caster forbids the cast: kind 5 every skill but a
    /// mount's, a pet's and the use of an item that is no attack, kind 9 a skill that teleports the caster
    /// ([`super::gates::punished`]). The client's line of the punishment goes before the s2c 0x20.
    Punished(crate::punished_action::PunishedAction),
    /// Gate 3: the caster of a self revive lives (Task 31, type-5 kind 4).
    NotDead,
    /// Gate 10: the corpse moral's target lives (Task 31: a resurrection skips the living).
    TargetAlive,
    /// Gate 3: the skill belongs to another class.
    OtherClass,
    /// Gate 3: the caster's level is below the skill's.
    LevelTooLow,
    /// Gate 3: the caster's level is outside the levels of the gain item (Phase 4 Task 37).
    ItemLevel,
    /// Gate 3: the caster has not learned the skill (points of its category).
    NotLearned,
    /// Gate 3: the skill waits for its skill quest ([`super::active`]).
    NotUnlocked,
    /// Gate 3: the caster's awakening level is below the skill's.
    AwakeningTooLow,
    /// Before the gates: a skill without a class that is no item's and no mount's or pet's, or an operator
    /// skill ([`super::active::castable`]).
    NotAPlayerSkill,
    /// Before the gates: a mount, pet or emote skill without its living entry.
    NoEntry,
    /// Gate 5: the skill belongs to the other nation.
    OtherNation,
    /// Gate 6: the caster or the enemy target blinks (K111).
    Blinking,
    /// Gate 7: the weapon the skill needs is not worn.
    WeaponMissing,
    /// Gate 8: a buff of the skill's `BuffType` is active on the single target (Task 28).
    BuffActive,
    /// Gate 8b (K168, K170): a consumable's heal over time while one already runs on the target.
    HealOverTimeActive,
    /// Gate 9: the skill is on cooldown.
    Cooldown,
    /// Gate 9: an arrow release within the archery release floor of the last one (Task 25b).
    ReleaseFloor,
    /// Gate 9b: the caster holds its most placed actors (Task 31, review m-2).
    LiveCap,
    /// Gate 9c: a warp to the resurrection point inside the town return's window (Phase 4 Task 38c).
    TownWindow,
    /// Gate 9c: a warp to the resurrection point in a level without a town point of the nation.
    NoTownPoint,
    /// Gate 10: a skill of one party member at a unit outside the caster's party (Phase 6 Task 7b).
    NotInParty,
    /// Gate 10: a party skill about another member without one: at the caster itself, or a party warp of
    /// the whole party with nobody else here (Phase 6 Task 7b).
    NoPartyMember,
    /// Gate 10: the target does not fit the skill's `Moral`.
    WrongTarget(TargetRefusal),
    /// Gate 10: a percent of the HP is not taken from a boss (`Bloodlust`, [`super::type3::spares`]).
    BossImmune,
    /// Gate 10: the skill's `Moral` names a relationship this task does not build.
    MoralNotBuilt,
    /// Gate 11: the item the skill uses is not in the inventory.
    ItemMissing,
    /// Gate 12: not enough MP.
    NotEnoughMana,
    /// Gate 12: a sacrifice of HP would take all the caster's HP (Task 25b).
    NotEnoughHealth,
    /// Gate 13: the target is beyond the reach.
    OutOfRange,
    /// Gate 14: the ground point lies beyond the range and its slack.
    GroundTooFar,
    /// Gate 14b (K306): the caster's destination (a forward or backward warp's, a dash's end, a
    /// portal's exit) has no ground under it.
    NoDestination,
    /// The caster's room keeps it out of the fight (`EventSide::Out`): a rider at the gate of the mount race before it
    /// opens (PN 3.2.2) or through its finish (PN 5.0.3).
    OutOfTheRace,
}

impl CastRefusal {
    /// The `failed_type` of the s2c 0x20 refusal: `RangeFailed` for the range gates, else
    /// `UnknowFailed` (`blk3` R3-06; the captured refusals all carry 0). A leg that is not built is
    /// `UnknowFailed` too (registered guess, review I-6).
    pub fn failed_type(self) -> SkillFailedType {
        match self {
            Self::OutOfRange | Self::GroundTooFar => SkillFailedType::RangeFailed,
            _ => SkillFailedType::UnknowFailed,
        }
    }

    /// The punished action whose client line the caster is told with the refusal
    /// ([`crate::effect::Effect::PunishedNotice`]).
    pub(crate) fn punished(self) -> Option<crate::punished_action::PunishedAction> {
        match self {
            Self::Punished(action) => Some(action),
            _ => None,
        }
    }

    /// Whether the player reads why, before the s2c 0x20 ([`Player::buff_active_line`]).
    pub(crate) fn has_line(self) -> bool {
        self == Self::BuffActive
    }

    /// Whether the refusal names a request the client never sends (another class's skill, a skill
    /// the player has not learned, a monster's, a landing without an open cast): a typed violation
    /// (R-SEC-3). A quest skill that is not unlocked is none until Phase 5 loads the unlocks: every
    /// player's quest skills are closed until then, and an honest press would count.
    pub fn is_impossible(self) -> bool {
        matches!(
            self,
            Self::NoOpenCast
                | Self::OtherSkillOpen
                | Self::OtherClass
                | Self::NotLearned
                | Self::OtherNation
                | Self::NotAPlayerSkill
        )
    }

    /// The log value of the refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoEffect => "no_effect",
            Self::LegNotBuilt => "leg_not_built",
            Self::NotBuilt(unbuilt) => unbuilt.as_str(),
            Self::AreaRule => "area_rule",
            Self::NoOpenCast => "no_open_cast",
            Self::OtherSkillOpen => "other_skill_open",
            Self::Interrupted => "interrupted",
            Self::LockedDuringCast => "locked_during_cast",
            Self::GivenUp => "given_up",
            Self::CastTimeOutOfRange => "cast_time_out_of_range",
            Self::CannotAct => "cannot_act",
            Self::Silenced => "silenced",
            Self::NoTeleport => "no_teleport",
            Self::Dead => "dead",
            Self::Mounted => "mounted",
            Self::Punished(crate::punished_action::PunishedAction::Teleport) => "punished_teleport",
            Self::Punished(_) => "punished",
            Self::NotDead => "not_dead",
            Self::TargetAlive => "target_alive",
            Self::OtherClass => "other_class",
            Self::LevelTooLow => "level_too_low",
            Self::ItemLevel => "item_level",
            Self::NotLearned => "not_learned",
            Self::OtherNation => "other_nation",
            Self::NotUnlocked => "not_unlocked",
            Self::AwakeningTooLow => "awakening_too_low",
            Self::NotAPlayerSkill => "not_a_player_skill",
            Self::NoEntry => "no_entry",
            Self::Blinking => "blinking",
            Self::WeaponMissing => "weapon_missing",
            Self::BuffActive => "buff_active",
            Self::HealOverTimeActive => "heal_over_time_active",
            Self::Cooldown => "cooldown",
            Self::ReleaseFloor => "release_floor",
            Self::LiveCap => "live_cap",
            Self::TownWindow => "town_window",
            Self::NoTownPoint => "no_town_point",
            Self::NotInParty => "target_not_in_party",
            Self::NoPartyMember => "no_party_member",
            Self::WrongTarget(refusal) => refusal.as_str(),
            Self::BossImmune => "boss_immune",
            Self::MoralNotBuilt => "moral_not_built",
            Self::ItemMissing => "item_missing",
            Self::NotEnoughMana => "not_enough_mana",
            Self::NotEnoughHealth => "not_enough_health",
            Self::OutOfRange => "out_of_range",
            Self::GroundTooFar => "ground_too_far",
            Self::NoDestination => "no_destination",
            Self::OutOfTheRace => "out_of_the_race",
        }
    }
}

impl Player {
    /// s2c 0x27/0x15 of a cast whose buff kind already runs on its target: the official status line
    /// (`tcp.write_log.buff_active_text`, recorded 11 times for a scroll and 55 times for a class skill on 2026-12-22, 199 times for class
    /// skills on 2026-12-12), sent before the failed s2c 0x20.
    pub fn buff_active_line(&self) -> WriteLogFromServer {
        WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: facts::TCP_WRITE_LOG_BUFF_ACTIVE_TEXT.into(),
            system_message_type: u8::from(ENativeSystemMessageType::Error),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Status),
        }
    }

    /// s2c 0x27/0x15 of a use of an item whose levels, `minimum` (`ReqLevel`) to `maximum`
    /// (`ReqLevelMax`), do not admit this player's level: the client's own text
    /// `CheckSkillPrerequisites_Log01` rendered from `tcp.write_log.item_level_text` with the level and
    /// the two bounds, sent before the failed s2c 0x20 in the form of the other refusal lines (guessed:
    /// no such refusal was recorded; the catalog fact names the evidence).
    pub fn item_level_line(&self, minimum: i32, maximum: i32) -> WriteLogFromServer {
        let text = crate::teleport::render_decimals(
            facts::TCP_WRITE_LOG_ITEM_LEVEL_TEXT,
            &[self.level, minimum, maximum],
        );
        WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: text.as_str().into(),
            system_message_type: u8::from(ENativeSystemMessageType::Error),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Status),
        }
    }
}
