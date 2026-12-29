//! Fishing (`0x145685760`, the area's tick `0x145688E50`): who may take a slot of an area, how long a
//! fish makes itself waited for, whether it is caught, and what it teaches. The slots themselves and the
//! passing of time are the instance's (`instance::fishing`).

use ro_content::Content;
use ro_content::fishing::{Fish, FishingArea, FishingRod};
use ro_content::profession::level_of;
use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
use ro_protocol::enums::{CraftSytemType, EExternalBonusTypes, MerchantState, MmoFishingState};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::{LocalizedText, ObjectRef};
use ro_util::ItemId;

use super::bonus::DOUBLE_ROLL_MAXIMUM;
use super::wire::CraftCall;
use crate::buff::profession::Raised;
use crate::item::{Container, SlotRef};
use crate::player::Player;
use crate::player::stats::class_category;
use crate::player::tcp_out::MOUNT_NONE;
use crate::random_stream::FRandomStream;
use crate::violation::{Severity, ViolationKind};

/// How far from an area's spline a player may take a slot when the area has no volume (a spline of fewer than
/// two points; no level has one), cm (`guessed`).
pub const REACH_CM: f32 = 1_000.0;

/// How far outside an area's volume the middle of a player may stand and still take a slot, cm (`guessed`):
/// the official server asks the overlap of the player's body with the area's mesh (P9-087), which begins
/// before the middle of the body is inside; the player's capsule is not read.
pub const BODY_MARGIN_CM: f32 = 50.0;

/// How far a fishing player may stray before it stops, cm (`guessed`: the client's own stance ends with a
/// step).
pub const STRAY_CM: f32 = 50.0;

/// The equipment slots of the two hands the body looks into, in its order: 8, then 6.
const HANDS: [u16; 2] = [8, 6];
/// The bounds of a wait, seconds (`0x14BEEB78C` = 2, and the literal 100).
const WAIT_BOUNDS_S: (f64, f64) = (2.0, 100.0);
/// The most experience a catch gives before it is doubled.
const MAXIMUM_EXPERIENCE: i64 = 5_000;
/// `RandRange` of the wear a catch costs the rod (`ItemWoreOut(1, 800 + 0..200)`).
const WEAR: (i32, i32) = (800, 1_000);
/// The highest percent of the catch's roll.
const CATCH_ROLL_MAXIMUM: i32 = 100;
/// `content.bonus_max_limit`: "Gathering Fishing XP Bonus" and "Gathering Fishing Speed Bonus".
const EXPERIENCE_LIMIT: i32 = 13;
const SPEED_LIMIT: i32 = 14;
/// `ReqLevelMax` from which it bounds nothing.
const NO_LEVEL_LIMIT: i32 = 100;

/// Why a player gets no slot, or loses it; the client is told the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FishingStop {
    /// The request names no fishing area of the level.
    UnknownArea,
    /// The area is gone, or the catch cannot be given for a reason that is not the player's.
    Failed,
    /// The channel's rules switch fishing off.
    Disabled,
    /// The area is full.
    AreaFull,
    /// The player rides.
    Mounted,
    /// The player gathers something.
    Gathering,
    /// The player fishes already.
    AlreadyFishing,
    /// The player is dead, trading or at a stall.
    Busy,
    /// No rod of the area in the hands, or a broken one.
    NoRod,
    /// The rod's item is not for the player's fishing level.
    RodNotUsable,
    /// The fishing level is below the rod's.
    RodLevel,
    /// No bait at the start.
    NoBait,
    /// The player is not at the area.
    TooFar,
    /// The bait ran out.
    BaitGone,
    /// No room for the fish.
    NoRoom,
    /// The rod broke.
    RodBroken,
    /// The rod the fishing began with is in neither hand (`guessed`: the official slot goes on with the
    /// bonuses of the rod it began with).
    RodSwapped,
}

