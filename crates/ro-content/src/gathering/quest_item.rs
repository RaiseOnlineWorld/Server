//! Which items are quest items for gathering (K298 (2)): an item that a quest's bring task asks for and that
//! nothing else uses, no crafting recipe and no NPC shop. In build 2026-12-04 these are the herbs, shells and
//! mushrooms of the collecting quests (`Quest Item` in their client text); the cooking materials, the worm
//! and the stone that quests ask for too are recipe materials or sold, so they stay ordinary
//! (`docs/data/quest-item-sources.md` section 3). The rule is ours (`guessed`): the client data marks no
//! quest item.

use std::collections::BTreeSet;

use ro_util::ItemId;

/// The items of `asked` (what the quests ask for) that are not in `used` (what anything else uses).
pub fn quest_only_items(
    asked: impl IntoIterator<Item = ItemId>,
    used: impl IntoIterator<Item = ItemId>,
) -> BTreeSet<ItemId> {
    let used: BTreeSet<ItemId> = used.into_iter().collect();
    asked
        .into_iter()
        .filter(|item| !used.contains(item))
        .collect()
}
