# P9-169 — type-4 effect field offsets (10/11/16) via the expire switch (2026-12-25)

Ghidra on build-3794. `FUN_14568b450` is the **category-4 effect expire/remove** handler on
`MMO_Native_Player` (param_2 = the player, param_1 = the effect-type id 1..0xFE); it `switch`es on the type and
**resets the exact field each effect modified** (the apply counterpart sets the same field). So its case bodies
are the authoritative (type → field offset) map. The function tail calls `FUN_145847c90(player, skillId, 4,
param_1)` / `_apc…asio(player, skillId, 4, param_1)` — the constant **4** is the effect **category**, confirming
this is the "type-4" family; `param_1` is the effect id within it. `param_2` is a `longlong*`, so a `param_2 +
N` index is **byte 8·N**. No player data.

## The three queried effect ids (byte offsets on MMO_Native_Player)
- **id 10 (0x0A)**: resets int @ **+0x1558** → 0, and int @ **+0x155C** → 100 (a value + its 100-cap pair).
- **id 11 (0x0B)** (same case as id 0xD5): int @ **+0x1568** **−=** `effectRow[+0x74]` (a byte magnitude from
  the effect's data row) — i.e. a stacked bonus subtracted back on expire (guarded by `player[0x1E2]==0`, the
  "is-remote/other-pawn" flag, so only applied on the owning client).
- **id 16 (0x0A hex 0x10)**: int @ **+0x1570** → 0 (guarded by `player[0x1E2]==0`).

Pairing with the apply side (sets the same offsets) gives the live bonus fields. Neighbours for context:
id 0x0C → byte@+0x12B4=100; id 0x0F → int@+0x156C −= effectRow[+0x74]; id 0x12 → int@+0x1544 / short@+0x15F2;
id 0x24 (run-cap) → int@+0x1548 (`player+0x2A9`). The `effectRow` (`lVar9`) is
`0x14c52bb00 + (type&0xFF)*0x50` → the per-effect data record; its +0x20/+0x24/+0x28/+0x74/+0x78 are the magnitude
fields each case reads.

## Semantic labels (magic-attack / exp / gold)
The offsets above are confirmed from the binary; the human labels (magic-attack vs exp-rate vs gold-rate) come
from the **effect-type catalog** (the skill/effect id→name table, e.g. `MAGIC_TRIGGER`/the skill-effects export),
not from this switch, which is purely field arithmetic. ⇒ offsets RE'd and exact; the id→name binding is a
one-line lookup against the effect catalog (follow-up). This closes the "which field does type 10/11/16 touch"
question: +0x1558/+0x155C, +0x1568, +0x1570 respectively.

---
Row: P9-169 — type-4 (category 4) effect expire handler = `FUN_14568b450`; ids 10/11/16 reset MMO_Native_Player
fields +0x1558&+0x155C, +0x1568, +0x1570 (apply sets the same). Guards on `player[0x1E2]` (owner-only). Semantic
names via the effect catalog. Evidence: Ghidra decompile FUN_14568b450 (build-3794). Game data only; no player
data, no network addresses, no keys.
