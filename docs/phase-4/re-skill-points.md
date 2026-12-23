# K182 / Task 21 — Skill points (why a level-80 character had 0 free points)

Static read from prior RE already captured in `docs/phase-3/blockers.md` (G-P3-73), `formulas-progression-loot.md` (§3.2), and `enum-review.md`, plus the POC UFunction native map. (Ghidra MCP was down this session; all addresses/offsets below were read in earlier Ghidra sessions and are cited, not re-read. The one item needing a fresh Ghidra read is flagged.) No PII, no PAK key.

## Storage: the skill-point array lives on the pawn
`MMO_Native_Player` holds an **11-entry `u8` array at `pawn+0x30DC … +0x30E6`**, indexed by:
- `GetSkillPoint(index)` @0x1455386D0 → `pawn[0x30DC + index]` for `index < 11`, else 0.
- `SetSkillPoint(index, value)` @0x1455716F0 → writes `pawn[0x30DC + index]`.

Index meaning (= the `SkillPointCategory` enum): **index 0 (`+0x30DC`) = FREE / unspent points**; indices **5–7 = the three skill trees**; index **8 (`+0x30E4`) = master**. (Indices 7/8 also gate the HpChange passives, G-P3-73/fsd §7.4.) There is no separate "spent total" field — spent points are the sum held in the per-tree entries; free points are index 0.

## 1. Which record/property carries free + spent points and the activated skills
Skill points are **RPC-driven writes to that pawn array**, not a passively-replicated UPROPERTY. The writers:
- **`ChangePlayerLvlClinet(Level:u8, AwakeLevel:u8, newPoints:i32, newSkillPointFree:u8, exp:u64, newExp:i64)`** (s2c) @0x14577C790 — the level-up record. It writes `newSkillPointFree` straight into **`+0x30DC`** (the free byte) as an **absolute total**, alongside `m_bLevel`, `m_bAwakeLevel`, and the stat `sPoints` (`+0x1284`). This is how free skill points arrive on level-up.
- **`AllSkillPointChange` / `AllSkillPointChangeClinet`** @0x145509CE0 (`.succes` + `NewSkillPoint`) — bulk writer of the whole 11-entry array (used on load, reset, redistribution).
- **`SkillPointChangeServer` / `SkillPointChangeClinet`** (`.Type` = `SkillPointCategory`, + `newTypeValue`) — single-category change.
- **Activated tree skills**: carried by the per-tree entries (indices 5–8) plus the skill shortcut/learned set (reset clears every `SkillShortCut` entry id, §3.2). Party members' loadouts replicate separately for display via `NativePlayerState.OnSyncPartySkillDepot` / `OnSyncAllPartySkillDepot` (@0x145515AB0 / 0x145515720) — display only, not the local free/spent pool.

## 2. Does the client compute free points, or use a server value? → **server value**
The client **displays the server value in `+0x30DC`**; it does not derive free points from level on its own. The intended total is a **server formula**:
> **free skill points = `2·L − 18` (for L ≥ 10)**, absolute total (verified from the `AllSkillPointChange` body + 2 captured vectors, fpl §3.2). L10→2, L57→96, L82→146, L85→152.

**Root cause of "L80 had 0 free points" — CORRECTED (peer Task-21a / K184, see `docs/phase-4/skill-points.md` §4.3):** ~~our server never populated +0x30DC.~~ Our server **does** send the skill points — **s2c `0x31/0x01` (`skill_po10..skill_po0`) at login**, plus the level-up and reset records. The L80 test characters showed 0 because they were **raised directly in the database with 0 stored points**, not because of a missing RPC. The official server, by contrast, sends **no** skill-point RPC at login (the 2026-12-12 capture has no `AllSkillPointChangeClinet` at login) — it relies on the stored DB value. The `2·L − 18` rule is confirmed (K184). **Fix is DB-side:** store `2·L − 18` (minus spent) for a character at level L; the client then shows it from the 0x31 login value. The Ghidra deep-dive below confirms the exact formula in the reset body.

## 3. What the skill reset sends
- **c2s request:** `SocialSystemNativeComponet.Server_SocialCommand_ResetPoints` @0x1455ECDD0 (the reset command). The redistribution vector itself is sent via **`SendSkillPoint(Class, SkillPoint:u8[])`** (the whole new per-category array + class).
- **s2c result:** `Client_ResetPointCallback` @0x145514210 (`OnResetPointCallback`) and/or `Client_SkillPointPresetResult` @0x1455150B0 (`OnSkillPointPresetResult`), followed by `AllSkillPointChangeClinet` carrying the reset array (free restored, trees zeroed).
- **Cost / gating:** the client shows the reset price from `getSkillRedistributionCost` @0x145584660; reset is blocked when `IsSkillPointResetDisabled` @0x145546870 is set (`SetIsSkillPointResetDisabled` @0x14556C960). Server-wide reset: `MMOGameState.ResetPoint_AllPlayersInWorld` @0x14555A630. The reset also **clears the id of every `SkillShortCut` entry** (§3.2) so the skill bar is wiped.

