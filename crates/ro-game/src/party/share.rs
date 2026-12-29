//! How a party shares gold, items and experience (plan Phase 6 Task 6). Pure: the instance tells who of
//! the party is there ([`members_here`]), the functions say who gets what, and the hooks of the loot and
//! the experience turn each share into that member's own Exchange.
//!
//! **Gold and items are a port** of `NpcItemGet` (body `0x1457A1520`, `docs/phase-6/re-party.md` Q9 and
//! P6-R4): the members that share are alive and within 50.0 m of the **victim**; the mode
//! (`LootGoldMode`) splits evenly or by level in `f32`, the division first; what the division leaves is
//! **dropped**, never given to anybody. The pool is the box entry's amount: the generator put the party
//! factor and the cap into it already ([`crate::loot::gold::gold_amount`]), so nothing is multiplied here.
//!
//! **Experience is `guessed`** (P6-R8: the server's path is not in the client): the same members, split
//! by level, no bonus for the party's size unless the setting gives one (K231 (4)).
//!
//! A member in another instance, not in the game or on its way between two zones has no [`Standing`]
//! here and gets nothing (K223 (3): it keeps its place in the party, not a share).

use ro_content::DropLevelLimit;
use ro_protocol::enums::ELootErrorCodes;
use ro_util::CharacterId;

use super::PartyView;
use crate::loot::gold::{PARTY_RANGE_M, mode};
#[cfg(feature = "party-gold-outcome")]
use crate::premium::raised_by;

/// The item kind that goes to the whole party (`0xBE`, the type byte `NpcItemGet` compares). All 134
/// items of this kind are quest items.
pub const PARTY_ITEM_KIND: i32 = 0xBE;
/// The divisor of a percent.
const PERCENT: i128 = 100;

/// Where a member of the party stands when its party earns something.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    /// Its level (`+0x1051`).
    pub level: u8,
    /// Its distance to the victim in metres, a straight line.
    pub distance_to_victim_m: f32,
    /// Alive.
    pub alive: bool,
}

/// A member of the party that plays in the victim's instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShareMember {
    /// The character.
    pub character: CharacterId,
    /// Where it stands.
    pub standing: Standing,
}

impl ShareMember {
    /// Whether the member shares: alive and within [`PARTY_RANGE_M`] of the victim. A distance that is
    /// not a number is never in range.
    pub fn shares(&self) -> bool {
        self.standing.alive && self.standing.distance_to_victim_m <= PARTY_RANGE_M
    }
}

/// The members of `view` that play here, in the party's order. `standing` answers `None` for a member
/// that is not in this instance (another zone or channel, not in the game).
pub fn members_here(
    view: &PartyView,
    mut standing: impl FnMut(CharacterId) -> Option<Standing>,
) -> Vec<ShareMember> {
    view.members
        .iter()
        .filter_map(|member| {
            standing(member.character).map(|standing| ShareMember {
                character: member.character,
                standing,
            })
        })
        .collect()
}

/// How a pool of gold is split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldMode {
    /// Mode 1: evenly.
    Even,
    /// Modes 2 and 3 (compiled value 3): by level.
    ByLevel,
}

impl GoldMode {
    /// The split of the setting `LootGoldMode`; `None` for a mode the body does not know (its generator
    /// drops no gold then).
    pub fn from_setting(value: i64) -> Option<Self> {
        match value {
            mode::ONE => Some(Self::Even),
            mode::TWO | mode::THREE => Some(Self::ByLevel),
            _ => None,
        }
    }
}

