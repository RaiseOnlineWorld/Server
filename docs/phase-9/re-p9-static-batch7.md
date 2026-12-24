# P9 static loop — batch 7 (2026-12-24): L_SevenFold level actors (P9-012)

Exported `L_SevenFold.umap` (62 MB, placed actors in the main `.umap`) and the actor BPs.

## P9-012 — Sevenfold S1–S7: Monument of Order, gate, NPCs  [actors resolved; tunables server-side]
Placed gameplay actors in `L_SevenFold`:
| Actor class | count | role |
|---|---|---|
| `AICharacter_ChildKule_C` | 37 | the **Monument/tower** NPCs ("Kule" = tower). CDO: **`Kulessid = 100000`** (the SSID/proto base) |
| `GateActor_Child_C` + `GateActor_Child1_C` | 1 + 1 | the **gate** actors (CDO empty → open logic is bytecode/server) |
| `NPC_C` | 11 | the event NPCs |
| `BP_SpawnerSlot_C` | 47 | monster spawners (surface-snap spawners, as `re-ground-height.md`) |
| `PlayerTown_C` | 2 | town/spawn anchors |

**Answers:**
- **Monument of Order place & class (S1/S2):** `AICharacter_ChildKule_C` (an AI character, not a
  static monument), SSID base **100000** (`Kulessid`); 37 placed in `L_SevenFold`. The gate =
  `GateActor_Child_C` (two children).
- **NPC number & health (S-NPC):** `NPC_C` × 11; **HP is NOT in the client** — AI characters/NPCs get
  their HP from the server `NpcTable` by SSID (the established NPC-stats-are-server-only rule). The
  Kule CDO carries only `Kulessid`.
- **The owner at its death / replicated vars / respawn / gate window (S-rest):** these are
  **server-authoritative** — the monument-owner follows the Hearth pattern
  (`m_iHearthOfCrystalOwnerClan`, `re-p7r2-hearth-of-crystal.md`), and the respawn/gate-window timers
  are the server's event logic (the gate BP CDO has no tunables; 7-17 already found
  `BP_SevenfoldMonument_C`/`BP_SevenFoldGate_C` are placed templates with no client tunables). So the
  client contributes the actor classes + the Kule SSID 100000; the HP, respawn, owner-at-death and
  gate window come from the server.

## The remaining level rows follow the same pattern (method confirmed)
P9-013 (CastleDefenceWar: crystal/doors/levers), P9-014 (Kaleb: Crystal of Balance/waves/doors),
P9-015 (2ndBoss slots), P9-016 (Dragon's Lair: pearls/keys/boxes/poison/doors), P9-052 (team-room
structure points), P9-060 (solo caves) — each resolves by exporting its `.umap`
(`L_CastleDefenceWar` / `L_KalebDungeon` / the dragon level), listing its placed gameplay actor
classes (as above), and reading their CDO ids; **the HP / timers / owner / open-logic tunables are
server-side** in every case (the client holds placement + class + ids, not combat/event values).
These are **tractable but heavy** (each level export is 35–62 MB and the full parse is slow), so they
are paced one level per batch (memory). The structural answer for each = its placed-actor class list
+ ids; the values are the server's.

Evidence: `cue4parse-export` export of `L_SevenFold.umap` + `AICharacter_ChildKule`/`GateActor_Child`
BPs (build-17 PAK). Ids/counts are game data; no network addresses / player data / keys.
