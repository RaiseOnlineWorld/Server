//! Who may gather a node, with which tool, how long a turn takes, and what it gives
//! (`docs/phase-5/re-gathering.md`: the request body `0x145686370`, the tools `0x145674780`, the waits
//! `0x1457CB380`).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::Content;
use ro_content::gathering::{Bounds, DROP_RATE_SUM, GatheringNode, GatheringTool, NodeTool};
use ro_content::profession::level_of;
use ro_protocol::enums::{
    CraftSytemType, EBonusMaximumLimitType as Limit, EExternalBonusTypes, EObjectErrorMessageType,
    ItemFlag, MerchantState,
};
use ro_util::{ItemId, ItemSerial};

use crate::buff::profession::Raised;
use crate::craft::fishing::is_doubled;
use crate::item::{Container, SlotRef};
use crate::player::Player;
use crate::player::stats::class_category;
use crate::player::tcp_out::MOUNT_NONE;
use crate::random_stream::FRandomStream;

/// How far from a node a player may gather it, cm (`0x145686370`).
pub const REACH_CM: f32 = 2_000.0;

/// How far a gathering player may stray before it stops, cm (`guessed`, as for fishing).
pub const STRAY_CM: f32 = 50.0;

/// `CRAFTITEM_TYPE1` … `CRAFTITEM_WOOD`: the equipment slots of the gathering tools.
const TOOL_SLOTS: std::ops::RangeInclusive<u16> = 24..=30;

/// The bounds of a turn, seconds: the least by the patch notes 15.0.0, the most as for a fishing slot
/// (`0x145735AA0`, `guessed` for a node).
const TURN_BOUNDS_S: (f64, f64) = (1.0, 100.0);

/// How much longer a turn takes without a premium, or with Elite (patch notes 9.2.0: 20 s instead of 10).
const WITHOUT_PREMIUM: f64 = 2.0;

/// The grand master level of every player: the system does not exist yet, so a node that asks for one
/// refuses everybody.
const GRAND_MASTER_LEVEL: i32 = 0;

const PERCENT: i64 = 100;

/// Why a player may not gather yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatherWait {
    /// It gathered for another profession a moment ago.
    OtherProfession,
    /// It used a teleport skill a moment ago.
    TeleportSkill,
    /// It changed the channel a moment ago.
    ChannelChange,
}

/// Why a player does not gather, or no longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatherStop {
    /// The request names no node of the level.
    UnknownNode,
    /// The node is further away than [`REACH_CM`].
    TooFar,
    /// The node is emptied.
    Gone,
    /// `MaxPlayerPosses` players gather it.
    Full,
    /// The player gathers or fishes already.
    AlreadyGathering,
    /// The player rides.
    Mounted,
    /// The player is dead, trading, at a stall, or on its way out.
    Busy,
    /// The gear score is below the node's.
    GearScoreLow,
    /// The gear score is above the node's.
    GearScoreHigh,
    /// Fewer action points than the node asks for.
    ActionPointsLow,
    /// More action points than the node takes.
    ActionPointsHigh,
    /// The grand master level is below the node's.
    GrandMasterLow,
    /// The grand master level is above the node's.
    GrandMasterHigh,
    /// The player has to wait so many seconds.
    Wait(GatherWait, u64),
    /// The profession level is below the node's level.
    NodeLevel,
    /// No tool of the profession is worn, or the one the gathering began with is gone.
    NoTool,
    /// The tool is broken.
    ToolBroken,
    /// The tool is too low for the node, or not for the player's level or profession level.
    ToolLevel,
    /// The node has no drop data, or its item cannot be given.
    NoDropData,
    /// No free slot for the item.
    InventoryFull,
    /// The item is too heavy.
    TooHeavy,
    /// The gathering ended in the ordinary way: the node is empty, the player moved, or was hit at half its
    /// health or less.
    Ended,
}

