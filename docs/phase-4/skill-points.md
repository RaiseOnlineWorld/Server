# Phase 4 Task 21a — the skill point system (K182)

Research for plan Task 21 (`docs/superpowers/plans/2026-12-19-phase-4-item.md`), rules
`docs/rules/code-and-architecture-rules.md`, decision K182. Written 2026-12-19. Values only: no keys,
no player names or ids (K125, R-SEC-1). The official character is "the observation Priest"; the
second official character of the Phase 3 captures keeps its placeholder P57
(`docs/phase-3/observation-offline.md`).

Inputs: the client body of `AllSkillPointChange` (`formulas-progression-loot.md` §3.2, "`fpl`"); the
2026-12-12 official capture (`phase3-official-20261212-173003`, read locally, nothing copied); the
older decoded streams under `C:\riseonlinepoc\logs\decoded` (read only); `content.deathmatch_character_data`
in the dev DB (read only); the RE peer's static summary `docs/phase-4/re-skill-points.md` (commit
`441193d7` on `phase-4-item`); the Node prototype; HDKO (inspiration only, K40/K138).

## 1. Summary

- **The official rule is settled and differs from the user's fallback.** Rise gives **2 skill points
  per level from level 10**: the total of a character of level `L` is `2·L − 18` (`2·(L − 9)`) for
  `L ≥ 10`, and 0 below. That is **142 at level 80**, 146 at 82 and 152 at the level cap 85. The
  fallback (0 up to level 10, 2 per level from 11, 3 per level from 61) gives 160 at level 80. Three
  independent sources agree with `2·L − 18` and refute the fallback (§2). **The user chooses** (§2.3).
- **The "tree" is four category counters, not one flag per skill.** The client sends no request that
  activates a single skill. A skill can be used when its page's category holds at least the skill's
  `required_skill_points`, together with the class and level checks. Our cast validation already
  enforces this (gate 3, `magic/gates.rs` `learned`) (§3.3).
- **Root cause of the 0:** the two level-80 test characters were raised to level 80 in the dev DB
  directly, while they were offline. Their eleven `skill_point` columns stayed 0, and `stat_points`
  stayed 10, the level-1 value. The server derives nothing from the level when it loads a character.
  It sends the stored zeros in the login record 0x31/0x01 (`skill_po0` = 0), and the client shows
  that stored value (§4). The server's formula, level-up, spend and reset code is in place and
  correct (Phase 3 Task 27).

## 2. The rule

### 2.1 The evidence

| # | Source | What it shows | Status |
|---|---|---|---|
| 1 | Client body `AllSkillPointChange` (thunk `0x145509CE0`, body `0x145777380`), `fpl` §3.2 | The reset sets the free byte `+0x30DC` to `L * 2 - 18` (u8 arithmetic) for `L ≥ 10`. Below level 10 it clears every byte. The `2` and the `18` (`0x12`) are **constants compiled into the body**; no table or setting is read. | verified (static, Phase 3) |
| 2 | Official capture 2026-12-12, the observation Priest, level 82: s2c 0x31/0x01 (identical in all 6 logins) | `skill_po0` (free) 6, `skill_po5` 60, `skill_po6` 68, `skill_po7` 2, `skill_po8` (master) 10, every other index 0. **Sum 146 = 2·82 − 18.** | observed |
| 3 | Official captures (Phase 3 offline set), P57, level 57: s2c 0x31/0x01 | free 0, `skill_po5` 40, `skill_po6` 56, others 0. **Sum 96 = 2·57 − 18.** | observed |
| 4 | `content.deathmatch_character_data` (client DataTable, 48 rows, levels 65 and 85) | The sum of `skill_point_0 … skill_point_10` equals `2·(L − 9)` in **48 of 48 rows**: 112 at level 65, 152 at level 85. | verified (data) |
| 5 | HDKO / KO 2369 `AllSkillPointChange(true)` | The same pool `(level − 9) · 2` (HDKO `docs/server/CharacterProgressionSystem.md`, `game/common/constants/Magic.h`). | inspiration (agrees) |