## 4. What the client's tree check tests before a skill may be used
Three gates (names confirmed; exact bodies need Ghidra — see flag):
1. **Learned / points-invested** — the skill's tree category must hold enough points; the client reads the per-tree entry (`GetSkillPoint(category)`), i.e. the same `+0x30DC`-based array. A skill not activated in the tree is not castable.
2. **Skill lock** — the skill-lock system: `SendRemoveSkillLock` @0x14555ED00 / `SendSocketRemoveSkillLock` @0x14555F900 (c2s) and `OnSkillLockRemove` (s2c). A locked skill is refused until unlocked.
3. **Target validity** — `CharacterHelperSystem.CheckTargetSkill` @0x14550EA70 / `IsTargetSkill` @0x145546DA0 validate the target/range for the skill before the cast is sent (this is the pre-send check on the 0x19 path, see the m-2 note in phase-3 for the 0x19 skill-cast wire).

## What still needs Ghidra (flag)
- The exact body of the tree "can-use" check (which precise field/array it tests and the threshold) — read `CheckTargetSkill`/`IsTargetSkill` and the skill-bar use path once Ghidra is reconnected.
- Confirm whether `+0x30DC` index-0 is strictly the *unspent* pool vs a running total, by reading the `AllSkillPointChange` body again (fpl §3.2 says index 0 = the free/unspent byte; good enough to implement the fix).

## Ghidra deep-dive (2026-12-19) — answers to skill-points.md §6 + stat reset (K184)
All read fresh from the client binary.

### The "+" button (add a point): `MMONativePlayer_SkillPointPlus_ApplyAndCaps` @0x1457C24B0 `(player, category:u8)`
- Only categories **5,6,7,8** are addable (`(u8)(category-5) < 4`). (0 = free pool, not addable directly.)
- **Block (cannot add) if any:** free pool `player[0x30DC] == 0`; **per-category cap** `player[0x1051] (level) < player[0x30DC+category] + 1` (i.e. a category may hold at most `level` points); or class `player[0x1296]%100 ∈ {1,2,3,4}` (those class-ids gated out of the generic add).
- **Master (category 8) extra gate:** class `%100` must be in the master set (`(class%100 - 6) & 0xF9 == 0` → {6,8,10,12}; **corrected by Task 21b**: 14 − 6 = 8 has bit 3 set, which `0xF9` keeps, so 14 is not in the set); and capped at `player[0x30E4] < min(DAT_14beeb660 − 60, level − 60)` (global cap − 60, and level − 60) → master needs **level > 60**.
- Blocked entirely in Deathmatch / SnowWar mode.
- **Applied OPTIMISTICALLY:** on success it does `player[0x30DC]-- ; player[0x30DC+category]++` locally, recalcs derived stats, then sends. So the client updates the pawn array first, then notifies the server.

### The single-point send + optimism: `MMONativePlayer_SendSkillPointChange` @0x145505640
Packs 4 bytes `(op, category, newFreeValue, …)` and sends via the net RPC (vtable+0x250). `op=1` on an accepted add, `op=0` when the add was blocked (notify-only). This is the c2s behind `SkillPointChangeServer` (@0x145573B20, which takes `Type:u8 category`, Validate+Impl). **Yes — optimistic**; the s2c `SkillPointChangeClinet(Type)` confirms/corrects. `bIsFree` is set by the reset's free-flag (see below), not here.