impl GatherStop {
    /// The code of `Client_ObjectEventLogMessage`, by the names of the client's own enum; `None` for a
    /// wait, which has a text of its own ([`Self::text`]).
    pub fn code(self) -> Option<EObjectErrorMessageType> {
        use EObjectErrorMessageType as Code;
        Some(match self {
            Self::UnknownNode | Self::Gone => Code::ObjectHasBeenDestoreyed,
            Self::TooFar => Code::PossesDistanceError,
            Self::Full => Code::PossesMaxUserCount,
            Self::AlreadyGathering => Code::AlreadyAnyObjectPosses,
            Self::Mounted => Code::MountError,
            Self::Busy => Code::BusyOrDead,
            Self::GearScoreLow => Code::GearScoreNotEnough,
            Self::GearScoreHigh => Code::GearScoreToMuch,
            Self::ActionPointsLow => Code::ActionPointsNotEnough,
            Self::ActionPointsHigh => Code::ActionPointsToMuch,
            Self::GrandMasterLow => Code::GrandMasterLevelNotEnough,
            Self::GrandMasterHigh => Code::GrandMasterLevelToMuch,
            Self::Wait(..) => return None,
            Self::NodeLevel => Code::ObjectLevelError,
            Self::NoTool => Code::RequiredItemDataNotFound,
            Self::ToolBroken => Code::RequiredItemDurationBurned,
            Self::ToolLevel => Code::EquipLevelNotInRange,
            Self::NoDropData => Code::InvalidDropData,
            Self::InventoryFull => Code::InventoryFull,
            Self::TooHeavy => Code::WeightFull,
            Self::Ended => Code::SuccessUnPosses,
        })
    }

    /// The line of a wait (`guessed` wording around the parts of the body's texts that were read).
    pub fn text(self) -> Option<String> {
        let Self::Wait(why, seconds) = self else {
            return None;
        };
        Some(match why {
            GatherWait::OtherProfession => {
                format!("You must wait {seconds} sec to collect in a different profession.")
            }
            GatherWait::TeleportSkill => {
                format!("You used a teleport skill. You must wait {seconds} sec to collect.")
            }
            GatherWait::ChannelChange => {
                format!("You changed the channel. You must wait {seconds} sec to collect.")
            }
        })
    }
}

/// What the waits of a player count from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GatherMemory {
    /// The profession it last gathered for, and when that gathering began.
    pub last: Option<(CraftSytemType, Instant)>,
    /// When it last used a teleport skill in this stay.
    pub teleport_skill_at: Option<Instant>,
    /// When it last changed the channel, in this login session.
    pub channel_change_at: Option<Instant>,
}

/// The wait that keeps `player` from gathering for `kind` at `now` (`0x145674780`, `0x1457CB380`): the
/// seconds of its premium, 120 without one, the first less the title's bonus.
fn wait(
    player: &Player,
    memory: &GatherMemory,
    kind: CraftSytemType,
    content: &Content,
    now: Instant,
) -> Option<GatherStop> {
    let [other, teleport, channel] = player
        .premiums
        .modifiers(&content.premiums)
        .gathering_waits_s();
    let title = player.external.ext(
        u8::from(EExternalBonusTypes::DifferentGatheringReduce),
        i32::try_from(other).unwrap_or(i32::MAX),
    );
    let other = other.saturating_sub(u32::try_from(title).unwrap_or(0));
    let last = memory
        .last
        .filter(|(last, _)| *last != kind)
        .map(|(_, at)| at);
    [
        (GatherWait::ChannelChange, memory.channel_change_at, channel),
        (
            GatherWait::TeleportSkill,
            memory.teleport_skill_at,
            teleport,
        ),
        (GatherWait::OtherProfession, last, other),
    ]
    .into_iter()
    .find_map(|(why, since, seconds)| {
        let passed = now.saturating_duration_since(since?);
        let left = Duration::from_secs(u64::from(seconds)).checked_sub(passed)?;
        let whole = left
            .as_secs()
            .saturating_add(u64::from(left.subsec_nanos() > 0));
        (whole > 0).then_some(GatherStop::Wait(why, whole))
    })
}

/// `value` against `bounds`, where 0 is no bound.
fn within(value: i32, bounds: Bounds, low: GatherStop, high: GatherStop) -> Result<(), GatherStop> {
    if bounds.least > 0 && value < bounds.least {
        return Err(low);
    }
    if bounds.most > 0 && value > bounds.most {
        return Err(high);
    }
    Ok(())
}

/// What a request meets at the node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtNode {
    /// Where the node stands now.
    pub location: Vec3,
    /// The players that gather it.
    pub gatherers: usize,
    /// Whether it still holds a turn.
    pub is_open: bool,
}