Source 1 is the client's own computation. Sources 2 and 3 are what the official server stores and
sends. Source 4 is official preset data. The formula is therefore **verified**, not guessed. It is
already ported as `progression::points::free_skill_points` and tested by
`tests/progression/ports.rs::free_skill_points_follow_the_client`.

### 2.2 Totals compared

"Official" is `2·L − 18`. "Fallback" is the user's rule: 0 up to level 10, +2 per level from 11 to
60, +3 per level from 61.

| Level | Official | Fallback | Evidence at this level |
|---:|---:|---:|---|
| 9 | 0 | 0 | — |
| 10 | **2** | 0 | client body |
| 11 | 4 | 2 | — |
| 57 | 96 | 94 | P57 capture: 96 |
| 60 | 102 | 100 | — |
| 61 | 104 | 103 | — |
| 65 | 112 | 115 | 17 deathmatch rows: 112 |
| 80 | **142** | **160** | — |
| 82 | 146 | 166 | observation Priest capture: 146 |
| 85 (cap) | 152 | 175 | 31 deathmatch rows: 152 |

The fallback differs from the official totals at every level from 10 upward. It is refuted at
levels 57, 65, 82 and 85. Its shape, a step at level 60, is the shape of the **stat** points: 3 per
level up to 60 and 5 above (`AllPointChange`, `fpl` §3.1). The deathmatch rows confirm the stat
rule as well: the five stats sum to 290 + 212 = 502 at level 65 and to 290 + 312 = 602 at level 85.

### 2.3 Decision needed (for the controller to ask the user, K43)

The official rule and the fallback differ (142 against 160 at level 80). K182 uses the fallback only
"if the research cannot settle it", and the research settles it. **Recommendation: keep the
official `2·L − 18`. It is already implemented, and it is the only rule under which the official
characters' stored points and the client's own reset add up.** If the user still wants the
fallback, it would be a deliberate deviation from official Rise (R-PROTO-10). It would also need
three changes: a new constant pair, a level-up step that differs from the client's reset formula
(the client computes `2·L − 18` itself when the reset runs, `fpl` §3.2), and corrected deathmatch
presets.

### 2.4 The category limits (supporting data)

The deathmatch rows also support the per-category limits our spend check uses. These limits were
registered as `guessed (HDKO)`, K155:

| Limit | Rule in `progression/points.rs` | Deathmatch rows |
|---|---|---|
| A tree (category 5–7) holds at most `level` points | `category_limit`: `level` | at most 85 at level 85, at most 65 at level 65; never above the level |
| The master tree (category 8) holds at most `min(LevelCap − 60, level − 60)` | `MASTER_FROM_LEVEL` 60 | at most 25 at level 85, exactly 5 at level 65 |
| Only categories 5–8 are used | `CATEGORIES` | indexes 1–4, 9 and 10 are 0 in all 48 rows and in both captures |

These rows support the limits but do not prove the server's refusal codes. Task 21b can cite them
as observed upper bounds.

## 3. The records and fields

### 3.1 Storage on the client

The client keeps an `u8` array of 11 entries at pawn `+0x30DC … +0x30E6`. Index 0 is the free
(unspent) points; 5, 6 and 7 are the three trees; 8 is the master tree (`SkillPointCategory`).
`GetSkillPoint(index)` `0x1455386D0` reads it and `SetSkillPoint` `0x1455716F0` writes it
(`blockers.md` G-P3-73). There is no "spent total" field: the spent points are the sum of indexes
5–8. Status: verified.

### 3.2 s2c carriers

