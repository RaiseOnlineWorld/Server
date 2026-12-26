# P9-318 (A-5) — GetUpgradeRequiredDatas_Server 3rd param is `IsOnlyGradeUpdate`, not "IsResetQuest" (2026-12-25)

Static confirmation from the catalog net-field tables + the native body. No live/export needed.

`SocialSystemComponent_C.GetUpgradeRequiredDatas_Server` (c2s, NetReliable|NetServer, Phase-4 Task 11b)
takes three params:

1. `ItemId : i32` — the item to upgrade
2. `ScrollID : i32` — the scroll chosen (0 = every scroll the item takes)
3. **`IsOnlyGradeUpdate : bool`** — "only the scrolls that raise the grade, without the enchant,
   refinement and restoration scrolls"

The third parameter's real name is **`IsOnlyGradeUpdate`** (source: `class-net-field-tables.json`
`SocialSystemNativeComponet.GetUpgradeRequiredDatas_Server`; the native
`getItemUpgradeRequiredItems` @ image-relative `0x14574DE80` keeps three lists — `gradeUpdate`,
`bonusUpdate`, `conversionUpdate` — apart, matching the "only grade update" meaning). The SDK, the
catalog and the code all name it `IsOnlyGradeUpdate`.

## Correction
`docs/phase-4/re-quest-awake-structs.md` (B6a) and a register row of `docs/phase-3/guessed-values.md`
call this third parameter **`IsResetQuest`** — that is a **misnomer** (it has nothing to do with
quests; it is the grade-only scroll filter). They should read `IsOnlyGradeUpdate`. This closes the
R-PROTO-1 risk (a reader renaming the catalog field) for A-5: the catalog is correct; the two docs are
the ones to fix (owned by Phase 5 T1 / P4-C57).
