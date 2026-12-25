//! The buff kinds that write no amount into the calculation (Phase 4 Task 38c): each is read from the
//! type-4 row of its running entry at the place where it acts. The effects have no body in the client,
//! so each reading below is guessed from the skill's text and its row
//! (`docs/phase-3/guessed-values.md`).

use ro_content::{MagicTable, MagicType4, SkillPointCategory};

use super::{BuffSet, BuffType};

/// The percent base of the rows.
const PERCENT: i64 = 100;
/// The same base for a duration's percent.
const PERCENT_U32: u32 = 100;
/// What `Reflecting Blaze` sends back ("back to the enemy as 1200 damage"; the row holds no number).
const REFLECTED_BY_FIRE: i32 = 1200;
/// What `Glacial Reflection` sends back (its text).
const REFLECTED_BY_ICE: i32 = 1000;
/// What `Reflection of Lightning` sends back (its text).
const REFLECTED_BY_LIGHTNING: i32 = 800;

/// The type-4 row of the running entry of `kind`.
pub fn row_of<'a>(
    buffs: &BuffSet,
    kind: BuffType,
    magic: &'a MagicTable,
) -> Option<&'a MagicType4> {
    magic.type4_row_of(buffs.get(kind)?.magic)
}

/// The percent added to the MP of a regeneration tick (kind 172: 50, 100 and 200 stand in
/// `maximum_mana`, the numbers of the three texts).
pub fn mana_regeneration_percent(buffs: &BuffSet, magic: &MagicTable) -> i32 {
    row_of(buffs, BuffType::MANA_REGENERATION, magic).map_or(0, |row| row.maximum_mana.max(0))
}

/// Whether a unit with `buffs` takes no damage from a hit that comes now: `Meditate` and `Last Bastion` from
/// anyone, `Invincible` from a player (`by_player`: a player hits a player). The hit's drain is nothing then.
pub fn takes_no_hit(buffs: &BuffSet, by_player: bool) -> bool {
    [BuffType::MEDITATE, BuffType::ABSORB_HIT]
        .into_iter()
        .chain(by_player.then_some(BuffType::IMMORTAL))
        .any(|kind| buffs.get(kind).is_some())
}

/// What a heal of `hp` HP and `mp` MP gives a unit with `buffs` (kind 217: `maximum_health_percent` 70 of
/// the HP, `maximum_mana_percent` 90 of the MP).
pub fn recovered((hp, mp): (i32, i32), buffs: &BuffSet, magic: &MagicTable) -> (i32, i32) {
    row_of(buffs, BuffType::LESS_RECOVERY, magic).map_or((hp, mp), |row| {
        (
            share(hp, row.maximum_health_percent),
            share(mp, row.maximum_mana_percent),
        )
    })
}

/// `percent` of `amount`, never more than it; 0 is a column the row leaves empty (guessed).
fn share(amount: i32, percent: i32) -> i32 {
    if percent <= 0 {
        return amount;
    }
    let percent = i64::from(percent).min(PERCENT);
    // At most `amount`.
    i32::try_from(i64::from(amount).saturating_mul(percent) / PERCENT).unwrap_or(amount)
}

/// The damage the shield of kind 25 sends back, by the tree of its skill: the row holds no number, the
/// three texts do. `None` without a shield, or for one of another tree.
pub fn reflected(buffs: &BuffSet, magic: &MagicTable) -> Option<i32> {
    let shield = buffs.get(BuffType::REFLECT_HIT)?;
    match magic.get(shield.magic)?.base.category? {
        SkillPointCategory::SkillPointCat1 => Some(REFLECTED_BY_FIRE),
        SkillPointCategory::SkillPointCat2 => Some(REFLECTED_BY_ICE),
        SkillPointCategory::SkillPointCat3 => Some(REFLECTED_BY_LIGHTNING),
        _ => None,
    }
}

/// The percent of its damage a unit with `buffs` gains as HP (kind 222: `special_amount` 1, "heal by 1%
/// depending on damage output").
pub fn healing_hits_percent(buffs: &BuffSet, magic: &MagicTable) -> i32 {
    row_of(buffs, BuffType::HEALING_HITS, magic).map_or(0, |row| row.special_amount.max(0))
}

/// The percent of the damage of the next skill hit that comes off the target's MP (kind 253: `attack`
/// 50, "Mana equal to 50% of damage dealt").
pub fn mana_burn_percent(buffs: &BuffSet, magic: &MagicTable) -> i32 {
    row_of(buffs, BuffType::MANA_BURN_HIT, magic).map_or(0, |row| row.attack.max(0))
}

/// The percent of its time a debuff of another caster keeps when it lands on a unit with `buffs` (kind 236:
/// `special_amount` 80 and 90, `De Buff Reduce %20` and `%10`; K318, guessed); `None` without the entry or
/// with a column outside 1 to 99.
pub fn debuff_time_percent(buffs: &BuffSet, magic: &MagicTable) -> Option<u32> {
    let percent = row_of(buffs, BuffType::SHORTER_DEBUFFS, magic)?.special_amount;
    u32::try_from(percent)
        .ok()
        .filter(|percent| (1..PERCENT_U32).contains(percent))
}
