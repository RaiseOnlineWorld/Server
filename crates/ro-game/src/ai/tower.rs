//! The brain of a guard tower (Phase 11 BATCH21-M; user report 2026-12-31: the enemy nation's towers of Death Valley
//! did not shoot).
//!
//! **What is known.** A guard tower is a placed `AICharacter_ChildKule_C` of the level (SSid 100000, its nation
//! `KuleNation`, its area `TargetAlan`; `ro_content::GuardTower`). The official server sends it as an ordinary
//! monster entry of its nation: the 26 `Tower` entries of the Death Valley recording D6A-V (level 70, 1,000,000 HP,
//! nation 1 `KARUS`; `docs/phase-3/observation-offline.md` section 3), and the client knows it only as an NPC body
//! (RE 4f415f05c, `docs/phase-11/re-p11-dv-guard-towers-batch21.md`): it protects its own nation and attacks the other
//! nation in range; its attack, range and interval are the server's NpcTable, which no client data holds.
//!
//! **What this pass does** (pure, read-only, R-ARCH-1/2): at each think of a living tower, the nearest player inside
//! its area that is not of its nation and is a target at all ([`super::is_target`]: alive, visible, not a GM in GM
//! mode, not blinking, attackable) becomes its target; when its action clock is due it swings at it
//! ([`AiAction::Swing`], resolved by the instance's monster hit like any swing). A player of its own nation is never
//! taken; a player outside the area is dropped. It never moves, never wanders, never gives chase, and a strike does
//! not change its choice. The caller turns the decision into effects; nothing changes before the apply phase.
//!
//! **Guessed (registered in `docs/phase-11/guessed-values-batch21-towers.md`):** the area is `TargetAlan` read as a
//! horizontal radius in cm; the attack is the basic swing with the tower's stat row (`npc_stat` 100000, content 1040),
//! not the level's `MagicSkill1` 410000, which is in no MAGIC table of the client; the interval is the stat row's
//! `attack_delay`; the first swing comes at the think that takes the target; no line of sight is asked.

use std::time::{Duration, Instant};

use ro_content::GuardTower;

use super::chase::next_action_at;
use super::scan::AiView;
use super::state::{AiMemory, AiState};
use super::think::AiAction;
use crate::npc::Npc;

/// The outcome of one think of a guard tower.
#[derive(Debug, Clone, PartialEq)]
pub struct TowerDecision {
    /// The state after the pass: an attack on its target, or at rest.
    pub state: AiState,
    /// The memory after the pass (its think and action clocks).
    pub memory: AiMemory,
    /// The swing of this pass.
    pub action: Option<AiAction>,
}

/// One think of the guard tower `npc` of `guard` at `now` (see the module documentation), its think interval
/// `scan_interval` and its attack interval `attack_interval` (`None`: its stat row has none, it never swings). Pure:
/// it reads `npc` and the view and returns the decision.
pub fn think(
    npc: &Npc,
    guard: GuardTower,
    view: &AiView<'_>,
    scan_interval: Duration,
    attack_interval: Option<Duration>,
    now: Instant,
) -> TowerDecision {
    let mut memory = npc.memory.clone();
    memory.next_think_at = Some(super::next_think_after(npc, scan_interval, now));
    // A strike changes nothing of a tower's choice; it is in the ledger already (`on_struck`).
    memory.strike = None;
    let target =
        view.nearest_enemy_of(npc.unit.position, guard.target_area_radius_cm, guard.nation);
    memory.active = target.is_some();
    let Some(target) = target else {
        let since = match npc.ai {
            AiState::Idle { since } => since,
            _ => now,
        };
        return TowerDecision {
            state: AiState::Idle { since },
            memory,
            action: None,
        };
    };
    let due = memory.next_action_at.unwrap_or(now);
    let action = match attack_interval {
        Some(interval) if due <= now => {
            memory.next_action_at = Some(next_action_at(due, now, interval));
            Some(AiAction::Swing {
                target: target.unit,
            })
        }
        _ => None,
    };
    TowerDecision {
        state: AiState::Attack {
            target: target.unit,
            next_swing_at: memory.next_action_at.unwrap_or(now),
        },
        memory,
        action,
    }
}