/// The checks of a request in the body's order; the tool comes after them ([`work`]).
///
/// # Errors
/// [`GatherStop`], the first check that fails.
pub fn admitted(
    player: &Player,
    node: &GatheringNode,
    memory: &GatherMemory,
    content: &Content,
    at_node: AtNode,
    now: Instant,
) -> Result<(), GatherStop> {
    let distance = player.unit.position.distance(at_node.location);
    // A position that is no number is not near.
    if !matches!(distance.partial_cmp(&REACH_CM), Some(order) if order.is_le()) {
        return Err(GatherStop::TooFar);
    }
    if !at_node.is_open {
        return Err(GatherStop::Gone);
    }
    if at_node.gatherers >= node.maximum_players {
        return Err(GatherStop::Full);
    }
    if crate::posture::is_gathering(player.activity.posture) {
        return Err(GatherStop::AlreadyGathering);
    }
    if player.activity.mount_item != MOUNT_NONE {
        return Err(GatherStop::Mounted);
    }
    if player.is_dead()
        || player.is_busy()
        || player.activity.merchant != MerchantState::MerchantStateNone
    {
        return Err(GatherStop::Busy);
    }
    within(
        player.combat.gear_score,
        node.gear_score,
        GatherStop::GearScoreLow,
        GatherStop::GearScoreHigh,
    )?;
    within(
        player.action_points,
        node.action_points,
        GatherStop::ActionPointsLow,
        GatherStop::ActionPointsHigh,
    )?;
    within(
        GRAND_MASTER_LEVEL,
        node.grand_master_level,
        GatherStop::GrandMasterLow,
        GatherStop::GrandMasterHigh,
    )?;
    if let Some(stop) = wait(player, memory, node.kind, content, now) {
        return Err(stop);
    }
    if profession_level(player, node.kind, content) < node.level {
        return Err(GatherStop::NodeLevel);
    }
    Ok(())
}

/// The level of `player` in the profession `kind`.
fn profession_level(player: &Player, kind: CraftSytemType, content: &Content) -> i32 {
    let held = player.professions.get(kind).map_or(0, |row| row.experience);
    content
        .professions
        .levels_of(kind)
        .map_or(1, |levels| level_of(levels, held))
}

/// What a player works a node with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Work<'c> {
    /// The node's entry.
    pub entry: &'c NodeTool,
    /// The worn tool; `None` for the bare hands.
    pub tool: Option<(ItemSerial, &'c GatheringTool)>,
}

/// The worn tool of the node's profession and the entry it uses. A node that also takes bare hands (its
/// entry without a tool) takes them when no worn tool fits.
///
/// # Errors
/// [`GatherStop`]: no tool, a broken one, one that does not fit, or a node without any entry.
pub fn work<'c>(
    player: &Player,
    node: &'c GatheringNode,
    content: &'c Content,
) -> Result<Work<'c>, GatherStop> {
    if node.tools.is_empty() {
        return Err(GatherStop::NoDropData);
    }
    with_tool(player, node, content).or_else(|stop| {
        let bare = node.tools.iter().find(|entry| entry.tool.is_none());
        bare.map(|entry| Work { entry, tool: None }).ok_or(stop)
    })
}

fn with_tool<'c>(
    player: &Player,
    node: &'c GatheringNode,
    content: &'c Content,
) -> Result<Work<'c>, GatherStop> {
    let (held, tool) = TOOL_SLOTS
        .filter_map(|index| SlotRef::new(Container::Equipment, index))
        .filter_map(|at| player.inventory.get(at))
        .filter_map(|held| Some((held, content.gathering.tool(held.item)?)))
        .find(|(_, tool)| tool.kind == node.kind)
        .ok_or(GatherStop::NoTool)?;
    if held.duration <= 0 {
        return Err(GatherStop::ToolBroken);
    }
    let fits = |value: i32, (least, most): (i32, i32)| (least..=most).contains(&value);
    if !fits(player.level, tool.player_levels)
        || !fits(
            profession_level(player, node.kind, content),
            tool.profession_levels,
        )
    {
        return Err(GatherStop::ToolLevel);
    }
    let entry = content
        .gathering
        .entry(node, tool)
        .ok_or(GatherStop::ToolLevel)?;
    Ok(Work {
        entry,
        tool: Some((held.serial, tool)),
    })
}

