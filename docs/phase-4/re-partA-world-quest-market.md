# RE-MASTER-QUEUE Part A — blocks A3, A5, A6, A7 (kismet on zendecoded old build, 2026-12-23)

Static only (kismet BP bytecode on the 2026-12-04/old build; logic largely unchanged in 17.0.0 — caveat where noted). No commit by the fork; parent reviews. K125 respected (field names only, no real player names).

## A3 — monsters/buffs client area mark + UserStatus 4 "BLACK" (S\task-38b-monsters-buffs.md)
- **MultiCastAlanEmiter / MultiCastAlanNiagra**: `not-found` as Blueprint functions. They are NOT on ModularPlayerCharacter (list + instruction grep both empty) → they are native multicast RPCs on MMO_Native_Player → **native → Ghidra** (resolve parameters + pre-hit lead time there). The parameters/"how long before the hit" cannot be read from BP.
- Client area-skill FX that DOES exist in BP (`verified`, ModularPlayerCharacter): `MMOAlanFxOynat` (E199, play area FX) and `SkilFxOynatAlan` (E484, 548 mem — the area/ground skill-FX player), gated by `IsAlanSkill`/`IsAlanSkillOnlyRegion` (E166/E167) and `AlanSkillEvent` (E10). So the ground-mark rendering path is `AlanSkillEvent → SkilFxOynatAlan/MMOAlanFxOynat`; the SERVER-driven multicast that triggers it + its timing is the native MultiCastAlan* pair.
- **UserStatus 4 "BLACK"**: `inferred/native`. No dedicated BP widget shows it (search over UI BPs found only color textures + `materials/DolBlack`). The "BLACK" status is a character **material overlay** (e.g. DolBlack material), applied natively from the UserStatus value — not a Blueprint widget. → confirm the material-set site in Ghidra.

## A5 — quests/professions (A\p5-* reports)
- **FidTxtArray** (`verified`, Blueprints/GameFunctionLibrary E2): a linear "find text in array" — `FidTxtArray(TargetArray: Text[], SFound: String) → (Succes: bool, Index: int)`. Loops the array, `Conv_TextToString` each element, `EqualEqual_StrStr` vs SFound (case-sensitive, exact); on match Succes=true + Index=i; if none Succes=false + Index=-1. Plain membership lookup, no normalization.
- **GetOppositeQuestedSkillBySkillNum**: `not-found` in BP (only `GetQuestNpcLocation` exists in GameFunctionLibrary) → **native → Ghidra** (the opposite-job quested-skill mapping is native/data).
- **NPC dialog type 31 + SkillTransfer**: SkillTransfer UI exists as `UserInterface/KarakterDialogMenu/SaveLoad/SaveSkillSaveSystem` (+ SaveSkillProfil/SaveSkillLoadInfo) — the skill save/load/transfer profile window (ChargeInit*/ChargeTriggerSkill/EventSkillGetSlots). The dialog **type 31** discriminator itself is an NPC-dialog type id handled natively (not a named BP) → **native → Ghidra / capture**.
- **QuestAreaRegion spline**: `not-found` as a BP asset in zendecoded → native quest-region actor → **native → Ghidra**.
- `GetQuestNpcLocation` (GameFunctionLibrary E10, 1120 mem) is the BP that resolves a quest NPC's world location (available if needed for quest-tracker work).

## A6 — hired merchant MercHantProxy (A\p6-t17-report.md "Exact questions" #3) — `verified`
From `AI/MerchantProxy/MercHantProxy` UserConstructionScript + fields:
- **Actor id**: `OflinePlayerID = PlayerID` — the proxy carries the owner's PlayerID as its OflinePlayerID (the hired-merchant actor is keyed to the owner player's id).
- **Name plate**: `OflineShopPlayerName = OwnerPlayerName` — the nameplate text is the owner player's name (set from the owner, shown above the stall).
- **Unit type / nation**: `m_unitType = 4` (offline-merchant unit type), `m_bNation = 0`. Tag `SERVERINIT` added when `IsServerInit`.
- **Health / MaxHp**: not set in MercHantProxy itself → inherited from the parent `BP_NPC_Base_C` hp/MaxHp fields (the proxy is a non-combat stall; hp comes from the NPC base).
- **Which Blueprint calls which PazarType (widget side)**: the proxy opens the stall via the replicated preview path `MultiCastPazarPreview`/`OnRep_PazarPreviewItem → RecvPazarPreview → PazarGuncelle → PazarWidgetUpdate`, and `ServerPazarItemCekmeCallback` pulls items; the window shown is **SellingPazar**. The PazarType 1/2/3 *routing* is native (already decoded by the Ghidra worker: type2/type3 in ServerPazarKurNativeBluprint) — the BP side just forwards the preview to the SellingPazar widget.

## A7 — clan/social leftovers + free nation/race change (A\p6-main-report.md 0.7; official-schema-check §5)
- `answered` (server-side, per the task's own report, not a BP matter): the **nation change** is server logic — `service::apply` locks the characters and counts clan memberships in its own statement; a nation change is **refused while the character has open quests**; a GM's `change_identity` checks no clan membership. Free race/nation change therefore has no client-BP gate to read — the rules are server-side.
- **Clan bank's zone calls**: `answered` already (known parameters) — skipped per directive.
- Remaining "seven" clan/social leftovers are server-side service/socket work (member-window live data via `ClanCommand::Seen/Gone`, muted-player rename-free, address/computer bans deferred to Phase 8) → nothing new is client-BP-sourceable; no BP finding to add.

## Net
A6 fully answered from BP. A5 FidTxtArray answered; the rest of A5 + all of A3's MultiCastAlan + UserStatus-BLACK are native (→ Ghidra). A7 is server-side/answered with no BP surface. The recurring result: world/quest/area/status mechanics live in MMO_Native_Player (native), while the BP layer only holds the FX/UI forwarding — same split the parent found for combat.