| Carrier | Fields | When | Status | Our server |
|---|---|---|---|---|
| TCP s2c 0x31/0x01 `inventory_full_sync` (`PlayerInfoDb`) | `skill_po10 … skill_po0`, i32 each, **wire order 10 first** (struct `+0x84 … +0xAC`). Index k is `GetSkillPoint(k)`. | every login and zone entry | layout verified; values observed (§2.1 rows 2, 3) | sends `Player::skill_points` (`player/tcp_out.rs` `inventory_sync_with`) |
| UDP `ChangePlayerLvlClinet(Level, AwakeLevel, newPoints, newSkillPointFree: u8, exp, newExp)` | `newSkillPointFree`, the **absolute** free points after the level-up, written to `+0x30DC` | level-up | verified (body `0x14577C790`); not captured (no level-up in the capture) | sent by Task 27's level-up |
| UDP `AllSkillPointChangeClinet(succes: u8, NewSkillPoint: u8)` | the free points after a reset | skill reset, GM level change | `NewSkillPoint` verified; the `succes` codes are open | sent with `succes` 0 (guessed) |
| UDP `SkillPointChangeClinet(succes, Type, FreeSkillPoint, newTypeValue)` | one category's change and the free points left | answer to `SkillPointChangeServer` | guessed (meaning from the names; never captured) | sent for a success and for a refusal |
| UDP `Client_SkillPointPresetResult(bSuccess, UseablePoints, Cat1Points …)` | a preset's result | answer to `AllSkillPointPreset` | guessed | implemented (Phase 3) |
| UDP `SendSkillPoint(SkillPoint: u8[], Class: u8)` | the whole array and the class | **never sent by the official server in any captured session** (catalog G-P3-101; again 0 calls in the 2026-12-12 capture, §4.3) | open | not sent (phase 8 row) |
| UDP `Client_ResetPointCallback(ePointType: EPointResetType)` | which points were reset | reset (the peer, `re-skill-points.md` §3) | guessed; never captured | not sent (catalog phase 6, `impl = none`) |

The login carries the skill points in **0x31/0x01 alone**. In the 2026-12-12 capture the zone UDP
sessions hold **no** skill-point RPC at all: no `AllSkillPointChangeClinet`, `SendSkillPoint`,
`SkillPointChangeClinet` or `ChangePlayerLvlClinet` (`ro-pcap walk-zone`, every session of the
capture). The client still had index 8 = 10 in effect: the class-12 85 % passive needs
`GetSkillPoint(8) ≥ 10`, and it fired in 227 of 229 hits (`official-session-mining.md` §6). So the
client fills the pawn array from the 0x31 `PlayerInfoDb` at login. **Status: observed.** The copy
function itself has not been read (open question RE-1).

### 3.3 c2s requests

| Request | Parameters | Meaning | Status | Our server |
|---|---|---|---|---|
| `ModularPlayerCharacter_C.SkillPointChangeServer` | `Type: u8` (`SkillPointCategory`) | put **one** free point into category 5, 6, 7 or 8 | RPC verified; parameter meaning guessed | `instance/points.rs` `spend_skill`: the gates of HDKO/KO 2369 `SkillPointChange` (category 5–8, a free point left, `points < limit`, job class `class % 100 > 4`, master class for category 8) |
| `ModularPlayerCharacter_C.AllSkillPointPreset` | `PointPage1 … PointPage4: i32` | the four categories as a preset | guessed | `skill_preset`: only adds points, within the limits |
| `SocialSystemComponent_C.Server_SocialCommand_ResetPoints` | `bIsStat: bool`, `bIsFree: bool` | `bIsStat` false: the skill reset | guessed | `reset_skills(Paid)`: the gates of `fpl` §3.2, the cost of §3.3, categories cleared, free = `2·L − 18`, skill bar emptied |
| GM `level` / `Type_ResetSkillPoints` (17) | — | GM level change, free reset | guessed (HDKO) | `gm_set_level`, `reset_skills(Free)` |

**There is no per-skill activation request.** The catalog has no c2s record that names a single
skill for the tree, and neither does HDKO/KO, where a skill opens when its tab holds the skill's
level in points. The user's "only the skills I activated are active" is therefore Rise's
category rule. A class skill is usable when all of these hold:

1. the skill's class is the player's class (`skill_page_id / 10`);
2. its category `skill_page_id % 10` holds at least `required_skill_points` (`SkillLevel`, client
   code `0x1456B555F`);
3. the player's level is at least `required_skill_points`, or `required_skill_points + 60` for the
   master category (client code `0x1457C24B0`, `magic.md` 4.2);
4. category 0 (free) skills need no points.