impl FishingStop {
    /// The body's own text.
    pub fn text(self) -> &'static str {
        match self {
            Self::UnknownArea | Self::Failed => "Error Fishing",
            Self::Disabled => "Fishing System Disabled",
            Self::AreaFull => "MAX PLAYER SLOT",
            Self::Mounted => "Player State Failed",
            Self::Gathering => "Player State Not Run",
            Self::AlreadyFishing => "Your progress already activated!",
            Self::Busy => "Your character is busy or dead right now. You can't start fishing!",
            Self::NoRod => "Equipment Error",
            Self::RodNotUsable => "You can't use your equipment.",
            Self::RodLevel => "Equipment Level Error",
            // 17.0.1's text (official capture); 17.0.0's body says "bait not found"
            Self::NoBait => "Bait not found.",
            Self::TooFar => "Player FisihingSlot Far",
            Self::BaitGone => "Bait Not found",
            Self::NoRoom => "Your Inventory is full or you have exceeded weight.",
            Self::RodBroken | Self::RodSwapped => "Your weapon is not allowed!",
        }
    }
}

impl FishingStop {
    /// The key of the text in the namespace [`TEXT_NAMESPACE`] (client 17.0.1 sends the text localized). Proven by
    /// the official capture of 2026-12-25 for `PossesPlayer_Log09` (no rod) and `_Log12` (no bait), and for
    /// [`STARTED_KEY`]; the others follow the order of the texts in the body of 17.0.0, in which these three stand
    /// at the same places (guessed). The texts of the area's tick have no known key: `None` (guessed).
    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            Self::Disabled => "PossesPlayer_Log03",
            Self::AreaFull => "PossesPlayer_Log04",
            Self::Mounted => "PossesPlayer_Log05",
            Self::Gathering => "PossesPlayer_Log06",
            Self::AlreadyFishing => "PossesPlayer_Log07",
            Self::Busy => "PossesPlayer_Log08",
            Self::NoRod => "PossesPlayer_Log09",
            Self::RodNotUsable => "PossesPlayer_Log10",
            Self::RodLevel => "PossesPlayer_Log11",
            Self::NoBait => "PossesPlayer_Log12",
            Self::TooFar => "PossesPlayer_Log14",
            Self::UnknownArea | Self::Failed => "PossesPlayer_Log15",
            Self::BaitGone | Self::NoRoom | Self::RodBroken | Self::RodSwapped => return None,
        })
    }
}

impl FishingStop {
    /// The violation a refusal records (R-SEC-3): an area that does not exist.
    pub fn violation(self) -> Option<(ViolationKind, Severity)> {
        (self == Self::UnknownArea).then_some((ViolationKind::MalformedPacket, Severity::Medium))
    }
}

/// The text of a slot taken.
pub const STARTED: &str = "Start Fishing Mode";

/// The key of [`STARTED`] (official capture of 2026-12-25).
pub const STARTED_KEY: &str = "PossesPlayer_Log13";

/// The localization namespace of the fish messages (official capture of 2026-12-25).
pub const TEXT_NAMESPACE: &str = "MMOFishingArea";

/// `Client_PossesFishMessage(MessageFish)`. The text is an `FString` up to client 17.0.0 and a localized
/// `FText` in 17.0.1 (catalog layer of 2026-12-23): namespace [`TEXT_NAMESPACE`], `key` (empty where it is not
/// known), the English source.
pub fn message(key: Option<&str>, text: &str) -> CraftCall {
    CraftCall::FishMessage(social::ClientPossesFishMessageParams {
        message_fish: Some(LocalizedText::localized(
            TEXT_NAMESPACE,
            key.unwrap_or_default(),
            text,
        )),
    })
}

/// `Client_WacthFish(FishState, FishWacth)`; `fish` is the asset of the fish.
pub fn watch(state: MmoFishingState, fish: ObjectRef) -> CraftCall {
    CraftCall::WatchFish(social::ClientWacthFishParams {
        fish_state: Some(state),
        fish_wacth: Some(fish),
    })
}

/// The network path of the data asset `asset` (`package.object`): the client loads it. Its class
/// replicates nothing, so its checksum is 0.
pub fn asset_object(asset: &str) -> Option<ObjectPath> {
    let (package, object) = asset.rsplit_once('.')?;
    Some(ObjectPath::package(package, Load::Loadable).child(
        object,
        Load::Loadable,
        NetworkChecksum::NoReplicatedProperties,
    ))
}

