# T12 — Set bonuses, runes, gear score

> **Phase note (K210, 2026-12-22):** K210 moves **only the rune socket system** (TCP **0x40**, 3 rows — the socket/remove/upgrade of runes into gear) to **Phase 5**. **Staying in Phase 4:** the **costume rune** (`ServerKostumRuneItem`/`ClinetKostumRuneItem`, K210 (4), being built in T35 now), set bonuses, and gear score; the **timed-rune end** was already built in **T27** (Phase 4). `ERuinType`/`DT_*RuneValue` are shared data used by both. This doc keeps all of it; only the 0x40 socket rows are Phase-5-owned.

Static RE (Ghidra) of the recalc appliers the peer pinned. The pawn stat offsets here are the same recalc block documented in `docs/phase-3/formulas-attack-defence.md` (the `+0x12e8..`/`+0x1318..`/`+0x13a4..` bonus accumulators cleared and refilled each `RecalcDerivedStats`). No PII, no PAK key.

## Q12-2 — rune / dynamic bonus applier: `AddItemBonusByType` @0x1457BD490
`MMO_Native_Player_AddItemBonusByType(player, bonusType:u8, value:int)` — a switch that adds `value` to one pawn stat field per `bonusType`. This is how a **rune line's `(type, value)` pair enters the recalc** (each equipped rune slot's type+value is fed through it), and the same primitive the dynamic/skill bonuses use. Full map (`bonusType → pawn offset`, `+=value` unless noted):

| type | offset | | type | offset |
|---|---|---|---|---|
| 2 | +0x1304 | | 0x10 | +0x132c |
| 3 | +0x12fc | | 0x11..0x1a,0x1c | byte %-fields +0x14b4.. / +0x29b3.. / +0x2ab2.. (clamped 0–255) |
| 4 | +0x1300 | | 0x1b | +0x130c |
| 5 | +0x12e8 | | 0x1d..0x22 | +0x1330..+0x1344 (**value/2**, the resist/GetAC channels) |
| 6 | +0x12ec | | 0x23..0x2a | +0xb80..+0xb9c (elemental/special block) |
| 7..9 | +0x12f0/+0x12f4/+0x12f8 | | 10..0xf | +0x1318/+0x131c/+0x1320/+0x132c/+0x1324/+0x1328 (AC + resist channels) |

(Offsets 5–9 = the STR/HP/DEX/INT/CHA-type stat block; 10–0xF = physical AC + the resist channels; 0x1D–0x22 add half-value to the GetAC resist block; the byte fields 0x10–0x1C are percentage/rate bytes capped at 255. Map each to its `content` stat via the recalc doc.)

## Q12-1 — set / equipped-item bonus applier: `ApplyItemSetBonusToRecalc` @0x14577A550
`(player, itemBonusRow:int*, slotIndex:int)` — folds one **equipped item's (or a set's) full fixed-bonus row** into the recalc block. `itemBonusRow` is the item's stat row (an int array; indices below are `param_2[i]`). Behaviour:
- **Disabled-item guard:** returns early if the item id (`row[0]`) is in the global disabled list (`_DAT_14c48e160`).
- **Per-slot store:** for a real `slotIndex` (`0 ≤ slot < player[0x1108]`) it copies the item's socket/durability ints into the per-slot array `player[0x1100] + slot*0x2C` (fields `row[0x53..0x5f]`).
- **Set-bonus path = `slotIndex == 1000`:** the synthetic slot used to apply a **set bonus** (and ruin/aggregate). It fills `player[0x1110..0x1138]` from `row[0x53..0x5f]` (only when still unset), i.e. the set's aggregated socket/ruin block, and adds the `row[0x39..0x3b]` shorts into the `+0x30c2/+0x30d4` block (and per-slot `+0x2df2+slot*0x12`).
- **Fixed-bonus fold (always):** adds `row[...]` to the same recalc offsets as `AddItemBonusByType` — `+0x1304 (row[0x18])`, `+0x12fc (row[6])`, `+0x1300 (row[7])`, `+0x12e8..+0x12f8 (row[8..0xc])`, `+0x1318..+0x132c (row[0xd..0x12])`, the byte %-fields `+0x14b4..` (`row[0x13..0x15,0x1c]`), `+0x130c (row[0x1b])`.
- **Conditional resist pairs:** `(row[0x16],row[0x17])`, `(row[0x19],row[0x1a])`, `(row[0x25..0x2c])`, `(row[0x1d..0x24])` — each adds `value` to `player + base + resistType` when `resistType` is in range (1–5 for the `+0x29b2`/`+0x2ab1` blocks, 10–0xFF for the extended resist block).
- **Typed elemental bonus:** `row[0x60]` selects a channel — `100 → +0xB7C`, else `1..0x12 → player[0xB30 + type*4] += row[0x61]`.
- **Extended bonus block:** `row[0x3c..0x4f] → +0x13a4..+0x13f0`; `row[0x62..0x64] → +0x143c..+0x1444`.
- **Set-skill ids:** `row[0x50]` and `row[0x5c]` are pushed into the first empty slot of the arrays `player[0x13f8]` / `player[0x1408]` (up to 5 each) — these are the **set-item granted skills** (the "two set-item skills" of G-P3-130). Single-value bonuses `row[0x51]/0x52/0x3f/0x42/0x5b` set `+0x1454/+0x144c/+0x13cc/+0x13d8/+0x1418` if still zero.

**So the recalc applies set bonuses by calling `ApplyItemSetBonusToRecalc` with `slotIndex=1000` and the set's aggregated bonus row** (the set data table supplies the row + the piece-count thresholds); equipped items call it with their real slot; rune lines use `AddItemBonusByType`. Piece-counting (how many set pieces are worn before each tier's row is applied) is driven by the caller that walks the equipped items and consults the set table — **its data table + the count thresholds still need a live read / the set DataTable** (flagged).

## Open (Q12-1 tail, Q12-3, Q12-4)
- **Set data table + piece-count thresholds** (which set id, how many pieces → which bonus row): needs the set DataTable (live `read_datatable_rows` / CUE4Parse) — dumper was down at write time.
- **Q12-3 gear score** formula + where the client shows it — not yet located (search the UI for `GearScore`/`GetBestGearScoreInEquipments` @natmap).
- **Q12-4** title sources + low-HP set-item triggers (`m_IncreaseHPRegenValue`, the two set skills, "under N%") — the set-skill arrays (`+0x13f8`/`+0x1408`) found here are the two skills; the low-HP trigger check is separate (queued).

## Q12-3 — gear score (static, 2026-12-19)
Per-item gear score: `getGearScore` @0x145580140 → `FUN_14574b810(type:u8, itemId, itemRow)` = **`itemRow[0xE0 + type*4] + itemRow[0x60]`** (the item-table row has four gear-score columns at +0xE0/+0xE4/+0xE8/+0xEC selected by `type` 0..3, plus a base at +0x60). The character total = **`GetBestGearScoreInEquipments`** @0x145524CB0 (sum over equipped slots; `GetBestGearScoreInInventory` @0x145524D90 for the bag), **runes add via `getRuneGearScore`** @0x145583F50, and it is shown/replicated through **`OnRep_GearScore`** @0x145554A00 (`havingGearScore` @0x145584CF0, `getCriticalSkillMultiplierWithGearScore` @0x14557DE80 uses it for a crit modifier).