/// The shares of `pool` among the members that share, in their order, each at least 1: a share of 0 is
/// nothing to pay. The remainder is dropped, and the shares together are never more than `pool`.
pub fn gold(pool: i64, mode: GoldMode, members: &[ShareMember]) -> Vec<(CharacterId, i64)> {
    let sharers: Vec<&ShareMember> = members.iter().filter(|m| m.shares()).collect();
    if pool <= 0 || sharers.is_empty() {
        return Vec::new();
    }
    if let [only] = sharers.as_slice() {
        return vec![(only.character, pool)];
    }
    let levels: i64 = sharers.iter().map(|m| i64::from(m.standing.level)).sum();
    let mut left = pool;
    let mut shares = Vec::with_capacity(sharers.len());
    for member in &sharers {
        let share = match mode {
            GoldMode::Even => i64::try_from(sharers.len())
                .ok()
                .and_then(|count| pool.checked_div(count))
                .unwrap_or(0),
            GoldMode::ByLevel => by_level(member.standing.level, levels, pool),
        };
        // `f32` rounds: above 2^24 the shares could add up to more than the pool. No gold is made here.
        let share = share.clamp(0, left);
        left = left.saturating_sub(share);
        if share > 0 {
            shares.push((member.character, share));
        }
    }
    shares
}

/// `(level / sum of levels) × amount` in `f32`, truncated, the division first (the body's order).
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "cvtsi2ss and cvttss2si of the body; the cast saturates, and 0 / 0 gives 0"
)]
fn by_level(level: u8, levels: i64, pool: i64) -> i64 {
    (f32::from(level) / levels as f32 * pool as f32) as i64
}

/// What a pick-up of gold gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldSplit {
    /// `LootSoloCoin` for one receiver, `LootPartyCoinDistribution` for a split. No record sends it yet, so
    /// it is kept behind the build flag `party-gold-outcome`, off by default (K357 (8), P9-410).
    #[cfg(feature = "party-gold-outcome")]
    pub outcome: ELootErrorCodes,
    /// Who gets how much, before the member's own bonuses.
    pub shares: Vec<(CharacterId, i64)>,
}

/// Splits the gold `pool` that `taker` picked up among `members`, the party's members here (empty
/// without a party). When nobody of the party shares (`taker` stands beyond the range of the victim, as
/// a magic looter can), `taker` takes it alone, as without a party (`guessed`: the body was not read for it).
pub fn split_gold(
    taker: CharacterId,
    pool: i64,
    mode: GoldMode,
    members: &[ShareMember],
) -> GoldSplit {
    if members.iter().filter(|m| m.shares()).count() > 1 {
        return GoldSplit {
            #[cfg(feature = "party-gold-outcome")]
            outcome: ELootErrorCodes::LootPartyCoinDistribution,
            shares: gold(pool, mode, members),
        };
    }
    let receiver = members
        .iter()
        .find(|m| m.shares())
        .map_or(taker, |m| m.character);
    GoldSplit {
        #[cfg(feature = "party-gold-outcome")]
        outcome: ELootErrorCodes::LootSoloCoin,
        shares: if pool > 0 {
            vec![(receiver, pool)]
        } else {
            Vec::new()
        },
    }
}

/// The percents a member's own share of gold is raised by. A source that does not exist yet stays 0.
/// The body adds two more, `+0x2AC` and the clan object's `+0x3A4`; what they are is not known (P6-R4),
/// so they are not here. The raise the game applies is `loot::pickup::gold_of`; this list is kept behind
/// the build flag `party-gold-outcome`, off by default (K357 (8), P9-410).
#[cfg(feature = "party-gold-outcome")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GoldRates {
    /// Its active premium.
    pub premium: u16,
    /// The server's gold rate (`0x14C48DEF2`).
    pub server: u16,
    /// A running gold event.
    pub event: u16,
    /// Its worn runes and sets (`+0x14B7`).
    pub gear: u16,
    /// Its clan (`+0x1E3C`).
    pub clan: u16,
    /// Its external bonuses of the type `EarnedDropGold` (22).
    pub external: u16,
}

#[cfg(feature = "party-gold-outcome")]
impl GoldRates {
    /// `share` with every bonus: each is its own truncated percent of the share, then all are added.
    pub fn raise(&self, share: i64) -> i64 {
        raised_by(
            share,
            [
                self.premium,
                self.server,
                self.event,
                self.gear,
                self.clan,
                self.external,
            ],
        )
    }
}