/// The rows of `content.bonus_max_limit` that bound the set bonus of a gathering profession: its
/// experience, its speed.
fn set_limits(kind: CraftSytemType) -> Option<(Limit, Limit)> {
    Some(match kind {
        CraftSytemType::WoodCutter => (Limit::CraftWoodCuttingXp, Limit::CraftWoodCuttingSpeed),
        CraftSytemType::MineCraft => (Limit::CraftMiningXp, Limit::CraftMiningSpeed),
        // The profession of the hammers (kind 152): quarrying.
        CraftSytemType::FarmCraft => (Limit::CraftQuarryingXp, Limit::CraftQuarryingSpeed),
        CraftSytemType::Skinning => (Limit::CraftSkinningXp, Limit::CraftSkinningSpeed),
        CraftSytemType::Archaeology => (Limit::CraftArchaeologyXp, Limit::CraftArchaeologySpeed),
        CraftSytemType::Herbalism => (Limit::CraftHerbalismXp, Limit::CraftHerbalismSpeed),
        CraftSytemType::Harvesting => (Limit::CraftHarvestingXp, Limit::CraftHarvestingSpeed),
        _ => return None,
    })
}

/// The set bonus to gathering for `kind`, percent, bounded by the row `limit`.
fn set_percent(
    player: &Player,
    kind: CraftSytemType,
    limit: Option<Limit>,
    content: &Content,
) -> i32 {
    let set = &player.derived.gear.set;
    let own = set
        .gathering_bonus
        .get(usize::from(u8::from(kind)))
        .copied()
        .unwrap_or(0);
    let limit = limit
        .and_then(|limit| content.bonus_limits.limit(i32::from(u8::from(limit))))
        .unwrap_or(0)
        .max(0);
    own.saturating_add(set.all_gathering_bonus).clamp(0, limit)
}

/// Whether a hit ends the gathering of `player`: not while more than half of its health is left (patch notes
/// 15.0.0).
pub fn is_disturbed(player: &Player) -> bool {
    i64::from(player.unit.health).saturating_mul(2) <= i64::from(player.unit.max_health)
}

/// How long one turn of `work` takes, seconds: the entry's time, twice as long without a premium
/// ([`WITHOUT_PREMIUM`]), divided by 1 + every speed percent, within [`TURN_BOUNDS_S`]. Observed for a tomato
/// with a tool of 20 %: 8 s × 2 / 1.2 = 13.3 s (`docs/phase-5/re-gathering.md` section 1d). The speed foods
/// and scrolls join the sum (`guessed`, [`crate::buff::profession`]); the tool's percent is its row of
/// `GATHERING_TOOLBONUS` where it has one (K265 (1), [`ro_content::gathering::GatheringTable::bonus_of`]).
pub fn turn_s(player: &Player, kind: CraftSytemType, work: &Work<'_>, content: &Content) -> f64 {
    let by_class = content
        .professions
        .class_speed(kind, class_category(u8::from(player.class)));
    let premium = player.premiums.modifiers(&content.premiums);
    let limit = set_limits(kind).map(|(_, speed)| speed);
    // The bonus is itself a percent, so a percent entry of it counts as its number.
    let title = player
        .external
        .ext(u8::from(EExternalBonusTypes::GatheringTurnSpeedBonus), 100);
    let percent = f64::from(by_class)
        + f64::from(premium.gathering_speed_percent())
        + f64::from(set_percent(player, kind, limit, content))
        + f64::from(player.derived.gear.rune.gathering_speed)
        + f64::from(title)
        + f64::from(player.profession_buff_percent(kind, Raised::Speed, content))
        + f64::from(work.tool.map_or(0, |(_, tool)| {
            content.gathering.bonus_of(tool).speed_percent
        }));
    let (least, most) = TURN_BOUNDS_S;
    let base = if player.premiums.gathers_at_full_speed() {
        work.entry.turn_s
    } else {
        work.entry.turn_s * WITHOUT_PREMIUM
    };
    (base / (percent.max(0.0) / 100.0 + 1.0)).clamp(least, most)
}