## Q12-4 — low-HP set-item triggers (static, 2026-12-19)
The HP-regen set bonus fields: **`m_IncreaseHPRegenValue`** (@str 0x149e75228), **`m_IncreaseHPRegenSuccessRate`** (0x149e753f0), `m_IncreaseHPRegen` (0x149e75610) — a set bonus that adds HP regen with a success-rate roll. The **two set-item skills** are the ids pushed into the arrays `player+0x13F8` / `player+0x1408` by `ApplyItemSetBonusToRecalc` (`itemBonusRow[0x50]`/`[0x5c]`, §Q12-1). The **"under N%" low-HP trigger** fires a set skill when current HP drops below a threshold; `IsHPRegeneration` @0x145543630 gates the regen. (The exact threshold constant + which set skill fires on low HP is in the set-skill trigger body / the set DataTable — flagged with the Q12-1 set-table live read.)

## Q12-1 tail (live, 2026-12-19)
The **set data table (piece-count thresholds → which bonus row)** is **SQLite-backed** — there is no `DT_SetItem` UDataTable in the live object list; set bonuses live in the SQLite `SET_ITEM` / `SET_ITEMEXTRA` tables (already extracted in the RAM/DB dumps). The native `ApplyItemSetBonusToRecalc` (slotIndex 1000) applies the aggregated row; the caller walks the equipped set pieces and reads the `SET_ITEM` SQLite rows for the per-piece-count bonus tiers. **Importer: read the `SET_ITEM`/`SET_ITEMEXTRA` SQLite rows** for the thresholds.

---

## Corrections and closed tails (Task 12, static reads of 2026-12-19)

Read from the whole item loop `0x1457BF640`, `0x14577A550`, `0x145779770`, `0x14574E8F0`, `0x14574C970`, `0x1457BE220`, `0x1457A61B0` and the title bodies. Where this section differs from the text above, this section holds.

### Which set rows apply (Q12-1 tail, closed)

The caller is the item loop `0x1457BF640`, over the counted items in slot order. There is **no threshold test**. The client looks rows up by their exact number:

1. **Per item:** `SET_ITEM[item id]`, then `SET_ITEMEXTRA[item id]`, each applied with the item's slot.
2. **Per set** (`ITEMTABLE.ItemSetID`, a byte, not 0): the number starts at `set × 10000`, and each piece adds a weight by its slot code (the table in `docs/data/tables/item_set.md` §4, confirmed by the switch at `0x1457C0505`, plus the weapon codes 0 → `0x80000`, 1 and 2 → `0x100000`, 3 and 4 → `0x200000`). After the loop the one row of that number applies with `slotIndex` 1000.
3. **Per extra set** (`ItemSetExtraID`): the number starts at `((major << 4 | minor) << 8 | set) << 12` with the upgrade level of the **first** piece in slot order, then as above.

So a set never gives two rows. Each combination of pieces has its own row with the whole bonus, and a combination without a row gives nothing.

The level comes from the item's name (`0x14574C970`): the text between the first `+` and the next `)`. The qualities 5, 35, 38 and 41 split it at the `.`; without a `.` the body leaves 0.0, so "(+10)" of quality 35 finds no extra row.

### The columns behind the indices

`SET_ITEMS` (SDK) fixes every index. Two names above were wrong:

- `row[0x50]` is `TriggerExtrasID` → `m_TriggerSetItemExtras` (`+0x13F8`), and `row[0x5c]` is `ReduceDebuffDurationPct` → `m_ReduceDebuffDurationSetItem` (`+0x1408`). **Neither is a granted skill.**
- The low-HP skills are `row[0x51]` `UseSkillHP10` → `m_iHpRegenSetItem10Skill` (`+0x1454`) and `row[0x52]` `UseSkillHP20` → `m_iHpRegenSetItem20Skill` (`+0x144C`). `row[0x3f]` `IncHPRegenValue` → `m_IncreaseHPRegenValue` (`+0x13CC`).
- Runes 35 … 38 are gathering experience, gathering speed, crafting experience and crafting speed (`ERuinType`), not an elemental block.

The reset of the loop leaves `+0x13CC` and `+0x13D8` as they were; the server starts them at 0 (register row).

### Gear score (Q12-3, closed)

In `0x1457BF640`, per counted item: the class column (`GearScoreWarrior` … `GearScorePriest` by class category), plus `Effect2` unless it is above 9999, plus each counted rune's `trunc((f32) value × multiplier)` (`ITEM_RUNEGEARSCORE` by the item's `ItemClass`, the rune type and the class; 37 and 40 read the array of 34). In slot 8 the class column counts half (0 when it is below 1), but a shield keeps it whole, and so does a rogue's bow. The total is clamped to 0 … 2,100,000,000 and stored in `m_TotalGearScore` (`+0x134C`).

**Checked against two captures.** The official Priest's worn items give 1989, defence 207 and weight bonus 250 (its set row 1300224) and 4 against warriors (the row of `Earthshaker (+7)`): all equal to its s2c 0x13/0x02. The level-57 Priest gives 180, as captured.

### Maximum weight

`0x1457C1764`: `(level + STR + item STR) × 50`; × `+0x12A4` / 100 when that byte is above 100; plus the premium's property 13 percent; plus `m_sMaxWeightBonus`. `m_sMaxWeightBonus` (`+0x130C`) has **three** writers besides the reset, read at instruction level:

| Writer | Instruction | Source |
|---|---|---|
| `0x1457BD490`, case `0x1B` | `+0x130C += v` | a counted rune line of type 27 |
| `0x14577A550` | `0x14577A804`: `mov eax, [r9+0x6C]`; `add [rcx+0x130C], eax` | `SET_ITEMS.MaxWeightBonus` (the official Priest's 250 is this one: it wears no rune) |
| `0x1457BE220` (called by the item loop at `0x1457C0C03`) | `0x1457BE4AA`: `mov eax, [rdx+0x48]`; `add [rbx+0x130C], eax`, `rdx` = the slot's `ITEMTABLE` row, for the slots of the mask `0x1000980000` (19, 20, 23, 36) | `ITEMTABLE.Duration` of a worn bag: 720 in all three bag rows |

This corrects `re-bags.md` QB-3, which names the first writer only and gives a worn bag 0. The item loop's jump table (`0x1457C0E68`) skips the whole per-item part, runes included, for the slots 19, 20, 23 … 30 and 36, so a type-27 line on a worn bag adds nothing. The limit (`BONUS_MAXLIMIT` 54) comes after all three.

### Low-HP stamps (Q12-4, closed)

`HpChange` `0x1457A61B0` writes them after the HP, for a living player of class type 6, 8, 10 or 12 from level 60, when the call has an attacker (the player itself counts). With `T = (u16)(MaxHp × 20 / 100)`: a change from at least `T` to under `T` writes the Unix seconds unless a stamp stands; a change that ends above `T` clears it. The same for 10 %.

### Titles (Q12-4, closed as far as the recalc reads them)

- `0x145777FF0`: the battle-point ranking: the place in the primary ranking (type 1), else in the secondary one (type 2), selects the `SPESIFIC_TITLE_BONUS` row.
- `0x145778A90`: the grandmaster title (type 4), place = the profession level / 10. Its kinds (24, 25, 38 … 42, 48 … 50) are not read by the recalc.
- `0x145742A60` stores each value bounded by `BONUS_CLAMPLIMIT` (flat or percent bounds); a kind without a clamp row is dropped. `AllStat` fills the five stat members; `ext` reads the strength member for `AllStat` and for `StrStat`.
- The resistances take the kinds 11 … 16 in field order, after the limits.

### Still open

- The list of disabled set numbers (`0x14C48E160`): empty in the image, no writer read.
- What an id of `m_TriggerSetItemExtras` (1001 … 1041) names.
- The writers of the king, achievement and clan-ranking bonuses.

## A3 — LIVE READ: own stats baseline (2026-12-21, local server, read-only)

Read off the live pawn (`ModularPlayerCharacter_C` @`0x72760000`, the test character, lightly geared). This is the **baseline** snapshot; the with/without-one-gear-piece delta still needs an equip/unequip action (see the action list).

| Stat | Field | Offset | Live value |
|---|---|---|---|
| HP / Max HP | `hp` / `MaxHp` | +0x1054 / +0x1058 (4180/4184) | 2814 / 2814 |
| MP / Max MP | `mana` / `MaxMana` | +0x1060 / +0x1064 (4192/4196) | 4301 / 4301 |
| Max weight | `m_sMaxWeight` | +0x129C (4764) | 7700 |
| Carried weight | `m_sItemWeight` | +0x12A0 (4768) | 2816 |
| Weight bonus | `m_sMaxWeightBonus` | **+0x130C** (4876) | 0 — confirms the peer's +0x130C |
| Total weight bonus | `m_TotalMaxWeightBonus` | +0x14B0 (5296) | 0 |
| Physical attack (all) | `m_TotalPhysicalAttackAll` | +0x1494 (5268) | 0 |
| Physical defense (all) | `m_TotalPhysicalDefenseAll` | +0x1498 (5272) | 50 |
| Gear score | `m_TotalGearScore` | **+0x134C** (4940) | 30 — confirms the static +0x134C |
| Resistance bonus | `m_bResistanceBonus` | +0x1542 (5442) | 0 |
| Attack range / bow range | `AttackRange` / `BowAttackRange` | +0x33C8 / +0x3430 | 100 / 4000 |

Per-target attack/defense splits (`...ForWarrior/Rogue/Mage/Priest/Monster/Boss`) are all 0 on this baseline; the totals are `m_TotalPhysicalAttackAll`/`m_TotalPhysicalDefenseAll`. Item-sourced caps `m_sItemMaxHp` and `m_TotalMaxHPBonus` are 0 here.

**Byte +0x1604 (the "2nd HP cap 14300"):** offset 5636 has **no reflected UPROPERTY** (no HP-filter field lands there), so it is a native/raw byte — readable only via `read_memory` at pawn+0x1604, and meaningful only with high-HP gear on. Deferred to the gear-on pass.

## B4 (G-P4-25) — expired/socketed rune in the tooltip (kismet, 2026-12-20)
The rune/socket display is `ItemToolTipRune` → per-slot child `ItemToolTipRuneSlot_C`. `ItemToolTipRune` passes up to 4 slots (`RuneCode.Slot1..Slot4`), each as `CreateToolTip(SlotType/RuneType, SlotValue, LimitedSlot, RuinExpirationTime, RuinFlag)`.
- **Empty socket:** `CreateToolTip` does `GetDataTableRowFromName(DT_RuneInfoDb, RuneType)` and `popIfNot` — a slot with no rune row (empty) is **skipped, renders nothing**. Only filled sockets produce an entry.
- **`ExpirationTime` unit = a UNIX timestamp (seconds), shown as an absolute date — not a remaining countdown.** In `ItemToolTipRuneSlot`: `Greater_IntInt(ExpirationTime, 0)` gates it; `MMOGetUTCFromUnixTimeStamp(ExpirationTime)` → `GetDateTimeToString(UTC, true, true, 3)` formats the expiry date.
- **`ExpirationText` switches on `RuinFlag` (the socket state byte):**
  - **0 → "Duration: Permanent"** (no expiry).
  - **1 → timed:** if `ExpirationTime > 0` → **"Duration: Expires on {expirationdate}"** (the formatted Unix date); if `ExpirationTime == 0` → **"Duration: Timed"** (timed but no date set — an open/pending timed socket).
  - **2 → "Reforgeable"** (this is the "ended" state the question asks about — the client labels an ended/expired timed rune **Reforgeable**, not "Expired").
- **`LimitedSlot != 0`** adds **"This bonus is only valid when the {equip_slot_name} is equipped."**, where the slot name comes from `LimitedSlot`: 1-class per value among *Right Ring, Left Ring, Right Hand, Left Hand, Right Earring, Left Earring*. `LimitedSlot == 0` hides that line (unrestricted).
- Value line is `"{Info} {Value}"` (rune info text + `SlotValue`).

**Server rule:** per rune socket send `RuinFlag` ∈ {0 permanent, 1 timed, 2 reforgeable/ended} and `RuinExpirationTime` as a **Unix timestamp (s)**; the client shows the date for flag 1 with a non-zero stamp, "Timed" for flag 1 with stamp 0, "Permanent" for 0, "Reforgeable" for 2. Empty sockets carry no rune row.

## B5 (G-P4-25 remainder) — how a single socket is pushed, and what expiry writes (native map + Ghidra, 2026-12-21)

> **⚠️ SUPERSEDED / CORRECTED (T27, 2026-12-21).** The reading below that **`SocketRepID` / `this+0x1038` carries the rune-socket block and its OnRep re-applies runes is WRONG.** The replicated field at the pawn's `+0x1038` is **`IRep`** — the actor's **network replication id** (catalog `udp/classes.toml`: `IRep, handle = 56`; SDK `MMORelplicationComponet { ReplicationType RepType@0xC0; int64 IRep@0xC8 }`, `actor.toml`). Its "socket" is the **network socket / client actor-registry binding** (PlayerRep/AIRep/OtherRep tables), so its OnRep **re-binds the actor in the registry**, it does **not** push or re-apply a rune socket. The client's item/stat recalc (`0x1457BF640`, decompiled 2026-12-21) applies rune/item bonuses from the slot block and gates only on **isSlotOpen / SlotType / LimitedSlot — it does NOT check `RuinFlag`** (an expired rune's bonus is not dropped by a client flag test). **Therefore: how a single socket update and a timed rune's end are pushed by the official server is OPEN** — it is not `SocketRepID`/this OnRep. The per-slot socket block layout (Q12-1) and the tooltip derivation (B4) below remain valid; only the "carried by SocketRepID OnRep" mechanism is retracted.

