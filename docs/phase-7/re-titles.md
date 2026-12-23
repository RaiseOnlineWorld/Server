# Phase 7 — Titles (King system + ranking/national title bonuses) (static RE 2026-12-22)

New RE section for #19 (the coverage scan lists "Titles: ranking, king and achievement titles that feed the stat recalc" with gap rows G-P4-27 / G-P7-10 and no dedicated doc). Titles feed the stat recalc, so they matter to combat. Phase 7 per K132 (rankings/titles stay in Phase 7).

## King title system
The "King" is the server-wide title holder per category (a ladder winner). Records on `NativePlayerState` / beacon / `MMOGameState`:
- **`OnKingTitleChange`** / **`Client_KingTitleChange`** @0x145513750 (s2c) — a character's king-title changed. `MMOGameState.UpdateKingModuleTitle` @0x145577410 applies it.
- **`Client_RecvFromPortal_KingAllTitleOwners`** @0x145513C00 (beacon `MMOOnlineBeaconClientServer`) — the full set of king-title owners pushed from the portal/world beacon (cross-zone).
- Lookups: `NativePlayerState.GetKingSystemCharacterIdToTitleID` @0x14552C080 / `GetKingSystemTitleIdToSPlug` @0x14552C1A0 (and the `GetMy…` variants) — map character→titleID and **titleID→`SPlug`** (the title's **stat plug** = the bonus it grants). `GameManeger.getMyKingTitleId` @0x1455825B0, `LoadAllKingTitles` @0x145549490.
- Icons: `PlayerNamePlate.GetPlayerKingTitleIndex` @0x145530EC0; `DataTables/Ranking/DT_KingTitleIcons{Lunaskar,Protean}` (per-nation king-title nameplate icons).

## Ranking / national title bonuses (the stat-recalc feed)
- **`Client_RecvFromPortal_NationalTitleBonuses`** @0x145513F20 (beacon) — the national title bonuses pushed from the portal.
- **`GameManeger.getExtrenalTitleBonuses`** @0x14557E590 and **`SqlLiteBlueprintFunctionLibrary.GetSpesificTitleRankingBonus`** @0x1455DF2B0 — resolve a title → its ranking **stat bonus** (from the title DB). These are the "titles that feed the stat recalc" (G-P4-27): a held title/rank contributes a stat plug applied in the recalc (cf. `re-sets-runes` recalc).
- Nameplate: `PlayerNamePlate.SetIsShowTitleIcon` @0x14556C7C0 / `SetIsShowEnemyTitleIcon` @0x14556C070, and the primary/secondary **ranking** icons (`GetPlayerPrimaryRankingIndex`/`SetIsShowPrimaryRankingIcon`, see `re-friends` ranking). Ranking itself = `Server_GetPlayerRanking` / `Client_GetPlayerRanking` (re-friends).

## NPC titles
`MMO_Native_Player.GetNpcTitle` @0x14552F8F0 / `SetNpcTitle` @0x14556E920 — an NPC's displayed title (named/elite/boss tag), separate from player titles.

## Server part (for the reimpl)
- King system: track the title holder per category; on change push `Client_KingTitleChange` + broadcast owners via the beacon (`KingAllTitleOwners`); apply the title's `SPlug` stat bonus to the holder's recalc.
- Ranking/national titles: compute the ranking, grant the per-title stat bonus (`GetSpesificTitleRankingBonus` table), push `NationalTitleBonuses`; the client renders the nameplate icon + applies the bonus in the recalc.
- Title → stat-bonus table and the king-title categories = server/DB (`DT_KingTitleIcons*` is only the icons; the bonus `SPlug` table is server-side).

## Open / needs data or capture
- The title→`SPlug` (stat-bonus) table values and the king-title category list (server/DB export).
- Exact param layouts of `Client_KingTitleChange` / the beacon owner/bonus pushes (live `read_functions` / capture).
- Achievement titles (if distinct from king/ranking) — not separately found; may be part of the ranking/title set.

## 7-21 — titles (static, 2026-12-22)
**`nTitleID`** = param of s2c `MMOPlayerState_C.Client_KingTitleChange(nTitleID)`, type **u8** (TEnumAsByte; dump drops the enum so true width <8b), status guessed. It is the king-title id `EExternalTitleTag` (verified): None0, King1, Queen2, Prince3, General4, Warlord5, Archmage6, Healer7, Guard_Captain8, Bounty_Hunter9, Gatherer10, Crafter11, Gambler12, Trader13, Greedy14, Scholar15 (MAX16 → 15 bonus-granting king titles). (SocialGameState_C.KingTitleOwnerInfo holds 16 holder slots/nation incl. a "Foolish" slot; the stat-bonus tag enum covers the 15 above.) Applied by MMOGameState.UpdateKingModuleTitle; full owner set via beacon `Client_RecvFromPortal_KingAllTitleOwners`.
**`ExternalTitleBonusesOn`** = a `MechanicKey::ExternalTitleBonusesOn` mechanic-setting (unit Count, range 0..1) = a **0/1 on-off toggle** for whether external (king/achievement) title stat bonuses apply (default 1 in fixtures); server setting, not a per-title field.
**Achievement titles ARE a separate channel** (corrects earlier re-titles "not separately found"): s2c `ModularPlayerCharacter_C.ClientExternalBonusInfo(NewKingBonus:ExternalTitleBonuses, NewAchievementBonus:ExternalTitleBonuses)` carries **two** ExternalTitleBonuses structs — king-title bonus and achievement-title bonus (separate char fields kingTitleBonus/achievementTitleBonus) feeding the stat recalc.
**`ExternalTitleBonuses`** struct (verified, 48 members): `TitleTag:EExternalTitleTag[5b]` + ~13 stat plugs each `ExtraBonusInfo` (Str/Dex/Hp/Int/Mp, MaxHp, MaxMP, WeightBonus, PhysicalAP/Defense, AgainstWarrior/RoguePhyAP…). Bonus kinds = `EExternalBonusTypes` (verified, 0..48+: None, AllStat, StrStat…, BattlePoint21, MonsterXp23, GatheringXp24, CraftingXp25, class-vs-class AP/DEF, FreeAHTax…). Title→stat-plug VALUES + the king-title category list = server/DB (GetSpesificTitleRankingBonus/getExtrenalTitleBonuses; DT_KingTitleIcons* is icons only) → needs-capture. Stored set = content.specific_title_bonus(rank_type=EPlayerRankingGroups, rank_index) + specific_title_bonus_effect(bonus_type=EExternalBonusTypes, value, is_percent). NPC titles = separate path (MMO_Native_Player.Get/SetNpcTitle).
