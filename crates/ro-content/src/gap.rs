//! Single rows that load but cannot do their work (Phase 4 Task 20): a product that gives nothing, a
//! recipe without a scroll. One such row is no reason to stop the server, so the boot logs them; a
//! table that lost all its child rows stops it ([`crate::ContentError::NoChildRows`]).

use std::collections::BTreeMap;

use ro_util::ItemId;

use crate::Content;
use crate::quest::QuestNotice;

/// The useless rows of one table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentGap {
    /// The table in the `content` schema.
    pub table: &'static str,
    /// What is wrong with the rows.
    pub problem: &'static str,
    /// The rows' keys, in order.
    pub rows: Vec<String>,
}

impl Content {
    /// The rows that load but cannot do their work, by table; empty for complete content.
    pub fn gaps(&self) -> Vec<ContentGap> {
        let products = self.cash_shop.in_list_order().into_iter().filter(|p| {
            let gives_known = p.items.iter().all(|i| self.items.get(i.item).is_some())
                && p.premiums
                    .iter()
                    .all(|given| self.premiums.row(given.kind).is_some());
            let gives_nothing = p.items.is_empty() && p.premiums.is_empty();
            p.is_on_sale && (gives_nothing || !gives_known)
        });
        let mut products: Vec<i32> = products.map(|p| p.id.0).collect();
        products.sort_unstable();
        let groups = self.item_services.cross_exchanges().iter();
        let mut gaps = vec![
            ContentGap {
                table: "cash_shop_product",
                problem: "on sale, but it gives nothing, or an item or a premium the content does not have",
                rows: products.iter().map(i32::to_string).collect(),
            },
            ContentGap {
                table: "rewindable_upgrade",
                problem: "no scroll works on it",
                rows: numbers(self.upgrades.recipes_without_a_scroll()),
            },
            ContentGap {
                table: "item_cross_exchange",
                problem: "it holds no item",
                rows: groups
                    .filter(|group| group.items.is_empty())
                    .map(|group| group.asset.clone())
                    .collect(),
            },
            ContentGap {
                table: "upgrade_enchant_scroll",
                problem: "the scroll is no item",
                rows: numbers(self.upgrades.unknown_enchant_scrolls().iter().copied()),
            },
            ContentGap {
                table: "npc_ai_setting",
                problem: "idle_group_type AisID or OtherFamily, which no row of builds 2026-12-04 and \
                          2026-12-17 uses: an AisID monster stays alone, OtherFamily takes every other \
                          family, neither rule is proven (G-P4-81)",
                rows: self
                    .ai
                    .unproven_group_scopes()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            },
            ContentGap {
                table: "sign_in_event",
                problem: "it does not run: its list holds an item that cannot be given",
                rows: self
                    .sign_ins
                    .events()
                    .iter()
                    .filter(|event| !event.unusable_items().is_empty())
                    .map(|event| event.id.to_string())
                    .collect(),
            },
        ];
        gaps.retain(|gap| !gap.rows.is_empty());
        gaps.extend(self.quest_gaps());
        gaps
    }

    /// The quests a player can take but not finish or not find, and the known mistakes of the data in
    /// any quest, by kind; the full list is [`Content::quest_report`].
    fn quest_gaps(&self) -> impl Iterator<Item = ContentGap> {
        let mut kinds: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
        for finding in self.quest_report().findings() {
            for notice in &finding.notices {
                if finding.is_offered || matches!(notice, QuestNotice::KnownError(_)) {
                    let rows = kinds.entry(notice.kind()).or_default();
                    if rows.last() != Some(&finding.key) {
                        rows.push(finding.key.clone());
                    }
                }
            }
        }
        kinds.into_iter().map(|(problem, rows)| ContentGap {
            table: "quest",
            problem,
            rows,
        })
    }
}

/// Item numbers as keys, in order, each once.
fn numbers(items: impl IntoIterator<Item = ItemId>) -> Vec<String> {
    let items: std::collections::BTreeSet<i32> = items.into_iter().map(|item| item.0).collect();
    items.iter().map(i32::to_string).collect()
}