/// Whether `rod` is still in one of the player's hands.
pub fn holds(player: &Player, rod: &FishingRod) -> bool {
    HANDS
        .iter()
        .filter_map(|slot| SlotRef::new(Container::Equipment, *slot))
        .filter_map(|at| player.inventory.get(at))
        .any(|held| held.item == rod.item)
}

/// The rod in the player's hands that the area takes, unbroken.
pub fn rod_in_hand<'c>(
    player: &Player,
    area: &FishingArea,
    content: &'c Content,
) -> Option<&'c FishingRod> {
    let hands: Vec<_> = HANDS
        .iter()
        .filter_map(|slot| SlotRef::new(Container::Equipment, *slot))
        .filter_map(|at| player.inventory.get(at))
        .collect();
    // The body refuses when either hand holds a broken item.
    if hands.iter().any(|held| held.duration <= 0) {
        return None;
    }
    area.rods
        .iter()
        .filter_map(|asset| content.fishing.rod(asset))
        .find(|rod| hands.iter().any(|held| held.item == rod.item))
}

/// The fishing level of `player`.
fn fishing_level(player: &Player, content: &Content) -> i32 {
    let held = player
        .professions
        .get(CraftSytemType::FishCraft)
        .map_or(0, |row| row.experience);
    content
        .professions
        .levels_of(CraftSytemType::FishCraft)
        .map_or(1, |levels| level_of(levels, held))
}

/// Whether the player holds a piece of `bait`.
fn has_bait(player: &Player, bait: Option<ItemId>) -> bool {
    bait.is_none_or(|bait| {
        player
            .inventory
            .iter(Container::Inventory)
            .any(|(_, held)| held.item == bait)
    })
}

/// The checks of a slot request in the body's order; `taken` are the players in the area.
///
/// # Errors
/// [`FishingStop`], the first check that fails.
pub fn admitted<'c>(
    player: &Player,
    area: &FishingArea,
    content: &'c Content,
    taken: usize,
    is_fishing: bool,
) -> Result<&'c FishingRod, FishingStop> {
    if taken >= area.maximum_players {
        return Err(FishingStop::AreaFull);
    }
    if player.activity.mount_item != MOUNT_NONE {
        return Err(FishingStop::Mounted);
    }
    if is_fishing {
        return Err(FishingStop::AlreadyFishing);
    }
    if crate::posture::is_gathering(player.activity.posture) {
        return Err(FishingStop::Gathering);
    }
    if player.is_dead()
        || player.is_busy()
        || player.activity.merchant != MerchantState::MerchantStateNone
    {
        return Err(FishingStop::Busy);
    }
    let rod = rod_in_hand(player, area, content).ok_or(FishingStop::NoRod)?;
    let level = fishing_level(player, content);
    let usable = content.items.get(rod.item).is_some_and(|def| {
        level >= def.item.required_level
            && (def.required_maximum_level >= NO_LEVEL_LIMIT || level <= def.required_maximum_level)
    });
    if !usable {
        return Err(FishingStop::RodNotUsable);
    }
    if level < rod.level {
        return Err(FishingStop::RodLevel);
    }
    if !has_bait(player, area.bait) {
        return Err(FishingStop::NoBait);
    }
    let at = player.unit.position;
    let is_inside = match &area.volume {
        Some(volume) => volume.reaches(at, BODY_MARGIN_CM),
        None => area
            .distance(at)
            .is_some_and(|distance| distance <= REACH_CM),
    };
    if !is_inside {
        return Err(FishingStop::TooFar);
    }
    Ok(rod)
}

/// A whole number of `value` (`cvttss2si`), saturated.
fn whole(value: f32) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "saturating float cast")]
    let whole = value as i32;
    whole
}