/// The shares of the experience `pool` of a party (its part of the kill) among the members that share
/// and that the monster's `limit` lets gain (`maximum_experience_drop_level`), by level (`guessed`).
/// `bonus_percent` raises the pool for every sharer beyond the first (0: no bonus, K231 (4)). One sharer
/// takes the pool as a solo player does. The remainder is dropped; each member's own bonuses come after.
pub fn experience(
    pool: i64,
    limit: DropLevelLimit,
    bonus_percent: u16,
    members: &[ShareMember],
) -> Vec<(CharacterId, i64)> {
    let sharers: Vec<&ShareMember> = members
        .iter()
        .filter(|m| m.shares() && limit.allows(i32::from(m.standing.level)))
        .collect();
    let levels: i128 = sharers.iter().map(|m| i128::from(m.standing.level)).sum();
    if pool <= 0 || levels == 0 {
        return Vec::new();
    }
    let pool = i128::from(pool);
    let others = i128::try_from(sharers.len().saturating_sub(1)).unwrap_or(0);
    let bonus = pool
        .saturating_mul(i128::from(bonus_percent))
        .saturating_mul(others)
        / PERCENT;
    let pool = pool.saturating_add(bonus);
    sharers
        .iter()
        .filter_map(|member| {
            let share = pool.saturating_mul(i128::from(member.standing.level)) / levels;
            let share = i64::try_from(share).unwrap_or(i64::MAX);
            (share > 0).then_some((member.character, share))
        })
        .collect()
}

/// Who gets an item that a player takes out of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiver {
    /// The player that takes it.
    Own,
    /// Another member of its party.
    Given(CharacterId),
    /// Every member of the party that plays here, one item each.
    All,
    /// Nobody: no member that damaged the victim is alive and near it. The entry stays in the box.
    Nobody,
}

impl Receiver {
    /// The client's code of the outcome when the item was received.
    pub fn code(self) -> ELootErrorCodes {
        match self {
            Self::Own => ELootErrorCodes::LootPartyItemGivenToUs,
            Self::Given(_) => ELootErrorCodes::LootPartyItemGivenAway,
            Self::All => ELootErrorCodes::LootPartyAll,
            Self::Nobody => ELootErrorCodes::LootError,
        }
    }
}

/// Who receives an item of `item_kind` that `taker` takes. `damage` is what each player did to the
/// victim, in the order of the first hits; `members` are the party's members here (empty without a
/// party). The member with the largest damage gets it, of two equal ones the later (as the box's owner,
/// [`crate::loot::owner`]); one that is dead, beyond the range, gone or no member any more is passed
/// over.
pub fn receiver(
    taker: CharacterId,
    item_kind: i32,
    damage: &[(CharacterId, i64)],
    members: &[ShareMember],
) -> Receiver {
    if members.is_empty() {
        return Receiver::Own;
    }
    if item_kind == PARTY_ITEM_KIND {
        return Receiver::All;
    }
    let mut best: Option<(CharacterId, i64)> = None;
    for &(character, dealt) in damage {
        let counts = dealt > 0
            && members
                .iter()
                .any(|m| m.character == character && m.shares());
        if counts && best.is_none_or(|(_, most)| dealt >= most) {
            best = Some((character, dealt));
        }
    }
    match best {
        Some((character, _)) if character == taker => Receiver::Own,
        Some((character, _)) => Receiver::Given(character),
        None => Receiver::Nobody,
    }
}

/// Whether a player or a party that dealt `dealt` of the victim's `total` damage can own its box: at
/// least `percent` of it (5: patch notes 7.0.1). For the loot only; the quest credit does not ask it.
pub fn can_own_box(dealt: i64, total: i64, percent: u16) -> bool {
    dealt > 0
        && total > 0
        && i128::from(dealt).saturating_mul(PERCENT)
            >= i128::from(total).saturating_mul(i128::from(percent))
}