**[RETRACTED mechanism, kept for the record]** The native map (`data/ufunction-native-map.json`) gives `MMO_Native_Player.OnRep_SocketRepID` @0x145554CA0 — i.e. the item's socket block is carried by a **replicated `SocketRepID`** with a native **OnRep**. So "update one socket of an item in the inventory or worn" works like this:

1. The server rewrites the item's socket block (the `row[0x53..0x5f]` socket/durability ints copied per slot into `player[0x1100]+slot*0x2C`, Q12-1 — the same block the tooltip reads for `RuneType/SlotValue/LimitedSlot/RuinExpirationTime/RuinFlag`, B4) and **bumps `SocketRepID`**.
2. On the client, **`OnRep_SocketRepID`** fires and re-reads the item's socket block, then re-applies the rune bonuses via **`MMO_Native_Player.SetItemRuinBonus` @0x14556CD90** → `AddItemBonusByType(type, value)` (@0x1457BD490, Q12-2) and refreshes the tooltip (B4). There is **no `UpdateItem`/`RuinSlot` opcode carrying a rune string** — the "rune string" the question refers to is the client-built tooltip text (B4), derived locally from the replicated socket block + `DT_RuneInfoDb`. (The worn vs inventory distinction does not change the carrier: both are the player's item array, replicated through `SocketRepID`.)
   - Related native socket/rune calls: `MMOClinetObjectMng.SendRuneSystemPacket` @0x14555ED90 (**c2s** rune-system ops — socket, upgrade, reforge requests), `MMO_Native_Player.ServerChangeItem` / `ServerChangeItem_v2` @0x145560AC0 / 0x145560B90 (server item rewrite), `PlayerControllerNative.ClinetKostumRuneItem` @0x1455177C0 (**s2c** costume-rune item), `MMOUtility.IsExpiratedRuneGradeUpdateScroll` @0x145543220 (expiry check on a grade-update scroll).

**What the server writes into the socket at the end of a timed rune.** When `now ≥ RuinExpirationTime` on a `RuinFlag==1` (timed) socket, the server flips that socket to **`RuinFlag = 2` ("Reforgeable")** and bumps `SocketRepID`; the client's OnRep then **stops applying that rune's bonus** (`SetItemRuinBonus`/`AddItemBonusByType` no longer counts the ended socket) and the tooltip shows "Reforgeable" instead of the expiry date. The **rune identity (`RuneType`/`SlotValue`) is retained** in the socket (so the slot still renders an entry and can be reforged) — only the state byte changes to 2; `RuinExpirationTime` is left as the (now past) stamp. So the end-state socket block = `{RuneType kept, SlotValue kept, LimitedSlot kept, RuinExpirationTime = past stamp, RuinFlag = 2}`.

### B5a — `OnRep_SocketRepID` decompiled (2026-12-21): what the client re-reads, in which order