/// The set bonus to fishing, percent, bounded by the `content.bonus_max_limit` row `limit`
/// (`0x1457812C0` for the speed, `0x145781C00` for the experience; the profession skill's share of the
/// body has no source on this server, G-P4-111).
fn gear_percent(player: &Player, content: &Content, limit: i32) -> i32 {
    let set = &player.derived.gear.set;
    let own = set
        .gathering_bonus
        .get(usize::from(u8::from(CraftSytemType::FishCraft)))
        .copied()
        .unwrap_or(0);
    let limit = content.bonus_limits.limit(limit).unwrap_or(0).max(0);
    own.saturating_add(set.all_gathering_bonus).clamp(0, limit)
}

/// The rod's own wait, seconds.
fn drawn_wait(rod: &FishingRod, stream: &mut FRandomStream) -> f64 {
    f64::from(stream.rand_range(whole(rod.minimum_wait_s), whole(rod.maximum_wait_s)))
}

/// The wait before the first bite: the body takes the rod's draw as it is.
pub fn first_wait_s(rod: &FishingRod, stream: &mut FRandomStream) -> f64 {
    drawn_wait(rod, stream)
}

/// The wait before the next bite: the draw divided by 1 + every speed percent, 2 ..= 100 seconds. The speed
/// foods join the sum (`guessed`, [`crate::buff::profession`]).
pub fn next_wait_s(
    player: &Player,
    rod: &FishingRod,
    content: &Content,
    stream: &mut FRandomStream,
) -> f64 {
    let category = class_category(u8::from(player.class));
    let by_class = content
        .professions
        .class_speed(CraftSytemType::FishCraft, category);
    let premium = player.premiums.modifiers(&content.premiums);
    let percent = f64::from(by_class)
        + f64::from(premium.fishing_speed_percent())
        + f64::from(gear_percent(player, content, SPEED_LIMIT))
        + f64::from(player.profession_buff_percent(
            CraftSytemType::FishCraft,
            Raised::Speed,
            content,
        ))
        + f64::from(rod.speed_percent);
    let (least, most) = WAIT_BOUNDS_S;
    (drawn_wait(rod, stream) / (percent / 100.0 + 1.0)).clamp(least, most)
}

/// The fish that bites: one of those the rod may catch, each as often as it lies in the draw.
pub fn bite<'a>(
    area: &'a FishingArea,
    rod: &FishingRod,
    stream: &mut FRandomStream,
) -> Option<&'a str> {
    let total = area
        .catchable(rod.level)
        .try_fold(0_i32, |sum, (_, count)| sum.checked_add_unsigned(count))?;
    if total <= 0 {
        return None;
    }
    let mut left = u32::try_from(stream.rand_range(0, total - 1)).ok()?;
    area.catchable(rod.level)
        .find(|(_, count)| {
            let hit = left < *count;
            left = left.saturating_sub(*count);
            hit
        })
        .map(|(fish, _)| fish)
}

/// Whether `fish` is caught: its rate, a percent of it for the premium and one for the success foods, each
/// truncated by itself (the foods `guessed`, [`crate::buff::profession`]), and the rod's.
pub fn is_caught(
    player: &Player,
    rod: &FishingRod,
    fish: &Fish,
    content: &Content,
    stream: &mut FRandomStream,
) -> bool {
    let rate = whole(fish.catch_percent);
    let premium = i32::from(
        player
            .premiums
            .modifiers(&content.premiums)
            .fishing_success_percent(),
    );
    let food = player.profession_buff_percent(CraftSytemType::FishCraft, Raised::Success, content);
    let share = |percent: i32| {
        if rate > 0 {
            rate.saturating_mul(percent) / 100
        } else {
            0
        }
    };
    let chance = rate
        .saturating_add(share(premium))
        .saturating_add(share(food))
        .saturating_add(whole(rod.catch_percent));
    stream.rand_range(0, CATCH_ROLL_MAXIMUM) <= chance
}

/// `percent` of `experience`, whole, at most `experience` itself.
fn bonus(experience: f32, percent: f32) -> i64 {
    let share = (experience * percent * 0.01).trunc();
    i64::from(whole(share.clamp(0.0, experience.max(0.0))))
}

