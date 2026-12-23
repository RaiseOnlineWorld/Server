# Phase 3 E2E-C: drop, loot, gold, two clients, thirty minutes (Task 40)

The method is the one of `docs/phase-2/e2e-a.md`: two real clients on two PCs (server PC + second
PC, `docs/phase-2/two-pc-setup.md`), the user reports what each screen shows; the evidence comes
from the server log and the development wire log as counts, record names, record ids and times only
(K120).

**Status: not run yet.** This file carries the checkpoint list of plan Task 40 so the session can be
recorded in it; no result below is filled in.

## Setup

- Two-PC setup per `docs/phase-2/two-pc-setup.md` (game-server rows bound to every interface,
  advertised LAN address, hosts entries on the second PC).
- Release build from the integration tip; development database re-imported; `copy-drops` run on the
  dev DB (the operator tables hold the client lists with K172 placeholder chances until Task 36);
  the drop sample (Task 12a, Mountain Harpie 300 kills, no buffs) recorded before this session.
- Test characters: PC A and PC B, level 80; gold and items set only while offline.
- Wire log and server log of the session; free disk checked before and after.

## Checkpoint list (plan Task 40; spec §17 Phase 3 criteria 7, 9, 12)

| # | Check | Result |
|---|---|---|
| 1 | PC A kills monsters and boxes drop | |
| 2 | PC B tries to loot A's box inside the ownership window (refused) | |
| 3 | PC B tries to loot A's box after the ownership window (allowed) | |
| 4 | Both pick up items and gold | |
| 5 | PC A sells a looted item back | |
| 6 | Both see a monster die and respawn | |
| 7 | With Q1 = A, the two characters fight in Death Valley (damage, a kill, revive) | |
| 8 | Thirty minutes of play with both clients: no kick, no `NMT_Failure` | |
| 9 | At the end `game.economy_log` totals reconcile with both characters' items and gold | |
| 10 | The drop amounts against the approved chances (P-DROP/P-GOLD after Task 36); placeholder chances noted as such | |

## Evidence

Fill in after the session: the server log and wire-log counts, the thirty-minute stability counts,
the economy reconciliation, and any defect with its fix commit.
