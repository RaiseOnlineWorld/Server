//! The state of the gathering nodes of one instance: how many turns each still holds, and when an emptied
//! one comes back. Memory only (K171): a restart fills every node.
//!
//! An emptied node breaks ([`MmoObjeStatus::WaitCrack`]: the client plays the effect and hides it) and is
//! hidden a moment later ([`MmoObjeStatus::WaitSpawn`]), so a client that meets it afterwards plays no
//! effect. Observed (`docs/phase-5/re-gathering.md` section 1c).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ro_content::gathering::GatheringNode;
use ro_protocol::enums::MmoObjeStatus;

/// How long an emptied node shows that it breaks. Observed twice on the official server (client build of
/// 2026-12-04): 3.79 and 3.80 s.
pub const CRACK: Duration = Duration::from_millis(3_800);

/// The classes whose nodes stand only while an event asks for them ([`Nodes::stand`]): the Xmas trees of the
/// client build 2026-12-17, 20 of them in Dorion.
pub const SEASONAL: [&str; 1] = ["Lv_1_XmasTree_C"];

/// What the clients see of a node (`ObjeStatus`, `TurnItemCurrentCount`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeShow {
    /// Whether it can be gathered.
    pub status: MmoObjeStatus,
    /// The turns it still holds.
    pub left: u8,
}

impl NodeShow {
    /// A node nobody has touched.
    pub fn full(node: &GatheringNode) -> Self {
        Self {
            status: MmoObjeStatus::WaitPosses,
            left: node.turns,
        }
    }
}

/// A node that is not full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Touched {
    show: NodeShow,
    /// When it was emptied and when it comes back; `None` for the second: never.
    emptied: Option<(Instant, Option<Instant>)>,
}

/// The nodes of an instance that are not full, by actor name; every other one is.
#[derive(Debug)]
pub struct Nodes {
    touched: BTreeMap<String, Touched>,
    /// The classes whose nodes do not stand now: hidden, and nobody can gather them.
    absent: BTreeSet<String>,
}

impl Default for Nodes {
    fn default() -> Self {
        Self {
            touched: BTreeMap::new(),
            absent: SEASONAL.map(str::to_owned).into(),
        }
    }
}

impl Nodes {
    /// Whether every node is full.
    pub fn all_full(&self) -> bool {
        self.touched.is_empty()
    }

    /// Lets the nodes of `class` stand or not. Whether that is a change.
    pub fn stand(&mut self, class: &str, stands: bool) -> bool {
        if stands {
            self.absent.remove(class)
        } else {
            self.absent.insert(class.to_owned())
        }
    }

    /// What the clients see of `node`.
    pub fn show(&self, node: &GatheringNode) -> NodeShow {
        if self.absent.contains(&node.class) {
            return NodeShow {
                status: MmoObjeStatus::WaitSpawn,
                left: 0,
            };
        }
        self.touched
            .get(&node.actor_name)
            .map_or_else(|| NodeShow::full(node), |touched| touched.show)
    }

    /// Makes `node` full.
    pub fn refill(&mut self, node: &GatheringNode) {
        self.touched.remove(&node.actor_name);
    }

    /// Whether `node` can be gathered.
    pub fn is_open(&self, node: &GatheringNode) -> bool {
        let show = self.show(node);
        show.status == MmoObjeStatus::WaitPosses && show.left > 0
    }

    /// Takes one turn from `node` at `now`; what the clients see then, `None` when it has none.
    pub fn take(&mut self, node: &GatheringNode, now: Instant) -> Option<NodeShow> {
        if !self.is_open(node) {
            return None;
        }
        let left = self.show(node).left.checked_sub(1)?;
        let touched = if left > 0 {
            Touched {
                show: NodeShow {
                    status: MmoObjeStatus::WaitPosses,
                    left,
                },
                emptied: None,
            }
        } else {
            let away = Duration::try_from_secs_f32(node.respawn_s).unwrap_or_default();
            let back_at = node.comes_back.then(|| now.checked_add(away)).flatten();
            Touched {
                show: NodeShow {
                    status: MmoObjeStatus::WaitCrack,
                    left,
                },
                emptied: Some((now, back_at)),
            }
        };
        self.touched.insert(node.actor_name.clone(), touched);
        Some(touched.show)
    }

