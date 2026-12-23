# Character services — name / nation / race / job change, skill transfer, battle points, premium coupon (T34, static RE 2026-12-21)

All on **`SocialSystemNativeComponet`** except the coupons (on **`PlayerControllerNative`**). Each service is a request→result pair; the **paying item is consumed server-side** (the request carries only the target value, not the item). Param shapes from Ghidra decompiles of the exec-thunks (FFrame readers: `FUN_1416c9f60`=FString, `FUN_14160e4e0`=byte, `FUN_1416870c0`=int32, `FUN_1416877a0`=int64); the request bodies tail-call vtable slots (the `_Implementation`/send).

## Records

| Service | c2s request | s2c result | notes |
|---|---|---|---|
| **Name change** | `Server_CharacterNameChangeRequest(newName: FString)` @0x1455E94A0 | `Client_CharacterNameChangeResult(resultCode: int, newName: FString, int)` @0x1455D2FB0 → `OnCharacterNameChangeResult` | result + the applied name (+ a sub-flag int) |
| **Nation change** | `Server_CharacterNationChangeRequest(newNation: byte)` @0x1455E9580 | `Client_CharacterNationChangeResult` @0x1455D3100 → `OnCharacterNationChangeResult` | |
| **Race change** | `Server_CharacterRaceChangeRequest(newRace: byte)` @0x1455E9600 | `Client_CharacterRaceChangeResult` @0x1455D32A0 → `OnCharacterRaceChangeResult` | |
| **Job change** | `Server_CharacterJobChangeRequest(newJob: byte)` @0x1455E9420 | `Client_CharacterJobChangeResult` @0x1455D2DE0 → `OnCharacterJobChangeResult`; applied via `ClassChangeClinet`/`OnClassChangeClinet` @0x145510510 | a job change implies a class (and sometimes race) remap — see helpers |
| **Skill transfer** | `Server_CharacterSkillTransferRequest(…)` @0x1455E9680 | `Client_CharacterSkillTransferRequestResult` @0x1455D33A0 | moves skill points/tree between sets |
| **Battle points buy** | `Server_BuyBattlePoints(amount: int, cost: int64)` @0x1455E92C0 | `OnClient_BuyBattlePointsStatus` | local apply `BattlePointChangeCPPNewWithLog` @0x14550BAA0 |
| **Premium coupon** | `Server_ExchangePremiumCoupon(int, int)` @0x145566F40 (`PlayerControllerNative`) | (coupon result / inventory grant) | validators `IsPremiumCoupon` @0x145545BA0 |
| **Bingo coupon** | `Server_RegisterBingoNumberCoupon(…)` @0x145567610 (`PlayerControllerNative`) | | validators `IsActiveYearBingoCoupon` @0x145542110, `IsOldYearBingoCoupon` @0x145544EF0 |
| **Clan name change** | `Server_ClanNameChangeRequest(…)` @0x1455E96A0 | `Client_ClanNameChangeResult` @0x1455D3580, `Client_ClanNameChangeInfo` @0x1455D34A0 | clan-scoped (T34-adjacent) |
| **GM variants** | `Server_GmChangeClass` @0x1455EA170, `Server_GmChangeNation` @0x1455EA460, `Server_GmChangeRace` @0x1455EA580 | | GM-only (no paying item / no eligibility gate) |