Gate 3 of `magic::cast::validate` (`gates::learned`, `CastRefusal::NotLearned` / `LevelTooLow` /
`OtherClass`) already enforces 1–4. The tree gate the plan asks for (21b "only the activated tree
skills can be cast") exists. 21b only has to prove it with tests (§7).

Two further client gates are outside Task 21:

- the **skill lock** (`SendRemoveSkillLock`, `OnSkillLockRemove`; the peer, §4);
- the **skill quests** (`ClinetRecvSkillOpen`, `content.skill_quest`; Phase 5 row). They gate
  some skills behind a quest, in addition to the points.

## 4. What our server sends today, and why it was 0

### 4.1 The dev DB (read only, 2026-12-19)

| Character (the two level-80 test characters of the E2E runs) | Level | `stat_points` | `skill_point0 … skill_point10` |
|---|---:|---:|---|
| the Protean class-206 test character | 80 | 10 | all 0 |
| the Lunaskar class-108 test character | 80 | 10 | all 0 |

For level 80 the expected values are:

- **Skill points** (after a skill reset): free 142, categories 0.
- **Stat points**: free 287 (`5·80 − 113`) with the class base stats, or a spent equivalent.

`stat_points` 10 is the level-1 value of `content.class_start`. No level-up and no GM level change
ever ran on these rows. Both paths set the points: Task 27's level-up adds the formula's step, and
`gm_set_level` sets the formula totals. The E2E documents record the setup: the characters were
"level 80 with 100,000,000 gold", and the values were "set only while offline"
(`docs/phase-3/e2e-a.md`, `e2e-c.md`).

### 4.2 The path

1. Creation stores level 1 and `skill_points = [0; 11]` (`ro-content/src/creation/initial_values.rs`).
2. The level was set to 80 by a direct row edit. Neither `skill_point0` nor `stat_points` was set.
3. Login: `Player` copies the row as it is (`player/mod.rs`). Nothing checks the eleven entries
   against the level.
4. 0x31/0x01 sends `skill_po0 … skill_po10` = 0.
5. The client fills `+0x30DC …` from `PlayerInfoDb` (§3.2) and the skill window shows 0 free
   points. The window does **not** compute the free points from the level: with level 80 and every
   entry 0 it would otherwise have shown 142. Status: **observed in the E2E run**. This agrees with
   the peer's static reading that the window shows the server value.

Every point path in the server is correct. The defect is the data, together with the absence of a
load-time check that would catch it.

### 4.3 A correction to the RE peer's note

`re-skill-points.md` §2 says that "our server never populated `+0x30DC`" and proposes to "send
`AllSkillPointChangeClinet` on login". Both points need correcting:

- Our server does populate it: 0x31/0x01 carries the stored entries; the level-up sends
  `newSkillPointFree`; the reset and the GM level change send `AllSkillPointChangeClinet`. What it
  populated was the stored 0.
- The official server sends **no** skill-point RPC at login (§3.2). The 0x31 record is enough.
  Adding a login `AllSkillPointChangeClinet` would be a record the official server does not send
  (R-PROTO-10). It is not needed once the stored values are correct.

The peer's formula (`2·L − 18`), its storage reading and its statement that the window shows the
server value agree with this document.

## 5. Storage proposal (K171: memory first, written by saves)

The existing layout is already the right one. **No new table is needed:** Rise's tree state is the
eleven counters, not a set of activated skill ids.

- **Memory:** `Player::skill_points: [i32; 11]` holds index 0 (free) and indexes 5–8 (the trees).
  Every request changes only this array in the apply phase (R-ARCH-2).
- **Persistence:** the snapshot (`Player::snapshot_after` → `game.character.skill_point0 …
  skill_point10`) is written:
  - by the reset (`save_progression`);
  - by the level-up save;
  - by the periodic, logout and zone-change saves.

  A single spent point is not written immediately (K171: never per event). A crash loses at most
  the points spent since the last save; the free and spent entries stay consistent because they are
  saved together.
- **Invariant (new, for 21b):** `skill_point0 + skill_point5 + skill_point6 + skill_point7 +
  skill_point8 == free_skill_points(level)`. The other six indexes are 0. Two places should check it:
  - **Load** (`Player` from the row). A row that breaks the invariant gets the reset values: free =
    formula, categories 0, skill bar kept. The server logs a `warn` with the character id and both
    sums. This is a registered `guessed` policy, because the official server's handling of such a
    row is not observable. It also repairs any future offline edit of the level.
  - **Level-up and spend.** A check (not a `debug_assert`) that refuses to save a broken state. It
    returns an error, never panics (R-RUST-2).
- **Migration (21b, plan):** the load-time repair makes a one-off migration unnecessary. If a
  migration is still wanted for the dev DB, it is `skill_point0 = 2·level − 18` (0 below level 10)
  and the other entries 0, for the rows that break the invariant. Either way it is a reset of the
  two test characters' trees, so **tell the user first** (plan 21b).
- **Stat points have the same defect** (`stat_points` 10 at level 80). The same invariant exists:
  `stat_points + Σ(stat − class base) == free_stat_points(level)`, verified by the captures and the
  deathmatch rows. **Open for the user:** should 21b repair stat points too? It is outside K182's
  wording but is the same root cause.

## 6. Open RE questions (for the peer)

| # | Question | Why | Read |
|---|---|---|---|
| RE-1 | Which function copies `PlayerControllerPlayerInfo` (`PlayerInfoDb.Skill_Po0 … Skill_Po10`, `PlayerControllerNative+0x960`) into the pawn array `+0x30DC …`, and when (pawn `BeginPlay`, possession, `Client_LoadPlayer`)? Does it copy all 11 entries as `u8` (truncating an i32 > 255)? | It confirms §3.2's observed login path, and how the client handles an out-of-range value. | static: xrefs of `SetSkillPoint` `0x1455716F0` and of `+0x30DC` stores; the `FUN_1454EA5B0` copy |
| RE-2 | Does the skill window show `GetSkillPoint(0)`, or `PlayerInfoDb.Skill_Po0`? Does it subtract anything? | §4.2 step 5 is an E2E observation; a static read makes it verified. | static: the skill window widget's free-points text binding |
| RE-3 | Does the client apply `SkillPointChangeServer` **optimistically**, so that the server answers only a refusal (KO 2369 `SkillPointChange` :28), or does it wait for `SkillPointChangeClinet`? What do `succes`, `FreeSkillPoint` and `newTypeValue` set? | Our server answers success too. A success answer is harmless if it is absolute, but it must not double-count. | static: the native body of `SkillPointChangeClinet`, and the client side of the window's "+" button |
| RE-4 | The client-side gates of the "+" button. Does it check category 5–8, the level limit per tree, the master limit `min(cap − 60, L − 60)` and the job class (`0x1457C24B0`) before sending? | It would turn the `guessed (HDKO)` limits into verified ones. | static: `0x1457C24B0` and the button handler |
| RE-5 | The result codes of `AllSkillPointChangeClinet.succes`. Does the official reset also send `Client_ResetPointCallback(EPointResetType)`, and in which order? | Our reset answers `succes` 0 only (guessed). | static: the bodies of `AllSkillPointChangeClinet` and `Client_ResetPointCallback` `0x145514210`; live: one reset on the official server (needs gold or the reset item 810410600) |
| RE-6 | `Server_SocialCommand_ResetPoints(bIsStat, bIsFree)`: what sets `bIsFree` in the client (premium `FreeSkillRedistribution`, below level 45)? Which UI sends it (an NPC dialog, an item)? | the reset's payment path | static: callers of the RPC thunk `0x1455ECDD0`; `getSkillRedistributionCost` `0x145584660` |
| RE-7 | `AllSkillPointPreset(PointPage1 … 4)`: are the pages absolute target values or additions? Is `Client_SkillPointPresetResult` the only answer? | Our preset is guessed as "only adds". | static: the preset widget's send path and the result's native body |
| RE-8 | `SendSkillPoint(SkillPoint[], Class)`: what makes the client expect it (job change, class change)? It was never captured. | It is not needed for Task 21; it is recorded so it is not lost. | static: the native body |

None of these blocks Task 21b. The rule (§2) and the login carrier (§3.2) are settled. RE-3 and
RE-5 only affect the shape of answers that already exist.

## 7. Test list for Task 21b

Ports and rules (unit, `ro-game`). Some already exist (marked), the rest are new:

1. `free_skill_points` at levels 9, 10, 11, 60, 61, 80, 82, 85 → 0, 2, 4, 102, 104, 142, 146, 152.
   Extend `ports.rs::free_skill_points_follow_the_client`, which already covers part of this.
   Vacuum guard: assert a non-zero total at level 80.
2. Captured anchors: an array built from the observation Priest's values (free 6; 60, 68, 2, 10)
   satisfies the invariant at level 82. P57's values (0; 40, 56) satisfy it at level 57. A test
   built from the numbers of §2.1, not from capture bytes.
3. Deathmatch presets (DB test, `heavy` or `db` scope): all 48 rows of
   `content.deathmatch_character_data` satisfy the invariant. Their trees are at most the level and
   their master tree is at most `min(cap − 60, level − 60)`. Vacuum guard: the row count is 48.
4. Level-up from level 9 to 10, 10 to 11, 60 to 61, and 79 to 80 by one gain: the free points rise
   by 2 each time. A multi-level gain from 1 to 80 ends at 142 with categories 0 (exists in part in
   `progression/flow.rs`; extend).
5. Spend: at level 80 with free 142, one `SkillPointChangeServer(5)` gives free 141 and category 5
   = 1. Refusals:
   - category 9 or 4 (violation);
   - free 0;
   - category 5 at `level`;
   - category 8 at level 60, or on a non-master class;
   - a base class (`class % 100 ≤ 4`).

   Exists as `skill_point_spend_respects_its_category`; add the level-80 case.
6. Reset: from (free 6; 60, 68, 2, 10) at level 82 → free 146, categories 0, skill bar empty.
   `AllSkillPointChangeClinet.NewSkillPoint` = 146. The save is queued. Also the "nothing to reset"
   refusal, and the payment refusal above level 45 without gold or the reset item.
7. GM level 80 on a fresh character: free 142, `stat_points` 287 with the class base stats
   (exists in `gm_phase3.rs`; assert the numbers).
8. **Load-time invariant (new):** a row at level 80 with every entry 0 loads as free 142,
   categories 0, with one `warn`. A consistent row loads unchanged. A row with entries in indexes
   1–4, 9 or 10 is repaired.
9. **The tree gate (cast):**
   - a class skill whose category holds fewer than `required_skill_points` is refused `NotLearned`;
   - with enough points it passes;
   - a master skill below level `required + 60` is refused `LevelTooLow`;
   - a category-0 skill passes with all entries 0;
   - after a reset, a previously castable skill is refused.
10. Wire: 0x31/0x01 of a level-80 character after the repair carries `skill_po0` = 142, in the wire
    order `skill_po10 … skill_po0`. A byte golden of the 0x31 point block, built from our own record
    (the official record names a player and is not committed).
11. E2E (user): a level-80 test character shows 142 free points. Spending a point in a tree opens
    that tree's first skill (the skill-quest and skill-lock gates stay as they are). A reset
    returns the 142.

## 8. Status summary

| Item | Status |
|---|---|
| `2·L − 18` from level 10 (142 at 80) | verified: client body, two captures, 48 data rows |
| The fallback (2 from 11, 3 from 61; 160 at 80) | refuted by the same data; the user chooses (§2.3) |
| Tree = categories 5–8, master capped at `min(cap − 60, L − 60)`, trees at `L` | verified: body `0x1457C24B0` (Task 21b, `re-skill-points.md`), supported by data (§2.4) |
| Login carrier = 0x31/0x01 `skill_po*` only | observed (capture: no point RPC at login) |
| The client shows the stored free value | observed (E2E); static read open (RE-2) |
| Root cause of the 0 | the dev rows edited offline; no load-time invariant |
| Per-skill activation request | none exists; the tree gate is `gates::learned` |
| Skill reset codes, stat reset refusal values, no `Client_ResetPointCallback` | verified: `0x145777380`, `0x145776F20` (Task 21b) |
| Load-time repair of skill and stat points | implemented (Task 21b, `progression::repair`); guessed policy, registered |
