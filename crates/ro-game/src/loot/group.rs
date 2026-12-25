//! The weighted group lottery of the drop generator, `group_pick` of `0x1457921B0` (`fpl` §5.3,
//! K141): the members of a group fill at most 10,000 cells by weight (at most 251 members), the
//! cells are shuffled and one is drawn: 10,001 draws of the monster's stream B. A cell nobody
//! filled gives nothing, so weights below 10,000 in sum leave a chance of nothing. The member
//! conditions are the operator's (K143, K144): level range, zone, nation, gear score, action points
//! and party.

use ro_content::{MonsterGroupMember, Nation};
use ro_util::ZoneId;

use crate::random_stream::{FRandomStream, fraction_of, truncate};

/// Cells of the lottery.
pub const CELLS: usize = 10_000;
/// The most members the lottery reads (`i in 0 ..= min(len - 1, 250)`).
pub const MAX_MEMBERS: usize = 251;
/// The least pieces of a member (`1 <= count`).
const MEMBER_AMOUNT_MIN: u32 = 1;
/// The most pieces of a member (`count <= 9999`).
const MEMBER_AMOUNT_MAX: u32 = 9_999;
/// The pick's scale (`* 10000.0f`).
const CELLS_F32: f32 = 10_000.0;

/// What the lottery reads of the looter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LooterTraits {
    /// `m_bLevel`.
    pub level: u8,
    /// `m_bZone.m_nZoneNumber`.
    pub zone: ZoneId,
    /// `m_bNation`.
    pub nation: Nation,
    /// `m_TotalGearScore`.
    pub gear_score: u32,
    /// `m_iActionPoints`.
    pub action_points: u32,
    /// Entries of the looter's party member list: its members here; 0 without a party (Phase 6 Task 6).
    pub party_size: usize,
}

/// Whether `member` takes part in the lottery for `looter`, in the body's order of tests.
fn takes_part(member: &MonsterGroupMember, looter: &LooterTraits) -> bool {
    let m = &member.member;
    let c = &member.conditions;
    if !member.is_active
        || m.weight == 0
        || m.item.0 == 0
        || !(MEMBER_AMOUNT_MIN..=MEMBER_AMOUNT_MAX).contains(&m.amount)
    {
        return false;
    }
    if c.level_minimum != 0 && c.level_minimum > looter.level {
        return false;
    }
    if c.level_maximum != 0 && looter.level > c.level_maximum {
        return false;
    }
    if c.zone.is_some_and(|zone| zone != looter.zone) {
        return false;
    }
    if c.nation != Nation::All && c.nation != looter.nation {
        return false;
    }
    if c.minimum_gear_score != 0 && c.minimum_gear_score > looter.gear_score {
        return false;
    }
    if c.minimum_action_points != 0 && c.minimum_action_points > looter.action_points {
        return false;
    }
    // A party-only member (the two party bytes, `monster_drop_group_item.md` decision 4).
    if c.minimum_party_size != 0
        && (looter.party_size == 0 || usize::from(c.minimum_party_size) > looter.party_size)
    {
        return false;
    }
    true
}

/// The cells of the lottery of a group's `members` for `looter`, in the order they are filled: per
/// member that takes part, its index and the number of cells its weight fills, the last one cut
/// where the 10,000 cells run out. The cells nobody fills give nothing.
pub fn fill<'a>(
    members: &'a [MonsterGroupMember],
    looter: &'a LooterTraits,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    members
        .iter()
        .enumerate()
        .take(MAX_MEMBERS)
        .filter(move |(_, member)| takes_part(member, looter))
        .scan(0usize, |pos, (i, member)| {
            if *pos >= CELLS {
                return None;
            }
            let weight = usize::try_from(member.member.weight).unwrap_or(CELLS);
            let w = weight.min(CELLS - *pos);
            *pos += w;
            Some((i, w))
        })
}

/// The lottery of a group's `members` for `looter`: the index of the drawn member, or `None` for
/// an empty cell. A group without members takes no draw (the caller does not call it); otherwise
/// the 10,000-step shuffle and the pick take 10,001 draws of `stream_b`.
pub fn draw(
    members: &[MonsterGroupMember],
    looter: &LooterTraits,
    stream_b: &mut FRandomStream,
) -> Option<usize> {
    let mut cells = [0u8; CELLS];
    let mut pos = 0usize;
    for (i, w) in fill(members, looter) {
        // i < 251, so i + 1 fits the cell's byte.
        let mark = u8::try_from(i + 1).unwrap_or(u8::MAX);
        if let Some(run) = cells.get_mut(pos..pos + w) {
            run.fill(mark);
        }
        pos += w;
    }
    let mut remaining: i32 = 10_000;
    for k in 0..CELLS {
        #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
        let step = truncate(fraction_of(stream_b.step()) * remaining as f32);
        let j = usize::try_from(step).map_or(k, |s| k + s);
        if j != k && j < CELLS {
            cells.swap(k, j);
        }
        remaining -= 1;
    }
    let at = usize::try_from(truncate(fraction_of(stream_b.step()) * CELLS_F32)).ok()?;
    let pick = usize::from(*cells.get(at)?);
    pick.checked_sub(1).filter(|p| *p < members.len())
}
