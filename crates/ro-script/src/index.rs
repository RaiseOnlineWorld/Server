//! What the scripts may name: the quests of the catalog by key and the items of the catalog.

use std::collections::{HashMap, HashSet};

use ro_content::Content;
use ro_util::{ItemId, QuestId, QuestKey};

use crate::error::ScriptError;

/// The quest keys and item ids of the content the scripts are loaded against.
#[derive(Debug, Clone, Default)]
pub struct QuestIndex {
    quests: HashMap<QuestKey, QuestId>,
    items: HashSet<ItemId>,
}

impl QuestIndex {
    /// The index of these quests (their present keys, never former ones) and items.
    ///
    /// # Errors
    /// [`ScriptError::AmbiguousKey`] when two quests have the same key.
    pub fn new(
        quests: impl IntoIterator<Item = (QuestKey, QuestId)>,
        items: impl IntoIterator<Item = ItemId>,
    ) -> Result<Self, ScriptError> {
        let mut by_key = HashMap::new();
        for (key, quest) in quests {
            let name = key.to_string();
            if by_key.insert(key, quest).is_some() {
                return Err(ScriptError::AmbiguousKey(name));
            }
        }
        Ok(Self {
            quests: by_key,
            items: items.into_iter().collect(),
        })
    }

    /// The index of a loaded content. The catalog holds the quests with a known mistake too, and any other
    /// broken quest stops the load of the content, so no quest is missing here.
    ///
    /// # Errors
    /// As [`Self::new`].
    pub fn of(content: &Content) -> Result<Self, ScriptError> {
        Self::new(
            content
                .quests
                .iter()
                .map(|quest| (quest.key.clone(), quest.id)),
            content.items.iter().map(|item| item.item.item_id),
        )
    }

    /// The quest with this key.
    pub fn quest(&self, key: &str) -> Option<QuestId> {
        self.quests.get(key).copied()
    }

    /// Whether the catalog has the item.
    pub fn has_item(&self, item: ItemId) -> bool {
        self.items.contains(&item)
    }

    /// Every key, in no order.
    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        self.quests.keys().map(QuestKey::as_str)
    }

    /// The number of quests.
    pub fn len(&self) -> usize {
        self.quests.len()
    }

    /// Whether there is no quest.
    pub fn is_empty(&self) -> bool {
        self.quests.is_empty()
    }
}
