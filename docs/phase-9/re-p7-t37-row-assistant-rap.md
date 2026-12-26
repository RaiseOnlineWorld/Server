# Phase 7 T37 — ROW Assistant (ROWA / GameRAP panel) (2026-12-26)

The "ROW Assistant" from the 17.0.1 SDK header. (Earlier kismet regex matched `Party*` by mistake; the
real symbols are `ROWAssist*` / `RAP` / `GameRAP`.)

## What it is: the GameRAP data panel
`ROW Assistant` = the **RAP** (`/Game/MMO/Blueprints/UserInterface/Emre/GameRAP/`), an in-game
lookup/almanac over the game databases. Pages (all `UserWidget`):
- `WBP_RAP_ItemPage_C` — item lookup.
- `WBP_RAP_MonsterPage_C` — monster lookup.
- `WBP_RAP_MonsterDrop_C` (+ `WBP_MonsterDropSub_C`) — a monster's drop table: `vbxItemList`,
  `vbxPercentList`, `vbxRuinList`, `txtDropIndex`, `tmpItemArray : TArray<int32>`,
  `tmpPercentArray : TArray<int32>`, `btnLoadDrop` / `btnUpdateDrop`.
- `WBP_RAP_SetItem_C` — set-item lookup, with an EditableText per SET_ITEM column (`txtDataTriggerExtrasID`,
  `txtDataUseSkillHP10`, `txtDataUseSkillHP20`, `txtDataUseAutomaticAntiDefSkill`, `txtDataWarriorApBonus`,
  `txtDataWarriorACBonus`, `txtDataXPBonusPercent`, `txtDataSTRBonus`, `txtDataStaminaBonus`,
  `txtDataSetRealID`, `txtItemNum`, …) — matches the SET_ITEM schema from T38.
- `WBP_RAP_UserPage_C` — user/character lookup.

The pages are **editable** (EditableText fields + `btnLoadDrop`/`btnUpdateDrop` load/submit) over the same
data the client DBs hold (ITEMBASE, MonsterInfoDb, drop tables, SET_ITEM). The `Emre/` author folder + the
load/update buttons point to a **developer/GM data tool** (view and push data), not a plain player
encyclopedia; confirm the GM gate in the open path if it matters.

## How it opens
- `BP_ActionManager_C.ROWAssistantPress` (MulticastInlineDelegate) + `BP_ActionManager_C.ROWAssistant`
  (`BP_KeyAction_C`) — the keybind action.
- `Left_Button_RowAssistant` (sidebar button) + `RowAssistantNiagara` (its FX).

## Premium tie-in
`PREMIUM_ITEM.DailyROWAssistGiftHours : int32` (a `TableRowBase` column) — a premium reward that grants a
number of **ROW-Assist hours** per day, so ROW-Assist access is a timed/premium entitlement.

## Open
- Whether the RAP editor pages are GM-gated or shipped to players (the EditableText + update buttons read
  as a dev/GM tool) — needs the open-path authority check or a kismet decode of `btnUpdateDrop`'s handler.
- What "assist hours" actually unlock (lookup time vs an auto-assist mode) — the gift is clear; the consumed
  feature needs the ROWAssist consumer code.