    /// Gives a turn that brought nothing back to `node`, never above what it holds; an emptied node is
    /// there again. What the clients see then.
    pub fn give_back(&mut self, node: &GatheringNode) -> NodeShow {
        let left = self.show(node).left.saturating_add(1).min(node.turns);
        let show = NodeShow {
            status: MmoObjeStatus::WaitPosses,
            left,
        };
        if left == node.turns {
            self.touched.remove(&node.actor_name);
        } else {
            let touched = Touched {
                show,
                emptied: None,
            };
            self.touched.insert(node.actor_name.clone(), touched);
        }
        show
    }

    /// The nodes whose sight changes at `now`: one that broke is hidden, one whose time has come is full
    /// again. `turns` is `TurnItemMaxCount` of a node by its name.
    pub fn pass(
        &mut self,
        now: Instant,
        turns: impl Fn(&str) -> Option<u8>,
    ) -> Vec<(String, NodeShow)> {
        let mut changed = Vec::new();
        self.touched.retain(|name, touched| {
            let Some((emptied_at, back_at)) = touched.emptied else {
                return true;
            };
            if back_at.is_some_and(|at| at <= now) {
                let show = NodeShow {
                    status: MmoObjeStatus::WaitPosses,
                    left: turns(name).unwrap_or(0),
                };
                changed.push((name.clone(), show));
                return false;
            }
            if touched.show.status == MmoObjeStatus::WaitCrack
                && now.saturating_duration_since(emptied_at) >= CRACK
            {
                touched.show.status = MmoObjeStatus::WaitSpawn;
                changed.push((name.clone(), touched.show));
            }
            true
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use ro_protocol::enums::CraftSytemType;

    use MmoObjeStatus::{WaitCrack, WaitPosses, WaitSpawn};

    fn node(turns: u8) -> GatheringNode {
        GatheringNode {
            turns,
            respawn_s: 900.0,
            ..GatheringNode::bare("Copper_1", CraftSytemType::MineCraft, Vec3::ZERO)
        }
    }

    fn show(status: MmoObjeStatus, left: u8) -> NodeShow {
        NodeShow { status, left }
    }

    #[test]
    fn a_node_is_emptied_turn_by_turn_and_comes_back_full() {
        let node = node(2);
        let mut nodes = Nodes::default();
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let turns = |_: &str| Some(2);
        assert_eq!(nodes.show(&node), show(WaitPosses, 2));
        assert_eq!(nodes.take(&node, at(0)), Some(show(WaitPosses, 1)));
        assert_eq!(
            nodes.pass(at(5_000), turns),
            [],
            "a used node waits for no time"
        );
        assert_eq!(nodes.take(&node, at(10)), Some(show(WaitCrack, 0)));
        assert!(!nodes.is_open(&node));
        assert_eq!(nodes.take(&node, at(10)), None, "it has no turn left");
        let name = || "Copper_1".to_owned();
        assert_eq!(nodes.pass(at(10), turns), []);
        assert_eq!(nodes.pass(at(13), turns), []);
        assert_eq!(nodes.pass(at(14), turns), [(name(), show(WaitSpawn, 0))]);
        assert_eq!(nodes.pass(at(909), turns), []);
        assert_eq!(nodes.pass(at(910), turns), [(name(), show(WaitPosses, 2))]);
        assert!(nodes.is_open(&node));
        assert_eq!(nodes.pass(at(911), turns), []);
    }

    #[test]
    fn a_turn_given_back_never_fills_a_node_above_its_turns() {
        let node = node(2);
        let mut nodes = Nodes::default();
        let now = Instant::now();
        nodes.take(&node, now);
        nodes.take(&node, now);
        // The last turn brought nothing: the node is there again.
        assert_eq!(nodes.give_back(&node), show(WaitPosses, 1));
        assert!(nodes.is_open(&node));
        assert_eq!(nodes.give_back(&node), show(WaitPosses, 2));
        assert_eq!(nodes.give_back(&node), show(WaitPosses, 2));
        assert_eq!(
            nodes.pass(now + Duration::from_secs(5_000), |_| Some(2)),
            []
        );
    }

    #[test]
    fn a_node_without_respawn_stays_away() {
        let node = GatheringNode {
            comes_back: false,
            ..node(1)
        };
        let mut nodes = Nodes::default();
        let now = Instant::now();
        nodes.take(&node, now);
        let later = nodes.pass(now + Duration::from_secs(100_000), |_| Some(1));
        assert_eq!(later, [("Copper_1".to_owned(), show(WaitSpawn, 0))]);
        assert!(!nodes.is_open(&node));
    }
}