### Skill reset body: `MMONativePlayer_AllSkillPointChange_resetBody` @0x145777380 `(player, bFree:u8)`
- Gates → error toasts: `player[0x5B1]` or `DAT_14c48dfdc` → "skill redistribution disabled"; `DAT_14c48df84` → Deathmatch; `g_bSnowWarModeActive` → SnowWar.
- `level < 10` → zero free + master (no points below L10).
- Else, if any category holds points OR free==0, and (**bFree** OR payment `MMONativePlayer_ConsumeRedistributionItem` succeeds): **reset** = `player[0x30DC] = level*2 − 18` (**the `2·L−18` free total, ABSOLUTE**); zero the category bytes (`+0x30DD..+0x30E4`); **wipe the skill bar** (loop clears each `SkillShortCut` entry's id); recalc.
- `bFree` default = `FUN_1457caa90()==0` (first/free reset available) — this is what sets the free vs paid reset. `getSkillRedistributionCost` @0x145584660 just returns `FUN_1457caa90()` (the cost / free-availability).

### Stat reset body (the counterpart): `MMONativePlayer_AllPointChange_statResetBody` @0x145776F20 `(player, bFree:u8)`
- Gates → toasts: `player[0x2D89]` or `DAT_14c48dfdb` → "stat redistribution disabled"; DM; SnowWar.
- Requires `level <= DAT_14beeb660` (global cap) else result **2**. Payment: if not `bFree` and `FUN_1457cae90(player)` (stat-reset cost) ≠ 0, `MMONativePlayer_ConsumeRedistributionItem` must succeed else result **4**.
- **Restores class base stats:** by `g_CLASS_CATEGORY_TABLE[class%100]`, writes `player[0x12CC..0x12D0]` (STR/HP/DEX/INT/CHA) to the class's base block (e.g. cat1 → bytes `46 46 3C 32` + `0x28`; cat2 → `3C 37 46 37` + `0x32`; cat3 → `32 28 32 50` + `0x46`; cat4 → `32 3C 37 4B` + `0x32`).
- **Free stat points** `player[0x1284] = 3·L + 7` (L ≤ 60) else `5·L − 113` (L > 60). Recalc.
- Reply **`AllPointChangeClinet(succes, newTotalPoint:i32, byStr/bySta/byDex/byInt/byCha:u8)`** via FUN_1454efc60. **succes codes: 0 = success, 2 = over level cap, 4 = payment failed, 5 = feature disabled.**

### Reset payment (both resets): `MMONativePlayer_ConsumeRedistributionItem` @0x1457ccc30
Scans the inventory (`player+0x1E10` slot array, 0x68-byte slots) for item **id `0x304DE268`** (the redistribution item) with a valid slot type (type ∉ {2,3,0x12}, type < 100), and consumes 1 via `FUN_1457afc00(player, slot, 1, …, 1, 5)`. Returns 1 if paid (or nothing owed). So **both resets cost one of item `0x304DE268`** unless the free reset is available.

### Task 21b re-read (2026-12-19)
- **The skill reset's codes** (disassembly of `0x145777380`, the value left in `dil` before the tail call `0x1454EFCF0(player, code, +0x30DC)` = `AllSkillPointChangeClinet(succes, NewSkillPoint)`, sent on **every** path): **0** done; **1** level < 10 (stores a zero `u64` at `+0x30DC` and a zero `u16` at `+0x30E4`: entries 0 … 9; no payment, no skill-bar wipe); **2** nothing to reset (entries 1 … 8 sum to 0 and free ≠ 0); **3** payment refused; **4** switched off (`+0x2D88`, `0x14C48DFDC`, death match `0x14C48DF84`, snow war `0x14C48DF8C`). Done stores free `2·L − 18` and a zero `u64` at `+0x30DD` (entries 1 … 8), then clears the skill bar ids. The skill codes differ from the stat reset's (0, 1, 2, 4, 5).
- **No `Client_ResetPointCallback`** from either reset body: each ends in its own reply only. The callback's `EPointResetType` names the battle and action points (phase 6).
- **The stat reset's refusal** (`0x145776F20`): every refusal path sends `AllPointChangeClinet(code, 0, 0, 0, 0, 0, 0)` (`esi` 0 into every argument).
- **`0x1457C24B0` is the body behind `SkillPointChangeServer`**: it answers through `0x145505640` = `SkillPointChangeClinet(succes 1/0, Type, free, category points)` with the values after the request; a category outside 5 … 8 returns without an answer. The "optimistic apply" reading above is this body running on the server side of the shared code; the reply carries absolute values, so nothing double-counts.
- **`0x1457CCC30` without the item:** it logs and returns 1 ("paid"); the gold side is stripped from the client. The server pays with the item when held, else with the gold cost (registered).

### Still open (minor)
- The **0x31/01 → pawn copy** function (where `skill_po10..skill_po0` land in `+0x30DC..` and the u8 truncation): the array is u8 (GetSkillPoint/SetSkillPoint are byte ops), so any copy truncates to u8 by construction; the exact 0x31 handler offset is not pinned here — grep the 0x31 TCP dispatcher case (POC `scripts/decode_tcp_0x31_inventory.js`) for the skill-po block.
- `AllSkillPointChangeClinet.succes` codes (the skill-reset reply) likely mirror the stat set {0,2,4,5}; confirm against a capture. Preset pages (`AllSkillPointPreset` @0x145509E40) vs the single reset: the reset sets ABSOLUTE values (`2L−18`, zeros), so presets are absolute snapshots, not additive — confirm the preset body if a preset UI is used.

## Q21-1 / Q21-2 — reset cost (static, 2026-12-19)
`FUN_1457caa90` (skill reset cost, = `getSkillRedistributionCost` @0x145584660) and `FUN_1457cae90` (stat reset cost) are identical in form:
- **Free (cost 0) below character level 45** (`player+0x1051 < 0x2D`).
- **Free with a premium item** that carries the free-reset flag (a `g_PREMIUM_ITEM_TSet` entry for the player's premium type with field **`[0xE]==1` for the skill reset / `[0xD]==1` for the stat reset**).
- Otherwise **cost = `(level * 2.5) ^ 3.2`** gold (`powf(level*2.5, 3.2)`), **× 1.6 when level > 59** (`> 0x3B`).
- **Q21-2:** the reset consumes **1** of payment item id `0x304DE268` (via `ConsumeRedistributionItem` @0x1457ccc30). The id is **not in the client-queried item tables** (server-side/special id) — its display name needs the server item table; one is consumed per reset.