/// The experience a catch gives; `None` once the profession's list is at its end. The experience foods add
/// their percent of the fish's as the premium does (`guessed`, [`crate::buff::profession`]).
pub fn catch_experience(
    player: &Player,
    rod: &FishingRod,
    fish: &Fish,
    content: &Content,
    stream: &mut FRandomStream,
) -> Option<i64> {
    let kind = CraftSytemType::FishCraft;
    let held = player.professions.get(kind)?.experience;
    let last = content.professions.levels_of(kind)?.last()?;
    if held >= last.maximum_experience {
        return None;
    }
    let premium = player.premiums.modifiers(&content.premiums);
    let base = fish.experience;
    let title = player
        .external
        .ext(u8::from(EExternalBonusTypes::GatheringXp), whole(base));
    let share = |percent: i32| bonus(base, f32::from(i16::try_from(percent).unwrap_or(i16::MAX)));
    let gained = i64::from(whole(base))
        .saturating_add(bonus(base, rod.experience_percent))
        .saturating_add(share(gear_percent(player, content, EXPERIENCE_LIMIT)))
        .saturating_add(bonus(base, f32::from(premium.fishing_experience_percent())))
        .saturating_add(share(player.profession_buff_percent(
            kind,
            Raised::Experience,
            content,
        )))
        // A bonus event ([`crate::gain`]); unlike the body's own shares it may be more than the base.
        .saturating_add(
            i64::from(whole(base)).saturating_mul(i64::from(player.area_rates.gathering)) / 100,
        )
        .saturating_add(i64::from(title))
        .clamp(0, MAXIMUM_EXPERIENCE);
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

/// How many fish a catch gives: one, or two.
pub fn catch_count(player: &Player, content: &Content, stream: &mut FRandomStream) -> u32 {
    let premium = player.premiums.modifiers(&content.premiums);
    let doubled = is_doubled(
        player,
        EExternalBonusTypes::GatheringDoubleDropRateBonus,
        player.derived.gear.set.gathering_double_drop_rate,
        premium.gathering_double_drop_percent(),
        stream,
    );
    if doubled { 2 } else { 1 }
}

/// The roll for a double: `RandRange(0, 10000) ≤ title × 100 + set rate + premium × 100`.
pub(crate) fn is_doubled(
    player: &Player,
    kind: EExternalBonusTypes,
    set_rate: i32,
    premium_percent: u16,
    stream: &mut FRandomStream,
) -> bool {
    let chance = i32::from(premium_percent)
        .saturating_mul(100)
        .saturating_add(set_rate);
    let title = player
        .external
        .ext(u8::from(kind), chance)
        .saturating_mul(100);
    stream.rand_range(0, DOUBLE_ROLL_MAXIMUM) <= title.saturating_add(chance)
}

/// The damage a catch wears the rod by.
pub fn rod_wear(stream: &mut FRandomStream) -> i32 {
    let (least, most) = WEAR;
    stream.rand_range(least, most)
}

#[cfg(test)]
mod key_tests {
    use super::*;

    /// The keys the official capture of 2026-12-25 shows (client 17.0.1), and that no two refusals share one.
    #[test]
    fn the_recorded_texts_have_their_official_keys() {
        assert_eq!(FishingStop::NoRod.key(), Some("PossesPlayer_Log09"));
        assert_eq!(FishingStop::NoRod.text(), "Equipment Error");
        assert_eq!(FishingStop::NoBait.key(), Some("PossesPlayer_Log12"));
        assert_eq!(FishingStop::NoBait.text(), "Bait not found.");
        assert_eq!(
            (STARTED_KEY, STARTED),
            ("PossesPlayer_Log13", "Start Fishing Mode")
        );
        assert_eq!(TEXT_NAMESPACE, "MMOFishingArea");
        let texts = [
            FishingStop::Disabled,
            FishingStop::AreaFull,
            FishingStop::Mounted,
            FishingStop::Gathering,
            FishingStop::AlreadyFishing,
            FishingStop::Busy,
            FishingStop::NoRod,
            FishingStop::RodNotUsable,
            FishingStop::RodLevel,
            FishingStop::NoBait,
            FishingStop::TooFar,
            FishingStop::Failed,
        ];
        let mut keys: Vec<_> = texts.iter().filter_map(|t| t.key()).collect();
        keys.push(STARTED_KEY);
        let all = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all);
    }
}
