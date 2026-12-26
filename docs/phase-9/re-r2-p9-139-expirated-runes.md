# R2 / P9-139 — `*_Expirated` rune tables, Arcstone socket refresh, timed-rune hand (2026-12-25)

Three sub-questions on timed ("expirated") runes. Live DataTable reads + filelist; no disk
export. No player data.

## 1. The `*_Expirated` rune tables and their readers

The rune system has, **per equipment slot**, a base `DT_*RuneValue` table and a parallel
`DT_*RuneValue_Expirated` table (row struct `RuinStoneInfo` =
`{RuneStoneName: FString, RuneStoneID: i32, SuccessRate: i32, RuneTypes: TArray}`):

- **Base** table (e.g. `DT_JewelryRingRuneValue`, 4 rows) = the rune stones by rarity —
  "Common Rune" / "Rare Rune" / "Epic Rune", `RuneStoneID` 508150101-103.
- **`_Expirated`** table (e.g. `DT_JewelryBeltRuneValue_Expirated`, **5280 rows**) = the
  **timed-rune bonus catalog**: one row per stat×grade×level, named like
  `"PHYSICAL DEFENSE BONUS_Common_+0_(Expirated)"`, `"…_+1_(Expirated)"`, …, keyed by its
  own `RuneStoneID` (e.g. 1002000, 1002001, …) with the bonus in `RuneTypes`.

So a reader resolves a **timed** rune's effect by its `RuneStoneID` against the matching
slot's `*RuneValue_Expirated` table (the `"(Expirated)"` rows), exactly as a permanent rune
resolves against the base `*RuneValue` table.

## 2. Which record refreshes a socket after an Arcstone (timed rune) ends

An Arcstone is a time-limited rune. When its timer ends, the socket is refreshed to the
rune's **`"(Expirated)"` `RuinStoneInfo` record** — i.e. the row in the slot's
`*RuneValue_Expirated` table whose `RuneStoneID` matches, named
`"<BONUS>_<grade>_+<n>_(Expirated)"`. That `_Expirated` record is what the socket shows once
the active timer is over (the expired-state bonus / grade), replacing the active rune's
display. The socket-info refresh itself rides the s2c rune-socket update
(`OnPawnRecvSocketInfo`, see `re-p9-093-costume-socket-live.md`) and is applied through the
rune-stone info map setter (`SetSpecisificRuneStoneInfoMap`). (The native
`RuneStoneInfoExpiratedInit` seen in the 17.0.0 dump is the init/refresh of this expirated
state; it was not loaded in the char-select game state captured here, so only the table +
map path is confirmed live — the exact native body is the one residual.)

## 3. Is a timed rune right-hand only? — No

Every socketable slot has a `_Expirated` (timed) table, from the complete filelist set:

- **Weapon**: OneHand, **TwoHand**, **Shield** (all + `_Expirated`).
- **Armor**: Boot, Glove, Helmet, Pad, Pauldron (all + `_Expirated`).
- **Jewelry**: Belt, Earring, Necklace, Ring (all + `_Expirated`).
- **Tools**: Gathering (`_Expirated`), plus a `DT_DefaultRuneValue_Expirated`.

So a timed rune is **not** right-hand only — it applies to any socket, including the
two-hand weapon, the **shield (off-hand/left)**, every armor piece, all jewelry, and
gathering tools. (A live search in the char-select state surfaced only the one-hand table
because the others weren't loaded yet; the cooked set above is authoritative.)

**Method:** live `read_datatable_rows` of `DT_JewelryRingRuneValue` (base) vs
`DT_JewelryBeltRuneValue_Expirated` (timed) + `read_search_objects`; the complete
`DataTables/RuneSystem/**RuneValue*` set from `exports/build17-filelist.txt`; costume-socket
path from `re-p9-093`. No player data, no addresses (image offsets only), no keys.
