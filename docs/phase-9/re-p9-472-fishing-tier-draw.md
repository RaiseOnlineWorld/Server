# P9-472 — fishing catch tiers 5/6 + which tier a catch draws from (2026-12-26)

## BP side — the catch/tier logic is NOT in Blueprint
Checked every fishing Blueprint: `FishArea_C` (the water-region actor), `FishPoint_C`, `MMOOltaState`
(the rod/"Olta" state — a data asset, 1 export, no bytecode), `FishCrafting` (data asset). `FishArea_C`'s
ubergraph has **zero** references to Level5/Level6 and no random/array-pick/shuffle/draw logic — it only
does overlap/possession/UI (`EntryPoint`, `IsOverSlot`, `OnSlotClinetOverlap`, `FishRegion`). The
`Level1-6Drop` / `Level1-6_Fish` / `Level1-6Shuffle` members are **data** on the FishArea actor, read by the
catch code, but the catch code itself is not in any fishing BP.

So **which tier a catch draws from (rod level vs player level vs segment length) is decided in the native
fishing tick** (server-authoritative) — it joins the disassembly set. There is no BP answer.

## Data side — tiers 5 and 6 are empty everywhere in the 12-23 content
From `p9-fish-area-content.csv` (all 197 FishAreas of build 2026-12-23), count of areas with a non-empty drop
table per tier:
- Level1: 197/197 · Level2: 197/197 · Level3: 185/197 · Level4: 40/197 · **Level5: 0/197 · Level6: 0/197**

So in the shipped 12-23 content, tiers 5 and 6 carry **no fish at all** (and tier 4 only in 40 of 197
areas). Whatever the native tick does, there is nothing to draw from tiers 5/6 — they are effectively unused
content-wise. Whether the native draw function even indexes tiers 5/6 (i.e. the arrays exist for future
content vs. the code caps at 4), and the exact tier selector (rod `MMOFishEquip` level / player level /
`SegmentLength`), are the remaining questions for the `.text` disassembly pass — the rod tiers in the data
(BasicRodLevel1 … Legendary_Fishing_RodLevel5) hint the selector is rod-level-driven, but that must be read
from the native body, not assumed.

## Where the draw is NOT (checked live, 2026-12-26)
Fishing is handled by native component `SocialSystemNativeComponet` (RPCs `Server_PossesFishSlot`,
`Client_WacthFish`, `Client_PossesFishMessage`), with native structs `FISH_DROP_POOL`, `FishDropSetting`,
`FISH_AREA`. I decompiled `Server_PossesFishSlot_Implementation` (0x14574C2D0, via the live vtable): it only
**possesses the slot** (resolves the slot object, calls FUN_145618680, one virtual call) — it does NOT hold
the tier draw.

## RESOLVED (2026-12-27, analysis complete) — the requested `.text` search is done
Ran the string search the section above called for (xref table now built):
- **`FishDropSetting`** (the `TableRowBase` struct backing the FishArea actor's `Level1-6Drop` arrays):
  **zero code references** — the actor-property copy is not read by any client function.
- **`FISH_DROP_POOL`** has two refs: `FUN_1454db950` = its **UScriptStruct registration** (reflection
  machinery, `FUN_1416c41c0(..., L"FISH_DROP_POOL")`), and **`FUN_145688867` = a local-SQLite loader** that
  runs `SELECT … ORDER BY PoolId ASC, Id ASC` to load **FISH_DROP_POOL**, then **FISH_EQUIP_POOL**, then
  **FISH_AREA** (`ORDER BY Id ASC`) from the client's own game DB (the KGG-decrypted `Content/Database`
  SQLite, [[db-pak-cipher-cracked]]). So the client **loads the fishing pools into memory locally** at boot,
  the same way `LoadSkillMain` loads the skill tables ([[re-reloadmagic-loadskillmain]]).

**Conclusion:** the client holds the drop pools locally (for the slot/preview UI — `Client_WacthFish`), but
the **random catch/tier draw itself is not a function in this client build** — no client code performs the
weighted pick over the loaded pool, and the only fishing entry point (`Server_PossesFishSlot_Impl`) is
possession-only. This matches the client-only-build pattern of [[re-p9-029-executeskill-12-23-anchor]]
(server-authoritative logic is stubbed/absent here): the **draw is server-side**, its result delivered to
the client via `Client_PossesFishMessage` / `Client_WacthFish`. Phase 9 builds the draw server-side over the
FISH_DROP_POOL rows (tier selector hinted rod-level-driven by the `BasicRod…Legendary_Fishing_RodLevel5`
equip pool); tiers 5/6 carry no fish in the 12-23 content (0/197). Row closed on the client side.