> **⚠️ CORRECTED (T27, 2026-12-21):** this OnRep is the RepNotify for **`IRep`** (the actor's network replication id, `this+0x1038`, catalog handle 56), **not** a rune socket. What step 2/3 below call "the socket manager" and "re-apply the rune bonuses" is really the **actor-registry re-bind** (the client re-keys the actor in its PlayerRep/AIRep/OtherRep registry by `IRep`); the FUN_1456f2020 refresh and the 0x03 packet are the registry/network-socket path, **not** a rune re-application. Read the field names below as the network-replication binding, not a rune socket. Rune-socket update / expiry push remains OPEN.

The map address **0x145554CA0 is a UFunction exec-thunk** (31 bytes: advances the FFrame `param_2+0x20`, then tail-calls the pawn's virtual at **`vtable+0xDD8`**) — a stub, like the anvil's executor, not the body. The real OnRep body is that virtual, **`0x1457A4C30`** (resolved via the pawn vtable base `0x149E99BE0`: `*(0x149E99BE0+0xDD8) = 0x1457A4C30`). Its body, in order:

1. **Guard:** if the pawn state byte at `this+0x168` `== 3` → return (skips while in that state).
2. **Copy the replicated value** `SocketRepID` (`this+0x1038`) into the **item/socket manager** (`this+0xD60`) at **+0xC8**; copy a world/GI field (+0x868) into manager+0x130; **set the manager dirty flag manager+0x12e = 1**.
3. **Call `FUN_1456f2020(manager)`** — the socket **re-apply/refresh**: the manager re-reads the per-slot socket block (`row[0x53..0x5f]`, Q12-1) and re-runs the rune bonuses.
4. **Branch on `IsDedicatedServer`** (virtual `vtable+0x808`): **client** → enqueue a UI-update event `{byte manager+0xC0, SocketRepID}` into the PlayerController ring buffer (+0x8e0/+0x8e8); **server** → build a **0x03-tagged `MMOPacketBuilder` packet** (tag byte 3 + 1 + 8 bytes) and send it via the socket object at manager+0xD8 (vtable+0x30).

**Server write order (the question's point):** the client OnRep is triggered by the **`SocketRepID` change** and then **re-reads the socket block the manager points at** — so the server must **write the item's socket ints first and bump `SocketRepID` last**. `SocketRepID` is a change-token, not the payload; if it is replicated before the socket block is in place, step 3 refreshes stale data.

**Still flag:** the server-side **expiry writer** (where `RuinFlag` becomes 2) is a separate server path, not this client-apply OnRep; whether it zeroes `RuneType`/`RuinExpirationTime` vs keeps them stays inferred from the tooltip (B4 renders the rune row at flag 2 → retained). A capture of a rune expiring would byte-confirm.

## A3 delta + A9 equipment — LIVE (2026-12-21, PID 30200, local server, read-only)

Same-session, same pawn (`ModularPlayerCharacter_C` @`0xA0AA0000`, the observation Priest, Dorion). NB: the earlier "A3 baseline" (HP/MP 2814/4301) was a *different* session/pawn, so cross-session diffs are invalid — this is a clean within-session off→on delta.

### A3 — one gear piece OFF → ON (a defense piece)
| field | off | on | Δ |
|---|---|---|---|
| `iTotalDefanse` (+4784) | 165 | 189 | **+24** |
| `m_TotalPhysicalDefenseAll` (+5272) | 28 | 52 | **+24** |
| `iTotalAtackPower` (+4780) | 123 | 123 | 0 |
| `m_TotalGearScore` (+4940) | 30 | 30 | **0** |
| `MaxHp` (+4184) / `m_TotalMaxHPBonus` (+5276) | 3114 / 300 | 3114 / 300 | 0 |
| `m_sMaxWeight` (+4764) | 7700 | 7700 | 0 |
| resistances `iTotalFireR…PoisonR` (+4788…+4808) | 0 | 0 | 0 |
| native byte **+0x1604** | 0 | 0 | **0** |

- The piece is pure **physical defense +24**, applied to **both** `iTotalDefanse` and `m_TotalPhysicalDefenseAll` instantly on equip (server-pushed, reflected at once — no re-login needed).
- **`m_TotalGearScore` did NOT move** (stayed 30): this piece contributes 0 gear score (gear score is driven by rune/upgrade tiers, not plain defense — consistent with Q12-3), or the piece has no score tier. So gear score ≠ sum of defense.
- **Native byte +0x1604 = 0 in both states** → it is **not** a per-equip stat field; equipping/removing ordinary gear does not touch it. (The earlier hypothesis that it tracks a high-HP gear cap is unsupported here; it stays 0 with this gear.)

### A9 — `EquipmentArray` (+0x10F0 / 4336) live layout
`TArray<InventorySlotInfo>`, **40 entries** (indices 0-39), stride **104 B**, same `InventorySlotInfo` struct as the inventory (`ItemNum@0, Amount@4, SlotNumber@8, Duration@12, RemainingRentalTime@16, ExpirationTime@20, Ruin@24[64], SerialNum@88, bFlag@96`). The index = the equip-slot id; empty slots have `ItemNum=0, SlotNumber=-1`. Occupied slots observed (gear-off snapshot):

| idx | ItemNum | Duration | note |
|---|---|---|---|
| 3 | 320110074 | 1 | |
| 6 | 110010041 | 3972 | |
| 7 | 340110036 | 1 | |
| 8 | 110010044 | 5482 | |
| 10 | 241002001 | 7000 | |
| 13 | 241005001 | 7000 | |
| 15 | 808270000 | 0 | (costume/cosmetic range 8xxxxxxxx) |

So the equip slots in use are low indices 3-15; indices 14-39 are the extended/cosmetic range (one entry per kind). The structural layout is confirmed; populating specific kinds in 14..39 needs those item kinds equipped (item numbers from the controller). `Ruin` (64 B, the rune-socket block) rides each equipped entry (cf. B5).

### A9 update — full equipped `EquipmentArray` with cosmetics/wing/fairy on (2026-12-21)
After the user equipped the fairy + wing + costume, the extended slots (14..39) populate — answering A9's "one item per kind". `SlotNumber` = `EquipmentArray` index here (dense low range + a cosmetic band):

| Slot | ItemNum | kind |
|---|---|---|
| 1 | 242003001 | gear |
| 3 | 320110074 | gear |
| **5** | **800751000** | **Magical Looter fairy** (worn auto-loot; see `re-mount-pet.md` §17) |
| 6 | 110010041 | weapon (Duration 3960, ticking) |
| 7 | 340110036 | gear |
| 10 | 241002001 | gear |
| 13 | 241005001 | gear |
| 14 | 810638130 | **Nora Wing** (the instant-give item, now equipped) |
| 15 | 808270000 | costume |
| 18 | 808280000 | costume |
| 24-29 | 191332000 / 191372000 / 191382000 / 191392000 / 191343000 / 191492000 | **costume set** (Diabolic Armor pieces, Duration 6400) |

So EquipmentArray mixes real gear (low slots), the fairy (5), wing (14), and the costume/appearance band (15, 18, 24-29). Each entry still carries its `Ruin` 64-B rune block.

## Rune socket TCP 0x40 + costume rune (T35, static RE 2026-12-21)

### c2s — the rune-system opcode 0x40
`MMOClinetObjectMng.SendRuneSystemPacket` @0x14555ED90 is the BP-callable sender; it reads **3 bytes** (`FUN_141686b40` ×3) and calls **`FMMOClinetSocket_SendRuneSystem_0x40(byte a, byte b, byte c)`** → TCP **opcode `0x40`** (the "rune system" packet). The 3 bytes are the operation + slot selectors for the rune action (socket / remove / upgrade a rune stone into an item socket; exact byte roles — operation vs item-inventory-slot vs rune-inventory-slot/socket-index — are the 3 selectors, to pin from the builder or a capture). This is the single c2s for all rune-socket actions; the server validates and answers with the socket update (below).

Client-side gates before sending (`MMOUtility`): `IsRuneStoneItem` @0x145546180 (the dragged item is a rune stone), `IsRuneableItem` @0x1455462E0 (the target item can take a rune), `IsHavingAnyRuneSlot` @0x145543670 (the item has a free socket), `IsHavingSameRune` @0x145543780 (duplicate-rune guard), `GetRuneStoneGroupType` @0x145536750 (rune group/category), `IsExpiratedRuneGradeUpdateScroll` @0x145543220 (grade-upgrade scroll expiry). These decide whether the UI allows the socket and which 0x40 action to send.

### s2c — the socket result / update
- **`OnRuinUpdatePacket`** (`MMO_Native_Player`, BIE) — the rune-slot update push after a 0x40 action (the item's `ItemRuinSlot` changed).
- **`OnRep_SocketRepID`** @0x145554CA0 + **`OnPawnRecvSocketInfo`** — the replicated socket state (the `IRep`-bound socket registry; see B5/B5a above — this is *not* a per-rune value, it re-binds the actor's socket registry).
- The socketed state lives in the item's **`ItemRuinSlot`** struct (inventory.toml): `Slot1..Slot4`, each a `RuinSlotDetails{ SlotType = ERuinType }` — up to 4 rune sockets per item, each holding the socketed rune's `ERuinType`. This rides every `InventorySlotInfo.Ruin` (64 B) block (equipment/inventory, §A9).

### Costume rune
- **`PlayerControllerNative.ClinetKostumRuneItem`** @0x1455177C0 (s2c) + **`OnClinetKostumRuneItem`** (BIE) — delivers/updates a **costume rune** (a rune socketed into a costume item rather than a gear item). Same `ItemRuinSlot`/`ERuinType` model, but on the costume item; the dedicated s2c exists because costume items are a separate equip band (§A9 slots 15/18/24-29) and their rune changes are pushed on this record.
- A costume rune is socketed via the same 0x40 path (the target item is a costume, `IsRuneableItem` true), and the result comes back on `OnClinetKostumRuneItem` (costume) vs `OnRuinUpdatePacket` (gear).

### Server part (for the reimpl)
~~Accept TCP **0x40** `(opByte, slotByteA, slotByteB)`: validate per the client gates (rune stone item, runeable target, free/!duplicate socket, scroll not expired), apply the socket/remove/upgrade to the item's `ItemRuinSlot[n].SlotType` (ERuinType), consume the rune stone / scroll, and push the update — `OnRuinUpdatePacket` for a gear item, `ClinetKostumRuneItem` for a costume item; the socket registry re-binds via `OnRep_SocketRepID` (B5). Timed runes expire server-side (the rune-end push is still open, B5 remainder / capture-only).~~ **Withdrawn:** the request has no operation byte; its three bytes are the item's inventory slot, the rune slot and the stone's inventory slot (section "Rune socket 0x40: what the client proves").

~~**Open:** the exact 3-byte roles of 0x40 (operation vs slot indices) and the `ERuinType` value set — pin from the 0x40 builder decompile or a capture; the rune-expiry s2c (timed rune end) stays open (R-PROTO-1, capture-only).~~

## #4 resolved (static, 2026-12-22) — ERuinType, the 0x40 three bytes, DT tables, costume rune window
**`ERuinType`** (catalog `enums/rise/item.toml`, verified) — the socketed-rune kind: LOCK 0, UNLOCK 1, ACBONUS 2, HPBONUS 3, MPBONUS 4, STRSTAT 5, HEALTHSTAT 6, DEXSTAT 7, INTSTAT 8, MPSTAT 9, FLAMERESISTANCE 10, GLACIERRESISTANCE 11, LIGHTNINGRESISTANCE 12, POISONRESISTANCE 13, MAGICRESISTANCE 14, CURSERESISTANCE 15, ATTACKBONUS 16, EXPBONUS 17, COINBONUS 18, ATTACKBONUSBY{WARRIOR 19,ROGUE 20,MAGE 21,PRIEST 22}, ACBONUSBY{WARRIOR 23,ROGUE 24,MAGE 25,PRIEST 26}, MAXWEIGHTBONUS 27, BATTLEPOINTBONUS 28, DAGGERAC 29, SWORDAC 30, … (continues for weapon types). `RuinSlotDetails.SlotType` is this enum; `LimitedSlot` restricts a socket to a subset.

~~**The 0x40 three bytes** (from the rune window `RuneUpgrade/RuneUpgradeSystem` + `prepareAndsendCreateRuneSlotRequest`): `SendRuneSystemPacket(opByte, RuneSlot, selectorByte)` →~~ **Withdrawn:** the request has no operation byte; its three bytes are the item's inventory slot, the rune slot and the stone's inventory slot (section "Rune socket 0x40: what the client proves").
- ~~**arg1 `opByte`** = the action (create-slot / socket / upgrade; `IntToByte` of the op).~~
- **arg2 `RuneSlot`** = the **socket index** (0-3, which of the item's `ItemRuinSlot.Slot1..4`) — confirmed (passed as `RuneSlot` / `self.LastRuneIndex`, or a literal for a fixed slot). (Correction: the wire carries 1 to 4, as the answer's switch at 0x145641F40 reads it.)
- ~~**arg3 `selectorByte`** = the item/rune inventory selector (`IntToByte`).~~

**DT tables (#4 "which DT a kind/slot takes"):** per-equipment-piece `DT_*RuneValue` under `DataTables/RuneSystem/` (e.g. `Armor/DT_ArmorBootRuneValue`, `…GloveRuneValue`, + `_Expirated` variants for timed runes). Each maps `ERuinType` → the stat value for that slot/piece; the `_Expirated` table is the timed-rune value set. (Export the `DT_*RuneValue` tables from the PAK for the numbers.)

**Costume rune window** = `UserInterface/CosplayRune/CosplayRune`: calls **`ServerKostumRuneItem(itemslotByte, CosplayInventoryIndex)`** — `itemslot` = the costume item slot, `scrollSlot` = `CosplayInventoryIndex` (the rune-scroll in the cosplay inventory). So the costume rune uses the cosplay inventory, not the normal one.

## LIVE — authoritative ItemRuinSlot / RuinSlotDetails layout (read_class, 2026-12-22, #3/#4)
From `read_class` on the live structs (PID 16944) — this is the exact client-held rune-socket layout:

**`ItemRuinSlot`** (`/Script/RiseOnline/ItemRuinSlot`, 64 B) = four sockets: `Slot1`@0, `Slot2`@16, `Slot3`@32, `Slot4`@48 (each a 16-B `RuinSlotDetails`). It rides every `InventorySlotInfo.Ruin` (@+24) of the Inventory/Equipment arrays.

**`RuinSlotDetails`** (16 B):
| field | off | type |
|---|---|---|
| `isSlotEmpty` | 0 | bool |
| `isSlotOpen` | 1 | bool |
| `SlotType` | 2 | `ERuinType` (byte) — the socketed rune kind |
| `SlotValue` | 4 | int32 — the rune's stat value |
| `LimitedSlot` | 8 | `ERuinLimitedSlotType` (byte) — socket-position restriction |
| `RuinFlag` | 9 | `ERuinFlagType` (byte) |
| `RuinExpirationTime` | 12 | int32 — timed-rune expiry |

**`ERuinLimitedSlotType`** (the `LimitedSlot` rule — restricts which equip position a socket/rune belongs to): None 0, LeftEarring 1, RightEarring 2, LeftHand 3, RightHand 4, LeftRing 5, RightRing 6. (So some runes are limited to earring/hand/ring sockets.)
**`ERuinFlagType`**: None 0, **Expirated 1** (timed/expired rune), **Reforgable 2** (can be reforged). The timed-rune end sets `RuinFlag=Expirated` + uses `RuinExpirationTime`; the `DT_*RuneValue_Expirated` tables hold the timed values.

**Costume rune (live, Diabolic Armor worn, slots 24-29):** each costume `EquipmentArray` entry (e.g. SlotNumber 24-29, items 191332000/191372000/191382000/191392000/191343000/191492000) carries the same 64-B `Ruin` block at entry+24. So a costume rune (socketed via `ServerKostumRuneItem(itemslot, CosplayInventoryIndex)`) writes into that costume entry's `ItemRuinSlot.SlotN` — same model as gear, just on the costume item. (The user's costume has no non-trivial rune socketed right now; the layout is as above.) This fully answers #3 + #4's `LimitedSlot`/`ERuinType`/`RuinFlag`.

> **Corrected by Task 35** (the two sections below, read from the same Blueprint): the first byte of 0x40 is not an operation but the item's inventory slot (`InventorySlotSolo.Index`), the third the inventory slot of the stone; the stone says what is done. The costume window's `CosplayInventoryIndex` is the inventory slot of the coupon laid into it (`RuneItemSlot.Index_ID`), not a slot of a cosplay inventory.

## Rune socket 0x40: what the client proves (Task 35, cooked Blueprints and native code, 2026-12-22)

The system itself is built in phase 5 (K210 (2)); this section is its evidence. Sources: `RuneUpgradeSystem` (cooked, `UserInterface/RuneUpgrade`; offsets are in-memory script offsets) and the native `MMOUtility` functions. It settles the two points the section above leaves open for the request.

**The request.** `SendRuneSystemPacket(InventorySlot, RuneSlot, RuneStoneSlot)`, the names the catalog has: the item's inventory slot (`InventorySlotSolo.Index`), the rune slot, the inventory slot of the stone. There is no operation byte: the stone says what is done. Three calls send it:
- `prepareAndsendCreateRuneSlotRequest` (0x501): opens a rune slot. It sends only with the right opening item: 508150107 (permanent), 508150119 (timed), 508162000 (reforgeable, for an item `isReforgableItem` accepts), chosen by the window's active `ERuinFlagType`.
- ubergraph 0x476B: puts a stone into the chosen slot (`LastRuneIndex`) or clears it.
- ubergraph 0x48BD: rune slot 1 with the stone of the "random" slot.

**The answer.** `OnRuinUpdatePacket(succes, ErrrorCode, IsBurnMaterial)` (ubergraph 0x24355 of `ModularPlayerCharacter`) goes to `RuneUpgradeSystem.OnRecivePacket` and refreshes the inventory. A success (0x3BC3) whose third value is true shows "Failed to upgrading rune." in red: the attempt was carried out, the stone is gone, the rune did not take. A refusal (0x3E1D) shows the text of its code:

| Code | Text | Code | Text |
|---:|---|---:|---|
| 0 | You used the wrong stone! | 8 | Invalid rune slot. |
| 1 | You have the wrong item. | 9 | It is not suitable for this operation. |
| 2 | You used the wrong stone! | 10 | invalid rune stone. |
| 3 | This item is not suitable. | 11 | Generic Error. (11) |
| 4 | You don't have enough gold. | 12 | Missing or incorrect rune stone. |
| 5 | You can't upgrade this slot. | 13 | Generic Error (13) |
| 6 | You can only use this slot to clear runes. | 14 | Generic Error (14) |
| 7 | Please try again. | 15 | Generic Error (15) |

**The gold fee** (`getRuneCostByItemTable` 0x1455836C0): by the item's class byte (`+0xDC`, read here as `EItemClassQuality`: the values match) and the stone. Any other class returns -1.

| Class | Every other stone | 508150107 and 508150119 (opening a slot) |
|---|---:|---:|
| 1 | 1,000,000 | 10,000,000 |
| 2 | 2,000,000 | 25,000,000 |
| 3, 5 | 5,000,000 | 50,000,000 |
| 33, 35 | 7,000,000 | 100,000,000 |
| 36, 38 | 10,000,000 | 200,000,000 |
| 39, 41 | 12,000,000 | 400,000,000 |

`getFinalRuneCostPrice` (0x14557EC70) takes the premium's percent off: `price − price × percent / 100` with the premium value of kind 9 (`0x14578CD20`).

**The success rate** (`getRuneSuccessRate` 0x1455840A0), per stone; 0 for a stone not listed:

| Percent | Stones |
|---:|---|
| 60 | 508150101, 508150113 |
| 70 | 508150102, 508150114 |
| 80 | 508150103, 508150115 |
| 90 | 508150104, 508150108, 508150109, 508150116, 508150117, 508150118 |
| 100 | 508150105 to 508150107, 508150111, 508150112, 508150119, 508160000, 508161000, 508162000, 508163000 |

This disagrees with the data: `SuccessRate` is 10000 in every row of `content.rune_stone`.

**`getMaximumUseableRuneCount`** (0x145582190) depends on its kind, its class and its upgrade level, per rune flag; it was read but not written down as a table. The RE peer reads its 8 or 9 as a cap of the upgrade step, not a slot count (last section below).

**Not proven: the bonus.** Nothing in the client says how the server picks it. The weights (`Droprate`) of a permanent stone add up to 6300 to 8200 instead of 10000 (6600 boots and gloves, 7050 to 7800 helmets, 6300 to 6600 pads, 7050 pauldrons, 7800 to 8000 weapons, 8200 shields). They are 0 in `DT_DefaultRuneValue` and in the four jewellery tables. Which table an item uses is read only from the table names. Gap row G-P4-171.

## Costume rune (Task 35, cooked `CosplayRune` and `MMOPlayerController`, 2026-12-22)

This corrects the section "Costume rune" above: the request is an RPC of its own, not 0x40, and `ClinetKostumRuneItem` carries nothing.
- A right-click on a coupon opens the window `CosplayRune` (`Inventoryv2.IsCosplayRune`). It takes a coupon of kind 130 that `DT_SpesificItemBonusDB` lists, and an item `IsValidItemForSpesicifBonus` accepts (the row's `UseableItemKind`, 252, or its `UseableItemList`, empty in every row).
- The confirm button sends `ServerKostumRuneItem(itemslot = the costume's slot, ScrolSlot = the coupon's slot)` (0x14AE) and switches the window's buttons.
- `ClinetKostumRuneItem()` runs the window's `ShowUI` (`MMOPlayerController` 0x1AAA2, `CosplayRune` 0xD3B): it empties both slots, reads the inventory again, closes the question and gives the buttons back. So it is the end of a request, done or refused.
- The server body is an empty stub in the client (`PlayerControllerNative` vtable +0x10C8 → 0x1412B41B0). Which rune slot the bonus goes into, and what happens to a bonus already there, is not in the client. Searched: the call is named by the package `CosplayRune` alone, so no Blueprint carries a server body; the window clears its one rune slot widget and never reads `Slot1` to `Slot4` of the costume; the coupon's `SlotType` (`ESpesificRuneBonusType`: Primary, Secondary, Tertiary, Quaternary) is copied with the table row (`GetSpesificRuneStoneInfo`, 0x1455C6A10) and used by nothing found. The server takes these four places for the four rune slots (guessed, G-P4-170).

## L2 — EquipmentArray index == EquipmentType (verified) + correction to the costume-slot labels (2026-12-22)
`EquipmentArray` is container 3; **the array index EQUALS the `EquipmentType` enum value** (inventory_slot.md §4 verified; confirmed by `ModularPlayerCharacter::CospPlayItemKon` switching EquipmentType 0..39 and the equip handlers). The item table's `Slot` column (0..127) is a separate equip-position CODE, mapped to EquipmentType by `ItemEquipmentType`. Verified index→kind (EquipmentType enum, in-game dump):
`0 Rightear, 1 Head, 2 Leftear, 3 Neck, 4 Torso, 5 Shoulder, 6 WeaponRight, 7 Waist, 8 WeaponLeft(offhand/shield), 9 Rightring, 10 Legs, 11 Leftring, 12 Hands, 13 Feet, 14 COSP_WINGS, 15 COSP_HELMET, 16 COSP_GLOVE, 17 COSP_GLOVE2, 18 COSP_BREAST, 19 COSP_BAG1, 20 COSP_BAG2, 21 COSP_FAIRY, 22 COSP_TATTOO, 23 COSP_BAG3, 24 CRAFTITEM_TYPE1, 25 CRAFTITEM_TYPE2, 26 CRAFTITEM_TYPE3, 27 CRAFTITEM_TYPE4, 28 CRAFTITEM_TYPE5, 29 CRAFTITEM_MINING, 30 CRAFTITEM_WOOD, 31 COSPITEM_TATTO1, 32 COSPITEM_BADGE1, 33 COSPITEM_BADGE2, 34 FOOT_BANGLE, 35 HAND_BANGLE, 36 COSP_BAG4, 37 GORGET, 38 MEDAL, 39 PIERCING`. Worn bags occupy 19/20/23/36 and spill into container 4 (Bag 0..99).

**CORRECTION (flag):** my earlier live-read labels — "costume = EquipmentArray slots 24-29 (Diabolic Armor)" and "Magical Looter = slot 5" (used in §above / F3 / the #3 costume-rune note) — **conflict with the verified EquipmentType enum**: index **24-29 = CRAFTITEM_TYPE1..5 + CRAFTITEM_MINING** (craft tools, NOT costume), and index **5 = Shoulder**. The costume pieces live at **14-23 and 31-33**. I read the live `SlotNumber`=24-29 holding item numbers 191xxx and *guessed* "Diabolic costume" from the number range without confirming the item names; per the enum those are the craft-tool slots. **Resolution needs the live "wear one of each kind" read (L2 residue)** to bind specific items (e.g. the 191xxx items, "Magical Looter" @5) to their indices. Until then, treat the index→kind table above (enum-verified) as authoritative and the earlier 24-29=costume / 5=Magical-Looter labels as **unconfirmed/likely-wrong**. The costume rune (`ServerKostumRuneItem`) therefore sockets into a **COSP_* costume entry (14-23/31-33)**, not 24-29.


## 0x40 op-byte WITHDRAWN (2026-12-22)
Earlier text framed the c2s rune packet as `SendRuneSystem_0x40(op, slot, selector)` with an operation byte. Per the peer's phase-4/p4-rows capture analysis the **c2s 0x40 record has NO operation byte** — add-vs-clear is driven by the **stone used** (item slot + stone slot; the stone type decides socket vs clear). Treat the 0x40 record as (item slot, stone slot), not (op, slot, selector). Also: `getMaximumUseableRuneCount`'s 8/9 is an item upgrade-STEP cap (parsed from the item string, class 3/5->9, accessories->8), NOT a rune-slot count (slots are fixed at 4). See [[re-quests]] R6 correction.

## L3 — LIVE: native AutoLootSettings struct offsets + runtime values (2026-12-22, PID 16084, build 3794, local server, read-only)

The last needs-live piece of L3 (the native `AutoLootSettings` struct byte-offsets + runtime defaults) is **RESOLVED** from a live `read_instance` + `read_memory` of the own `MMOPlayerController_C` (addr 0x7FF33F24C800). Live == Ghidra addresses.

**Controller field offsets** (`MMOPlayerController_C`, props_size 6096):
- `AutoLootSettings` : StructProperty, **offset 4984 = 0x1378**, size 40
- `AutLootSettingsHash` : int32, **offset 5024 = 0x13A0**
- `AutLootSettingsLastUpdateTime` : int32, **offset 5028 = 0x13A4**

**Native `AutoLootSettings` struct layout (40 bytes)** — decoded from the live 40-byte blob `40DAD8FEE97F0000 0D000000 10000000  60C093BEE97F0000 0A000000 0C000000  01 000000  00000000`:
- `+0x00` `ItemKindList`  : TArray<int32> (data ptr / Num / Max) — live Num=13, Max=16
- `+0x10` `ItemClassList` : TArray<int32> (data ptr / Num / Max) — live Num=10, Max=12
- `+0x20` `IsCounteableLoot` : bool — live **true**
- `+0x24` `MinSellPrice`     : int32 — live **0**

This confirms the static L3 field set (ItemKindList int[], ItemClassList int[], IsCounteableLoot bool, MinSellPrice int — built in `WBP_ItemLootLimit.SendLootOptions`, sent via `Server_SetAutoLootingOptions`@0x145567FA0, filtered per-loot by `CheckLootOptions`@0x145677830) and pins the exact offsets. No separate auto-gold field exists (confirmed: struct is exactly 40 B, two int-arrays + bool + MinSellPrice). The array *element* contents (the 13 kind-ids / 10 class-ids the user had configured) were not captured — the dumper pipe dropped on the follow-up read; they are per-account savegame values, not a protocol fact.

### B6a — vtable base captured (resolution still one read short)
Live C++ vtable ptr of `MMOPlayerController_C` (object+0x00) = **0x149EC3460**. `Server_UpgradeAwakeLevel` body = the slot at **vtable+0xFF8 → 0x149EC4458** (read the 8-byte fn ptr there, then open it in Ghidra). The slot read itself failed — pipe dropped before it returned — so B6a still needs **one** more live read (8 bytes @ 0x149EC4458), plus the pet-upgrade slot at SocialSystem vtable+0x838 (CDO `Default__SocialSystemNativeComponet`@0x7FE8DE7CF940 is a valid vtable source — object+0x00). Next in-world session closes it.

## A6 (partial) — controller vtable slots +0xFF8 / +0x1088 are empty client stubs (static, from the live vtable base, 2026-12-22)

With the live controller vtable base in hand (`MMOPlayerController_C` object+0x00, captured this session), the two controller slots A6 asks for were read **statically in Ghidra** (vtable is in fixed .rdata, live==Ghidra):
- vtable+0x00 (slot 0) = `0x1454EC2A0` — a real code body, so the base is a genuine vtable.
- vtable+**0xFF8** (`Server_UpgradeAwakeLevel` Impl) = `0x1412B41B0`
- vtable+**0x1088** (sign-in reward hours Impl) = `0x1412B41B0`

`0x1412B41B0` is an **empty no-op** (`return;` — an asio no-op folded by identical-code-folding; it also fills slot 1). So **both** awaken and sign-in Impl slots are empty in the shipping client. That is the expected shape for a client→server (`Server_*`) RPC: the client-side Impl does nothing, the client only marshals + sends over the net driver, and the real body runs **server-side**. 

Consequence: A6's awaken (+0xFF8) and sign-in (+0x1088) have **no client body to read, live or static** — they are confirmed server-authoritative sends. These two drop off the live list. Still open and genuinely live (need each instance's own vtable base, one read each, in-world): pawn **+0xFA0** (`CanAttack` — a query, likely a real body) and SocialSystem **+0x838** (animal exchange — likely another empty `Server_*` stub, to be confirmed).

## Phase 5 Task 3: what the tables and the window add (2026-12-22)

Read from the snapshot of build 2026-12-04 and the cooked `RuneUpgradeSystem`; code: `ro_content::rune`, `ro_game::item::rune`.
- **An Arcstone carries its bonus in its duration.** The monster pools hand out 508150115 with the durations 3001, 4001, 5001 ... 42001 and 508150116 with 2001 ... 42001 (`monster_drop_pool_item`). A row of the `_Expirated` tables has the number `item class x 1,000,000 + bonus type x 1000 + level`: 3003001 is "HPBONUS_Epic_+1". So class of the stone x 1,000,000 + its duration is the row it writes (`guessed`: three number systems that fit, not read from code). The `+1` to `+7` is the level of the stone, not the upgrade step of the item: rows exist up to +5 (epic) and +7 (unique), while a temporary socket needs step 9 or 8.
- **What is rolled for an Arcstone** is the lifetime: every filled row has three entries, 43,200, 86,400 and 129,600 minutes with the weights 5,000, 3,000 and 2,000. Only weapons and shields have filled rows, only for the classes 3 and 33; an epic shield has the Magic Bonus alone.
- **The kinds without a temporary socket are the four armour kinds** 0xD2, 0xDC, 0xE6 and **0xF0** (210, 220, 230, 240): `T + 0x2E` = 30 is 0xF0. The list in `docs/phase-5/re-peer-answers.md` R6 and the plan write 0xF6, which is no item kind.
- **Jewellery has fee classes too.** The rings, earrings, necklaces and belts of the classes 1 to 3 (kinds 91 to 94) stand in the client's fee table, so K216 (1) has to be decided by the kind, not by the class.
- **States of a socket:** `isSlotOpen` false = it does not exist; type `LOCK` = locked, `UNLOCK` = empty, else the rune (drop generator `0x14579D730`; the rows of 508160000 and 508162000 write `UNLOCK`, 0).
- **`RuneSlot` of the request** is chosen by the window (`LastRuneIndex` from the event's `RuneIndex`, the function's own parameter for an opening, the constant 1 for the third call). It counts from 1, as the catalog has it.
