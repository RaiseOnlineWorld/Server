//! What one turn of gathering gives (K298 (2), decided 2026-12-24): a turn always yields something, in a random
//! number of pieces; a quest item comes by a chance that is usually met and can miss.
//!
//! An operator's rule ([`GatheringTable::operator_drops`]) gives its own items, pieces and chances. Without one
//! the node's list holds: its entries without an item are left out, every other entry is as likely as the next
//! (K239 (4)), an ordinary item comes in [`PIECES`] pieces, and a quest item
//! ([`GatheringTable::is_quest_item`]) in one piece with the chance [`QUEST_ITEM_PERCENT`]. A quest item that
//! misses leaves the turn to an ordinary item of the list, drawn again; a list of quest items alone then gives
//! nothing. `docs/phase-3/guessed-values.md` holds the guesses (rows "P5 T15b").

use ro_content::gathering::{DROP_RATE_SUM, GatheringNode, GatheringTable};
use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use super::rules::{GatherStop, Work};
use crate::random_stream::FRandomStream;

/// The pieces of an ordinary item one turn gives, the least and the most (`guessed`; K298 (2): "random pieces
/// and amounts").
pub const PIECES: (u8, u8) = (1, 3);

/// The chance of a quest item in a turn, percent (`guessed`; K298 (2): "usually high, but it can miss").
pub const QUEST_ITEM_PERCENT: i32 = 80;

/// The pieces of a quest item one turn gives (`guessed`).
const QUEST_ITEM_PIECES: u32 = 1;

const PERCENT: i32 = 100;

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

/// Where an outcome of the draw comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// An operator's drop group: its pieces and its chance.
    Operator,
    /// An ordinary item of the node's list.
    Ordinary,
    /// A quest item of the node's list.
    Quest,
}

/// One outcome of the draw with its weight.
#[derive(Debug, Clone, Copy)]
struct Chance {
    gives: Yield,
    weight: u32,
    source: Source,
}

/// Every outcome of one turn of `work` at `node` and the sum of the weights the draw is made over; an
/// ordinary item carries its least pieces.
fn chances(node: &GatheringNode, work: &Work<'_>, table: &GatheringTable) -> (Vec<Chance>, u32) {
    let tool = work.tool.map(|(_, tool)| tool.item);
    if let Some(drops) = table.operator_drops(node, tool) {
        let chances = drops
            .iter()
            .map(|drop| Chance {
                gives: Yield {
                    item: drop.item,
                    count: drop.count,
                    flag: drop.flag,
                },
                weight: drop.rate,
                source: Source::Operator,
            })
            .collect();
        return (chances, DROP_RATE_SUM);
    }
    let (least, _) = PIECES;
    let chances: Vec<Chance> = work
        .entry
        .drops
        .iter()
        .filter_map(|drop| {
            let item = drop.item?;
            let (count, source) = if table.is_quest_item(item) {
                (QUEST_ITEM_PIECES, Source::Quest)
            } else {
                (u32::from(least), Source::Ordinary)
            };
            Some(Chance {
                gives: Yield {
                    item,
                    count,
                    flag: drop.flag,
                },
                weight: 1,
                source,
            })
        })
        .collect();
    let sum = weight_of(&chances);
    (chances, sum)
}

fn weight_of<'c>(chances: impl IntoIterator<Item = &'c Chance>) -> u32 {
    chances
        .into_iter()
        .fold(0_u32, |sum, chance| sum.saturating_add(chance.weight))
}

/// One of `chances` by its weight out of `sum`; `None` for nothing to draw, or a draw past them (an operator's
/// group whose chances leave a rest).
fn pick<'c>(
    chances: impl IntoIterator<Item = &'c Chance>,
    sum: u32,
    stream: &mut FRandomStream,
) -> Option<&'c Chance> {
    let last = i32::try_from(sum).ok()?.checked_sub(1)?;
    if last < 0 {
        return None;
    }
    let mut left = u32::try_from(stream.rand_range(0, last)).ok()?;
    chances.into_iter().find(|chance| {
        let hit = left < chance.weight;
        left = left.saturating_sub(chance.weight);
        hit
    })
}

/// `gives` with a drawn number of [`PIECES`].
fn with_pieces(gives: Yield, stream: &mut FRandomStream) -> Yield {
    let (least, most) = PIECES;
    let drawn = stream.rand_range(i32::from(least), i32::from(most));
    Yield {
        count: u32::try_from(drawn).unwrap_or(u32::from(least)),
        ..gives
    }
}

/// The items a turn may give, each with its least pieces: what a player's room is checked for.
///
/// # Errors
/// [`GatherStop::NoDropData`] when there is none.
pub fn possible(
    node: &GatheringNode,
    work: &Work<'_>,
    table: &GatheringTable,
) -> Result<Vec<Yield>, GatherStop> {
    let (chances, _) = chances(node, work, table);
    if chances.is_empty() {
        return Err(GatherStop::NoDropData);
    }
    Ok(chances.into_iter().map(|chance| chance.gives).collect())
}

