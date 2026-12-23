# Task 28 — buffs: saved-buff login RPCs (G-P3-110) + attack-buff in damage (G-P3-111)

Static RE (Ghidra on the client), 2026-12-14. Names use placeholders; the user's character is "the observation Priest". Captures referenced are the 2026-12-12 official session decoded per-`tcp.stream`.

## G-P3-110 — saved buffs on login

### The three RPCs
| RPC | class / dir | signature | addr |
|---|---|---|---|
| `Server_RecastSavedMagic` | SocialSystemNativeComponet, **c2s** | `(strPlayerName: FString, BuffType: int)` | thunk @0x1455EC390 |
| `ReloadMagicClinet` | SocialSystemComponent_C, **s2c** | `()` (no params) | BP (no native) |
| `Server_SocialCommand_ReloadMagic` | SocialSystemComponent_C, **c2s** | `(ReloadType: int)` | BP |
| (siblings) `ReloadMagicServer` c2s `()`, `MMO_Native_Player.RecastSavedMagic(BuffType:int)` local @0x1455588F0 | | | |

`Server_RecastSavedMagic` and `ReloadMagicClinet`/`ReloadMagicServer`/`Server_SocialCommand_ReloadMagic` have **DATA-only xrefs** (invoked from Blueprint/kismet), so the exact *moment* the client sends them after entering the world is BP-driven and not pinned by the native decompile. What each does with the data, though, is native:

### `RecastSavedMagic(BuffType)` → `FUN_1457A9DE0(self, BuffType)` — the re-apply logic
- The saved buffs live in a per-player map at `self[0x322]` (`self+0x1910`), entries **0x18 B** each: `{ magicId: u32 @+0, …, expiry: i64 @+8, … }`.
- For each entry it checks: **`if (magicId == 0 || entry.expiry < DAT_14c48d3b8) → skip`** (`DAT_14c48d3b8` is "now"; the skipped path logs `"%s RecastSavedMagicTask Continue Iterator …"`). I.e. an entry whose **absolute expiry timestamp is already in the past is dropped**, not re-applied.
- Surviving entries are filtered by `BuffType` when `BuffType > 0` (looked up in `g_MAGIC_TYPE4_TMap`; a `MAGIC_TABLE` grade-`'d'` filter also applies under a global), collected, and each is re-applied via `MMONativePlayer_ScheduleSkillApplyTask`.
- `BuffType == 0` means "recast all" and additionally recomputes derived stats; `BuffType ∈ {1, 0xD6}` re-runs `ComputeMaxHP(5)`/`ComputeMaxMP` (those buff types affect max HP/MP).
- `SetSavedMagic` @0x145570C20 (c2s/no — it's the s2c *setter* read off the net archive → `FUN_1457BF590`) is how the client receives the saved-magic list (with its expiry timestamps) from the server; `GetSavedMagic` @0x145536940 reads one back.

### Does a saved buff's remaining time run while offline? — **the client does NOT decide this; it is consistent with K158's "pauses offline".**
The client stores the saved-magic entry with an **end-time field `entry+8`** and compares it to "now" (`DAT_14c48d3b8`, the world-time-now global used throughout the combat/cooldown code) only for the expired/recast check. Crucially, the storage path `SetSavedMagic`→`FUN_1457BF590` simply inserts the **server-supplied** entry (`FUN_14161C200(self+0x1910, entry)`) — the client does **not** compute `entry+8` from a duration itself. So whether `entry+8` means "cast_time + full_duration" (clock runs offline) or "login_time + remaining_duration" (server re-anchored it, i.e. clock **paused** offline) is **entirely the server's choice of what end-time to send**; the client behaves identically either way.

**Correction of an earlier reply:** I previously said the client proves the clock "runs offline (wall-clock)" — that was an overreach. An absolute end-time on the client does not distinguish the two models. **The Rise client does not contradict K158** ("saved buff keeps its remaining duration, clock pauses offline"): the server can send `now + remaining` at login and the client's end-time compare works exactly as a paused clock. K158's HDKO/`InsertSavedMagic` behaviour is a valid server-side choice the client fully supports.

### K158 cross-check — the two specific questions
1. **Which buffs does the Rise *client* treat as saved?** The client has **no save-decision**: `SetSavedMagic`→`FUN_1457BF590` stores whatever the server streams into `self+0x1910` with **no filter** on item-source, BuffType, or skill-id. So "only item/scroll buffs + transformations are saved" is **not a client rule** — it is server-side, and the client is consistent with it (it saves/recasts whatever the server marks). The only client-side filters are on **re-apply**, in `RecastSavedMagic`: it skips entries not found in **`g_MAGIC_TYPE4_TMap`** (so the recastable category is **type-4 buffs**) and, under a global, entries whose `MAGIC_TABLE` grade byte `!= 'd'`, and it filters by the requested `BuffType` when `> 0`. There is no item-vs-skill flag or skill-id range in the client save path. So the client can neither confirm nor deny "only item/transformation buffs" — pin that rule server-side.
2. **Does `Server_RecastSavedMagic` or `ReloadMagicClinet` carry a time?** **No.** `Server_RecastSavedMagic(strPlayerName, BuffType:int)` carries no time; `ReloadMagicClinet()` has no params; `Server_SocialCommand_ReloadMagic(ReloadType:int)` / `ReloadMagicServer()` carry no time either. The **end-time rides the saved-magic entry itself** (`entry+8`, i64), delivered by `SetSavedMagic`. The recast RPCs are just "re-apply the saved set (of this BuffType)" triggers.

## G-P3-111 — how a type-4 attack buff enters the damage path

**CORRECTED 2026-12-14 — `formulas-attack-defence.md` §0.5 is right; my first draft of this section (and the old `blockers.md` structure pass it leaned on) mislabelled the offsets. Re-verified against the decompile below.**

`MMONativePlayer_GetBasicAttackDamage_body` @0x145786EB0 — **`param_1` is the attacker, `param_2` is the target** (the "Your target was protected" refusal `FUN_14579E1B0` is sent to `param_1`; `param_2+0x14D4` carries the defensive-protection state). It **branches on the TARGET's `m_unitType`** (`param_2[0x1e0]` = byte at `param_2+0xF00`, EnumProperty; 0 = player, non-0 = monster/NPC):
- **Target is a PLAYER (`m_unitType == 0`):** `ap = (classCoeff2[0x29B2+cat]+100)/100 × ( ( m_bPlayerAttackAmount[+0x150F] × m_bAttackAmount[+0x1508] × m_sTotalHit[+0x1504] ) / 100 )` on `param_1`. **Both** `m_bAttackAmount` **and** `m_bPlayerAttackAmount` apply.
- **Target is a MONSTER/NPC (`m_unitType != 0`):** `ap = … ( m_bAttackAmount[+0x1508] × m_sTotalHit[+0x1504] ) …` — **only `m_bAttackAmount`; `+0x150F` is NOT read.** (This is the `else` branch at `LAB_1457A7F80`'s feeder; it also folds `+0x29B2`, `+0x2AAE/+0x2AAF` and the weapon-kind switch.)
- then weapon-element/external-title bonuses via `FUN_1457C84D0(param_1, 7, 0x1A..0x22)`.
- **Denominator = target's (`param_2`) defence:** `def = m_sACAmount[+0x1500] + m_sTotalAc[+0x1518] + (m_sSpecialPassiveACPercent[+0x1524]-adjusted)`. So `+0x1500/+0x1518/+0x1524` are the **TARGET's defence**, not the attacker's attack.
- Core = **`(ap × 2) / (def + 0xF0)`** (`0xF0 = 240`), then the per-hit spread **`(int)(0.85·core + 0.3·RandRange(0, core))`**, then `GetMagicDamage`/`GetACDamage`, crit, rune, defensive multipliers. This matches `formulas-attack-defence.md` §8 lines 444–445 (player) vs 460 (monster) and §0.3's field table exactly.

**Offset labels (per §0.3, confirmed against the decompile — my first draft mislabelled these):** `+0x1504 = m_sTotalHit` (attack); `+0x1508 = m_bAttackAmount` (general attack %, neutral 100); `+0x150E = m_bAttackAmountSecondary` (additive, neutral 0); `+0x150F = m_bPlayerAttackAmount` (vs-**player**-only %, neutral 100). `+0x1500/+0x1518/+0x1524` are the TARGET's defence terms. **§0.3/§0.5 and the Task-24 core are right; only this doc needed fixing.**

### G-P3-111 answers (Task-28 re-review, focused store trace 2026-12-14)
**Q1 — which byte does the type-4 attack buff write (`+0x1504`/`+0x1508`/`+0x150F`/a recalc input)? → a recalc input, `+0x14DC`, which folds into `m_sTotalHit` `+0x1504`. The port's "buff into `m_sTotalHit`" is CORRECT.**
- **The client has no literal buff store.** `ExecType4Buff_body` @0x145784730 reads the `MAGIC_TYPE4` row, switches on `row+0x54`, and calls `ScheduleSkillApplyTask` @**0x1412B4150**, which is the shared **`XOR AL,AL; RET` stub** (server code folded out of the client — disassembled, confirms §0.5). So the buff's per-cent is applied server-side and arrives as a field value.
- **That field is `+0x14DC`** — `formulas-attack-defence.md` §0.3 labels `+0x14DC` as "*final percent on `m_sTotalHit`, neutral 100, type-4 buff apply*", and **`RecalcDerivedStats` @0x1457C1070 §1.5 folds it in**: `m_sTotalHit = idiv(m_sTotalHit × OPEN(+0x14DC), 100)` (line 318). So after the recalc the ×150 % lives in `m_sTotalHit` (`+0x1504`); `m_bAttackAmount` (`+0x1508`) stays neutral **100**. (The companion defence buffs write `+0x14E0`/`+0x154C`/`+0x1554` → `m_sTotalAc`.)
- **Retraction:** my prior note said the buff writes `+0x1508`. Armed monster damage can't distinguish `+0x14DC→m_sTotalHit` (amt stays 100) from `+0x1508` (both multiply armed damage ×1.5). The §0.3 field table + the recalc fold + the display (below) settle it: the buff is `+0x14DC`, folded into `m_sTotalHit`. So **your port is right.**

**Q2 — where the choice (m_sTotalHit via +0x14DC vs m_bAttackAmount) changes damage:** only formulas that read an attack field *other than* `m_sTotalHit`, or `m_sTotalHit` *without* `m_bAttackAmount`:
- **Unarmed / `m_HandAttack`** (`formulas-skill-damage.md` L434, `formulas-attack-defence.md` L527: `m_bAttackAmount × m_HandAttack`) — a buff in `m_sTotalHit` does **not** reach these, so unarmed is **not** buffed (the real behaviour). A `m_bAttackAmount` implementation would *wrongly* buff unarmed.
- **Raw `m_sTotalHit`** hit formula (`formulas-attack-defence.md` §"the real ones" L807: `hit = m_sTotalHit`, no `× m_bAttackAmount`) — a buff in `m_sTotalHit` **does** reach it (real: buffed); a `m_bAttackAmount` impl would *miss* it.
- Every `m_bAttackAmount × m_sTotalHit` formula (armed basic attack, most skills — §8 L444/460/521) is identical either way **except the `/100` truncation order**. So putting the buff in `m_sTotalHit` (your port) is the correct choice; a `m_bAttackAmount` port would diverge exactly on unarmed and the raw-`m_sTotalHit` formula.

**Q3 — the display getter.** There is **no native attack getter UFunction**; the character window reads **`m_sTotalHit` (`+0x1504`) directly** (§0.3 line 70 labels `+0x1504` "**the displayed attack**"). Since the display shows the buffed 2176 while reading `m_sTotalHit` alone (not `× m_bAttackAmount`), the buff must already be inside `m_sTotalHit` — which is exactly the `+0x14DC` recalc fold. (`m_bAttackAmount`'s separate `+0x150F = m_bPlayerAttackAmount` is read in damage only vs player targets, `m_unitType == 0`; irrelevant to the display and to PvE.)