/// The experience one turn of `work` gives; `None` once the profession's list is at its end. Every percent
/// takes the entry's own number, the experience foods' too (`guessed`, [`crate::buff::profession`]).
pub fn turn_experience(
    player: &Player,
    kind: CraftSytemType,
    work: &Work<'_>,
    content: &Content,
    stream: &mut FRandomStream,
) -> Option<i64> {
    let held = player.professions.get(kind)?.experience;
    let last = content.professions.levels_of(kind)?.last()?;
    if held >= last.maximum_experience {
        return None;
    }
    let base = work.entry.experience.max(0);
    let premium = player.premiums.modifiers(&content.premiums);
    let limit = set_limits(kind).map(|(experience, _)| experience);
    let title = player.external.ext(
        u8::from(EExternalBonusTypes::GatheringXp),
        i32::try_from(base).unwrap_or(i32::MAX),
    );
    let share = |percent: i32| base.saturating_mul(i64::from(percent.max(0))) / PERCENT;
    let gained = base
        .saturating_add(share(work.tool.map_or(0, |(_, tool)| {
            content.gathering.bonus_of(tool).experience_percent
        })))
        .saturating_add(share(set_percent(player, kind, limit, content)))
        .saturating_add(share(player.derived.gear.rune.gathering_experience))
        .saturating_add(share(i32::from(premium.gathering_experience_percent())))
        .saturating_add(share(player.profession_buff_percent(
            kind,
            Raised::Experience,
            content,
        )))
        .saturating_add(i64::from(title.max(0)));
    let doubled = is_doubled(
        player,
        EExternalBonusTypes::GatheringDoubleXpRateBonus,
        player.derived.gear.set.gathering_double_experience_rate,
        premium.gathering_double_experience_percent(),
        stream,
    );
    Some(if doubled {
        gained.saturating_mul(2)
    } else {
        gained
    })
}

/// What one turn gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Yield {
    /// The item.
    pub item: ItemId,
    /// The pieces before the roll for the double.
    pub count: u32,
    /// The flag of the item given.
    pub flag: ItemFlag,
}

/// Every item one turn of `work` at `node` may give, with its weight, and the sum of the weights the draw is
/// made over. An operator's rule comes first; without one it is the node's own list, each entry as likely
/// as every other (decided, K239 (4)), so a node with one item always gives it.
fn chances(node: &GatheringNode, work: &Work<'_>, content: &Content) -> (Vec<(Yield, u32)>, u32) {
    let tool = work.tool.map(|(_, tool)| tool.item);
    if let Some(drops) = content.gathering.operator_drops(node, tool) {
        let chances = drops
            .iter()
            .map(|drop| {
                let gives = Yield {
                    item: drop.item,
                    count: drop.count,
                    flag: drop.flag,
                };
                (gives, drop.rate)
            })
            .collect();
        return (chances, DROP_RATE_SUM);
    }
    let chances = work
        .entry
        .drops
        .iter()
        .filter_map(|drop| {
            let gives = Yield {
                item: drop.item?,
                count: 1,
                flag: drop.flag,
            };
            Some((gives, 1))
        })
        .collect();
    // An entry without an item keeps its share: that turn gives nothing.
    let sum = u32::try_from(work.entry.drops.len()).unwrap_or(u32::MAX);
    (chances, sum)
}

/// The items a turn may give.
///
/// # Errors
/// [`GatherStop::NoDropData`] when there is none.
pub fn possible(
    node: &GatheringNode,
    work: &Work<'_>,
    content: &Content,
) -> Result<Vec<Yield>, GatherStop> {
    let (chances, _) = chances(node, work, content);
    if chances.is_empty() {
        return Err(GatherStop::NoDropData);
    }
    Ok(chances.into_iter().map(|(gives, _)| gives).collect())
}

/// Draws what one turn gives; `None` is nothing.
pub fn draw(
    node: &GatheringNode,
    work: &Work<'_>,
    content: &Content,
    stream: &mut FRandomStream,
) -> Option<Yield> {
    let (chances, sum) = chances(node, work, content);
    let last = i32::try_from(sum).ok()?.checked_sub(1)?;
    let mut left = u32::try_from(stream.rand_range(0, last)).ok()?;
    chances
        .into_iter()
        .find(|(_, weight)| {
            let hit = left < *weight;
            left = left.saturating_sub(*weight);
            hit
        })
        .map(|(gives, _)| gives)
}