/// Draws what one turn gives; `None` is nothing.
pub fn draw(
    node: &GatheringNode,
    work: &Work<'_>,
    table: &GatheringTable,
    stream: &mut FRandomStream,
) -> Option<Yield> {
    let (chances, sum) = chances(node, work, table);
    let drawn = pick(&chances, sum, stream)?;
    match drawn.source {
        Source::Operator => Some(drawn.gives),
        Source::Ordinary => Some(with_pieces(drawn.gives, stream)),
        Source::Quest => {
            if stream.rand_range(0, PERCENT - 1) < QUEST_ITEM_PERCENT {
                return Some(drawn.gives);
            }
            let ordinary = || {
                chances
                    .iter()
                    .filter(|chance| chance.source == Source::Ordinary)
            };
            let again = pick(ordinary(), weight_of(ordinary()), stream)?;
            Some(with_pieces(again.gives, stream))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use glam::Vec3;
    use ro_content::gathering::{GatheringRows, NodeDrop, NodeTool};
    use ro_protocol::enums::CraftSytemType;

    use super::*;

    const ORE: ItemId = ItemId(650_004_010);
    const STONE: ItemId = ItemId(389_043_000);
    /// Peppermint: a quest asks for it, nothing else uses it.
    const HERB: ItemId = ItemId(616_500_000);
    /// Enough turns that every outcome of a draw shows.
    const TURNS: u32 = 2_000;

    fn entry(items: &[Option<ItemId>]) -> NodeTool {
        NodeTool {
            tool: None,
            experience: 0,
            turn_s: 1.0,
            drops: items
                .iter()
                .map(|item| NodeDrop {
                    item: *item,
                    flag: ItemFlag::ItemFlagNone,
                })
                .collect(),
        }
    }

    fn table(quest_items: Vec<ItemId>) -> GatheringTable {
        GatheringTable::new(GatheringRows {
            quest_items,
            ..GatheringRows::default()
        })
    }

    /// [`TURNS`] turns of `entry`: every yield, and the turns that gave nothing.
    fn turns(entry: &NodeTool, table: &GatheringTable) -> (Vec<Yield>, u32) {
        let node = GatheringNode::bare("Node_C_1", CraftSytemType::Herbalism, Vec3::ZERO);
        let work = Work { entry, tool: None };
        let mut stream = FRandomStream::with_seed(7);
        let mut given = Vec::new();
        let mut nothing = 0;
        for _ in 0..TURNS {
            match draw(&node, &work, table, &mut stream) {
                Some(gives) => given.push(gives),
                None => nothing += 1,
            }
        }
        (given, nothing)
    }

    /// How many turns gave each item.
    fn by_item(given: &[Yield]) -> BTreeMap<ItemId, u32> {
        let mut turns = BTreeMap::new();
        for gives in given {
            *turns.entry(gives.item).or_insert(0) += 1;
        }
        turns
    }

    /// K298 (2): a turn always yields something; an entry of the list without an item is no outcome.
    #[test]
    fn a_turn_never_draws_an_empty_entry() {
        let list = entry(&[None, Some(ORE), None, None, Some(STONE)]);
        let (given, nothing) = turns(&list, &table(Vec::new()));
        assert_eq!(nothing, 0);
        let items: Vec<ItemId> = by_item(&given).into_keys().collect();
        assert_eq!(items, [STONE, ORE], "vacuum guard: both items come");
    }

    /// K298 (2): an ordinary item comes in a random number of pieces, every number of [`PIECES`].
    #[test]
    fn an_ordinary_item_comes_in_a_random_number_of_pieces() {
        let (given, nothing) = turns(&entry(&[Some(ORE)]), &table(Vec::new()));
        assert_eq!(nothing, 0);
        let (least, most) = PIECES;
        let counts: BTreeSet<u32> = given.iter().map(|gives| gives.count).collect();
        let every: BTreeSet<u32> = (u32::from(least)..=u32::from(most)).collect();
        assert_eq!(counts, every);
        assert!(most > least, "vacuum guard: the number varies");
    }

    /// K298 (2): a quest item comes by a chance that is usually met and can miss, one piece at a time.
    #[test]
    fn a_quest_item_comes_by_a_chance_that_can_miss() {
        let (given, nothing) = turns(&entry(&[Some(HERB)]), &table(vec![HERB]));
        let hits = u32::try_from(given.len()).unwrap();
        assert_eq!(hits + nothing, TURNS);
        assert!(
            given
                .iter()
                .all(|gives| gives.item == HERB && gives.count == 1)
        );
        assert!(nothing > 0, "it can miss");
        assert!(hits > nothing, "usually it comes");
    }

    /// A quest item that misses leaves the turn to an ordinary item of the list, so the turn still yields.
    #[test]
    fn a_missed_quest_item_gives_an_ordinary_item_of_the_list() {
        let (given, nothing) = turns(&entry(&[Some(HERB), Some(ORE)]), &table(vec![HERB]));
        assert_eq!(nothing, 0);
        let turns = by_item(&given);
        let (herb, ore) = (turns[&HERB], turns[&ORE]);
        assert!(herb > 0, "vacuum guard: the quest item comes too");
        assert!(
            ore > herb,
            "the ore takes the herb's misses: {ore} against {herb}"
        );
    }

    /// The room a player needs is checked for the least pieces of each item a turn may give.
    #[test]
    fn the_possible_items_carry_their_least_pieces() {
        let node = GatheringNode::bare("Node_C_1", CraftSytemType::Herbalism, Vec3::ZERO);
        let list = entry(&[None, Some(HERB), Some(ORE)]);
        let work = Work {
            entry: &list,
            tool: None,
        };
        let found = possible(&node, &work, &table(vec![HERB])).unwrap();
        let (least, _) = PIECES;
        let items: Vec<(ItemId, u32)> = found.iter().map(|g| (g.item, g.count)).collect();
        assert_eq!(items, [(HERB, 1), (ORE, u32::from(least))]);
        let empty = entry(&[None, None]);
        let work = Work {
            entry: &empty,
            tool: None,
        };
        assert_eq!(
            possible(&node, &work, &table(Vec::new())),
            Err(GatherStop::NoDropData)
        );
    }
}
