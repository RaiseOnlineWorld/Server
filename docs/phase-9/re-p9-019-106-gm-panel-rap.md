# Phase-9 P9-019 + P9-106 — the GM panel is the RAP system (2026-12-24)

The GM panel was located by the peer's route ("find the widget that calls the RPC"): a kismet export of all
UserInterface widgets, grepped for `GmGiveRewardEx`, points at **`WBP_RAP_UserPage`**. The GM panel is the
**RAP** admin system (`WBP_RAP_Main` + sub-pages `UserPage`, `UserInventory`, `SkillEditor`, `SelfPage`,
`MonsterPage`, `ServerPage`, `MagicTriggerEditor`, `EventManagerPage`, `ItemPage`, `SetItem`, `MonsterDrop`,
`ZoneBonusPage`, `TableViewer`, …) — the "GameRAP" panel (Alt+J). Offline kismet (build-17 paks). No PII.

## P9-019 — does a GM page round a number when it fills its form? (skill times)
The skill times are edited on **`WBP_RAP_SkillEditor`**. Its kismet has **no `RoundToInt` / `Truncate` /
`Floor` / `Ceil` / int-conversion** calls on the field-fill path. ⇒ the skill-editor **does not round** the
values when it loads/fills the form: an **untouched page saves the value unchanged** — opening a skill and
re-saving it without touching a field is **not** a silent edit. (So the GM can safely open a page to view it;
only a field the GM actually changes is written differently. This answers the G-P8 concern: no
display-rounding means no accidental edit from merely opening the page.)

## P9-106 — `Server_GmGiveRewardEx.iRewardType` category map
`WBP_RAP_UserPage` is the reward page. Its give flow (`btnGiveITem` → `ExecuteUbergraph`) fills:
`txtItemID`, `txtItemCount`, `txtItemDuration`, `txtItemFlag`, `txtItemExpiration`, `txtItemRental`, the four
`ComboBoxRuneType1..4` + `K2Node_MakeStruct_ItemRuinSlot` (so an item give carries the full
`InventorySlotInfo` incl. its ruin sockets), **and `txtGoldText`** (a gold give). The reward **categories**
the panel offers (from the RAP literals) are **Item / Gold / Cash / Coin** — i.e. `iRewardType` selects which
of these the `i64` amount means (Item uses the item fields; Gold/Cash/Coin use the amount as currency). So:
- `Server_GmGiveRewardEx(FString, u8 iRewardType, i64 amount)` (shape from live batch 3, vtable+0x998):
  **`iRewardType`** = the reward **category** chosen on the RAP UserPage — **Item, Gold, Cash, Coin** (the
  item path also exists as the sibling `Server_GmGiveRewardItem`, which carries the full item struct).
⇒ the panel is found and the category set is identified (Item/Gold/Cash/Coin). **Residual:** the exact
`u8` value per category (the combobox option→byte map) is the RAP reward-type combobox's `UnderlyingType`
enum — a further kismet dig of the UserPage combobox or a live `read_list_enums` of the reward enum (the
client dropped before I could read it live). The call is no longer blanket-refused for an unknown shape
(shape + categories known); only the 4 byte values are the remaining micro-detail.

## Net
The GM-panel "widget not found" blocker is removed: it is the **RAP** system (`WBP_RAP_*`). P9-019 answered
(no rounding → untouched page is not an edit). P9-106 answered to the category level (Item/Gold/Cash/Coin via
`iRewardType`); the exact per-category byte is the one residual (combobox enum / a live read).

## 2026-12-25 addendum — the residual byte domain
A re-scan of `WBP_RAP_UserPage` kismet (Ingame_1701) pins the residual: `GmGiveRewardEx` is called with
`iRewardType` as a **byte literal, domain {1, 2, 3, 4}** across four call sites (plus one dynamic path
that feeds `iRewardType` from an `EX_SwitchValue`). So the four categories **Item / Gold / Cash / Coin**
map onto bytes **1..4**. The one micro-detail still not statically pinned is the exact pairing (which
byte is which category); the labels are not kismet string literals and `GmGiveRewardEx` takes a bare u8
(no enum), so the pairing settles with a **button-handler trace** (which `btnGive*` event reaches which
byte) or a **live GM-give read** (send one of each category and read the byte on the wire — a GM *write*
that needs the user's own grant, not startable from here). Domain + categories known; pairing is the
only open micro-item. (Supersedes the throwaway `re-p9-106-019-gm-panel-rap-unblock.md`, now removed.)

---
Rows ticked: P9-019 (no rounding), P9-106 (GM panel = WBP_RAP_UserPage; categories Item/Gold/Cash/Coin;
byte-values residual). Evidence: kismet of `WBP_RAP_*` (build-17) + GmGiveRewardEx shape (live batch 3).
Game data only; no player/character data, no network addresses, no keys.