## Job ↔ class/race mapping (client helpers, `MMOUtility`)
- **`GetClassByJobChange`** @0x1455259D0 — maps a job-change target to the resulting class.
- **`getChangeClassRaceByJob`** @0x14557CDE0 — maps a job to its (class, race) pair.
So a **job change** is the compound service: picking a new job resolves to a new class and possibly a new race; the server applies all three (the `OnClassChangeClinet` push updates the client's class). Nation/race/job each have their own dedicated request too (for the standalone services).

## Result codes
Each `Client_Character*ChangeResult` leads with an **`int resultCode`** (success / specific-failure). Not enum-bound in the shipped thunks (plain int) — the code set is server/DB-defined (e.g. name taken, insufficient item, name invalid, cooldown). The implementer should define a `ECharacterChangeResult`-style set server-side and echo it; the name-change result also echoes the applied `newName`.

## The paying items
The service items (name-change ticket, nation/race/job change scrolls, battle-point packages, premium/bingo coupons) are **consumed server-side** — the c2s request does not pass an item id (name=string, job/nation/race=byte). The server validates the player owns the required service item (or cash), consumes it, applies the change, and answers with the result code. `IsPremiumCoupon`/`Is*BingoCoupon` are the client-side item-category checks that decide which coupon-redeem path the UI uses; the actual redeem is `Server_ExchangePremiumCoupon` / `Server_RegisterBingoNumberCoupon`.

## Server part (for the reimpl)
For each `Server_Character*ChangeRequest`: validate the target (name unique/valid; nation/race/job legal for the character per the job→class/race map), check & consume the paying item (or GM-bypass for the `Server_Gm*` variants), apply the change to the character record, and push the matching `Client_Character*ChangeResult(resultCode, …)`. For a job change also push `OnClassChangeClinet` with the new class. `Server_BuyBattlePoints(amount, cost)`: charge `cost`, grant `amount` battle points, push `OnClient_BuyBattlePointsStatus`. Coupons: validate the code, grant the reward, answer.

## Open / needs a live read or capture
- Exact `resultCode` value sets (server/DB).
- `Server_CharacterSkillTransferRequest` param layout (not decompiled this pass — shares the pattern; read live for the fields).
- `Server_ExchangePremiumCoupon(int, int)` — the two ints are (coupon category/id, value or serial); the coupon-code format is server/DB (the client only pre-validates the item category).
- The paying-item ids per service = the cash-shop/DB table.

## Client evidence of the results (T34, static, 2026-12-22)

Read from the cooked Blueprints `SocialSystemComponent`, `WBP_MasterHLM` and `dialog` (`m` = in-memory script offset of the ubergraph), the build's item data and Ghidra. No capture holds these calls.

**Correction.** The parameters are those of `class-net-field-tables.json`: `Server_BuyBattlePoints(BPIndex: i32, pTarget: object)`, not `(amount, cost: int64)`; `Server_CharacterJobChangeRequest(NewCharacterClass: EPlayerClass)`; `Server_CharacterSkillTransferRequest()` without parameters. `Server_ExchangePremiumCoupon(ItemId, itemslot)`: `dialog.UsePremium` passes its `Item ID` and `Index`.

### Result codes and the client's texts

| Result | Code | Text |
|---|---:|---|
| Name (`m099e0`) | 0 | `Name change process has successful.`, after `SetPlayerName` on the own pawn |
| | 1 | `The username length must be in range 4 - 25 characters!` |
| | 3 | `This username is already using.` |
| | other | `User name change error ({err})` |
| Nation (`m09dfe`) | 0 | `Faction change process has successful`; sets `PlayerClass` and `m_bNation` |
| | 1 | `Your faction is already same.` |
| | 2 | `You need to quit your clan in order to change your faction` |
| | 3 | `You must need Faction change item to change your faction.` |
| | 4 | `You must cancel quests to change your faction.` |
| | 5 | `You need to remove your equipments for faction change.` |
| | other | `Faction change error ({err})` |
| Job (`m0a356`) | 0 | `Job change process has successful`; sets `PlayerClass` |
| | 1 | `You need to remove your equipments for job change.` |
| | 2 | `Select a different one job!` |
| | other | `Job change error ({err})` |
| Race (`m0c268`) | 0 | `Gender change process has successful` |
| | 1 | `You need to remove your equipments for gender change.` |
| | 2 | `You must need Gender change item to change your gender.` |
| | 3 | `Your gender  is already same.` |
| | 4 | `Failed gender change (Invalid Job)` |
| | 5 | `Failed gender change (Incompatible Faction)` |
| | 6 | `Failed gender change (Incompatible Job)` |
| | other | `Gender change error ({err})` |
| Skill transfer (`m100ac`) | 0 | `Skill Transfer process has successful`, after `UpdateSkillBarAndSkillMenuCallback` |
| | other | `Skill Transfer error ({err})` |
| Battle points (`WBP_MasterHLM` `m0272d`) | 0 | hides the box, no text |
| | 1, 2, 4 | `You can't use it now!` |
| | 3 | `You need to have no BP to buy this item.!` |
| | 5 | `You need {needcoins} gold` (`NeedGold`) |

- The nation, job and race successes also call the server RPC `Server_RaceTestCallback(race)` (a phase 8 row).
- The Blueprint never reads `UsedCouponSlot` or `ResultSkillQuestArr`; the native body uses the second one (below). The element of `ResultSkillQuestArr` is an `IntProperty` (the property list of the cooked event), so the wire type is an array of `i32`.
- `OnUpdateClientTicketCount` has an empty Blueprint body.

### Requests

- **Name:** the window sends a name of 3 to 20 characters (`InRange`, `m00985`), the range of the check on `game.character.name`; the text of code 1 says 4 to 25.
- **Nation:** the window sends the other nation (1 to 2, 2 to 1).
- **Race:** the window sends the result of `getChangeClassRaceByJob` (`0x14557CDE0`): choice 1 female, 2 male, 3 `Human_Warrior_Barbar` (Elmorad warriors only); no success when the race is the current one.
- **Battle points:** the three buttons send 100, 250 and 500 with a null target.
- **Job:** the window sends `JobChangeRequest(1..4)`, a Blueprint server RPC. Its body (`m021cc`) calls `GetClassByJobChange(current class, index)` and hands the class to `Server_CharacterJobChangeRequest`.
- **Skill transfer:** sent by the dialog function `JobChange`; see the second pass.

`GetClassByJobChange` (`0x1455259D0`), the class per index (1 warrior, 2 rogue, 3 mage, 4 priest), with the client's irregular rows as they are:

| Current | 1 | 2 | 3 | 4 |
|---|---:|---:|---:|---:|
| 101 to 104 | 101 | 102 | 103 | 104 |
| 105 | 105 | 102 | 103 | 104 |
| 107 | 101 | 107 | 103 | 104 |
| 109 | 105 | 107 | 109 | 111 |
| 111 | 105 | 107 | 111 | 109 |
| 106, 108, 110 | 106 | 108 | 110 | 112 |
| 112 | 106 | 108 | 112 | 110 |
| 201 to 204 | 201 | 202 | 203 | 204 |
| 205, 207, 209, 211 | 205 | 207 | 209 | 211 |
| 206, 208, 210, 212 | 206 | 208 | 210 | 212 |

### Paying items (`dump_ram_ITEMEXT_22.jsonl`)

| Item | Name |
|---|---|
| 810410200 | Character Name Change |
| 810410500 | Faction Change Scroll |
| 810411700 | Gender Change |
| 810410100, 810411600 (tradeable) | Elite Premium, `Duration` 720 |
| 810412500, 810412600 (tradeable) | Royal Premium, `Duration` 720 |

The four premium items are the ones `IsPremiumCoupon` (`0x145545BA0`) accepts. That an item pays for the service of its name is read from the names. No item of a job change was found in the build's item names.

### Not found

The gold price of the battle points; how observers learn a new name, race or class at once (the PlayerState with the name is relevant to its owner only); what sends `ClientUpdatePremiumInfoNotice`.

## Second pass on the battle points and the skill transfer (2026-12-22)

- **Battle point price:** no 100, 250 or 500 battle point price is in the client's data (data tables, cash shop products, string tables). The server sends it with code 5, so it is the server's value. **Decided (K220 (1)):** the official mobile prices, 100,000, 400,000 and 1,000,000 gold, one setting each; only for a character with 0 battle points.
- **`BPIndex`** is the number of battle points itself: the three buttons pass the integer constants 100, 250 and 500 (`WBP_MasterHLM` `m000f8`, `m001f7`, `m01d93`). An earlier note here read it as 0, 1 and 2.
- **Skill transfer is not the skill reset.** An earlier note here read it so. It replaces the list of skills unlocked by skill quests:

| Evidence | Says |
|---|---|
| `Client_CharacterSkillTransferRequestResult` (`0x1455D33A0`, component vtable +0x720 = `0x1456C2F10`) | on code 0 the array is copied over the pawn's field +0x29A0, then the Blueprint event runs |
| SDK `MMO_Native_Player` | +0x29A0 is `SkillQuest`, `TArray<int32>`, stored as `game.character_skill_quest` |
| `GameManeger.updateSkillTransferProc(PlayerID: int, nSkillIdInfos: string) -> int` | the database takes a list of skill ids |
| `LogSkillTransferInfo { bSk: TArray<int32>, aSk: TArray<int32> }` | the server's log keeps two skill lists (before and after, read from the names) |
| `Server_SocialCommand_ResetPoints` | the point reset has a request of its own |
| `MMOUtility.GetOppositeQuestedSkillBySkillNum(SkillNum) -> int` (`0x145530090` → `0x14573AFD0`) | a fixed table that turns an unlocked skill of one nation into the other nation's |

Skill quests per class (`content.skill_quest`): warrior 12, rogue 16, priest 20, mage 22, the same in both nations. So no one-to-one map exists between jobs. An empty list with code 0 would clear the client's unlocked skills. **Decided (K209 (2)):** the character gets the quest skills of its present class and nation that its level is enough for (guessed), built in Phase 5 with the skill quests; the cost is not known. Until then the request is refused with code 1.

## The remaining calls

- **`ClientUpdatePremiumInfoNotice`** (`0x1455126D0`, controller vtable +0x11F8 = `0x145678720`): the client passes the kind, end and list it holds to an event of its social component, so it shows the premium again. What sends it is not known.
- **`Client_UpdateClientTicketCount`** (`0x1455D7220`, component vtable +0x570 = `0x1456C4040`) writes `NativePlayerState.LuckyDrawTicketCount` (+0x3F0): the lucky draw's, phase 7.
- **`Server_ReloadPremiumFromDB`:** the GM page `WBP_RAP_SelfPage` passes the GM's own pawn.
- **`updateUserNationChangeProc(AccountID, NewUserNation)`** takes the account: a faction change moves the whole account, as K163 has it. `updateUserJobChangeProc(PlayerID, NewUserClass, NewUserRace)` sets class and race together.

## The server's side (Phase 4 Task 34)

`crates/ro-game/src/character_service/` (checks, codes, records) and `instance/character_service.rs`; `ro_db::ServiceChange` writes the change in the item transaction that pays. The order of the checks, the codes without a client text and every rule the client does not show are in `docs/phase-3/guessed-values.md`, "Character services".

## CORRECTION 2026-12-22 (T34 impl) — Server_BuyBattlePoints signature + BP price + Skill Transfer
- **`Server_BuyBattlePoints(BPIndex: i32, pTarget: object)`** — NOT `(amount, int64 cost)` as this doc first said. The BP window has **three buttons: 100 / 250 / 500 BP → `BPIndex` 0 / 1 / 2** (the index selects the package; the gold price is server-side). s2c `OnClient_BuyBattlePointsStatus` result codes seen: **code 5 = "You need {needcoins} gold"** (server sends the required gold), **code 3 = "You need to have no BP to buy this item"** (must be at 0 BP to buy a package). Local apply `BattlePointChangeCPPNewWithLog` @0x14550BAA0.
- **BP gold price:** NOT found as a client DataTable/pak row (searched DTs, cash-shop products.json, string tables — only BP *bonus* perks of premiums/wings, e.g. "Battle Point Bonus: 10/20", and "Scroll of Valor +10 BP/1h"; no 100/250/500 **buy** price). Code 5 ("need {needcoins} gold") shows the price is **computed server-side** and sent in the status — i.e. the per-`BPIndex` gold cost is a **server/DB value, not in the client data**. (If a BP-price table exists it is server-side; the client only renders `needcoins` from the code-5 result. The owning `WBP` is `UserInterface/.../BattlePoint`-style window; its button defaults carry only the 100/250/500 *BP amounts*, not gold.)
- **Skill Transfer** (`Server_CharacterSkillTransferRequest`, no params) — **SETTLED by T34 (2026-12-22): it REPLACES the learned quest skills, it is NOT a point reset, and the client DOES use the returned list.** On result **code 0**, `Client_CharacterSkillTransferRequestResult` (`SocialSystemNativeComponet` vtable+0x720 = **0x1456C2F10**) copies the returned **i32 array over `MMO_Native_Player.SkillQuest` (+0x29A0)** — i.e. it overwrites the character's quest-learned skill set with the server's list. `LogSkillTransferInfo` holds **two i32 lists (`bSk` = before, `aSk` = after)** for the log. So the service swaps *which quest skills you have learned* (the server computes the new set and returns it), not a stat/skill-point refund. (My earlier "skill-point reset / result-list-ignored" reading was wrong on both counts — corrected here.)

## LIVE — authoritative char-service RPC param layouts (#2, read_functions, 2026-12-22)
From `read_functions` on SocialSystemNativeComponet (@0x7FE8DDFC9E10):
- **`Server_CharacterSkillTransferRequest()`** — no params (operates on the character's current skill set). Result: **`Client_CharacterSkillTransferRequestResult(iResultCode: int, ResultSkillQuestArr: Array)`** — confirms T34: the client copies `ResultSkillQuestArr` (the returned skill-quest id array) over `MMO_Native_Player.SkillQuest`. It's a REPLACE with the returned list, not a blind reset.
- **`Server_BuyBattlePoints(BPIndex: int, pTarget: MMO_Native_Player*)`** — the UFunction param is a plain `int` named `BPIndex`. Per T34's Blueprint read, the purchase-window buttons send the literal values **100 / 250 / 500** (not ordinals 0/1/2 — my earlier 0/1/2 mapping was an unsupported inference; the BP bytecode shows the amounts). Treat `BPIndex` as the battle-point amount. Result: **`OnClient_BuyBattlePointsStatus(iErrCode: int, iNewBP: int, NeedGold: FString)`** — note `NeedGold` is an **FString** (the gold price is sent as a string, i.e. a large/arbitrary-precision number), err codes 5=need gold / 3=need 0 BP.

## F8 — Battle Point price + BPIndex bytecode (2026-12-22)
**BPIndex literals (bytecode-proven):** `WBP_MasterHLM` (the char-services UI) calls `SocialSystem.Server_BuyBattlePoints(N, None)` from three buttons with **N = 100, 250, 500** (and `pTarget=None` = self). So `BPIndex` is the **battle-point AMOUNT** (100/250/500), not an ordinal 0/1/2 — this confirms the earlier retraction with the actual ubergraph literals (`ExecuteUbergraph_WBP_MasterHLM` @0xf8/0x1f7/0x1d93).

**Price (K208 / F8):** the client does NOT hold the gold price. It sends the amount, and the server returns the cost on the result: `OnClient_BuyBattlePointsStatus(iErrCode, iNewBP, NeedGold:FString)` → the widget's `BuyBPResult(errCode, newBP, needGold)` → `stringToMoney(needGold)` + `Format("You need {needcoins} gold")`. No battle-point price table exists in the client data/string-tables/quests (searched `docs/data`, `catalog`, item tables; Battle Point is only the pseudo-item 900002000, `countable=2`). **So the price is server-authoritative; the gold cost of 100/250/500 BP can only be obtained from a capture of `OnClient_BuyBattlePointsStatus` (code 5 = need gold) — close F8 as "needs a capture"; the mechanism + amounts are proven.**
