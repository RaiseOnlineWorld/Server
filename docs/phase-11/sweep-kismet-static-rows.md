# Offline-kismet sweep of the BP/reflection-only static rows (2026-12-31)

Follow-up to `re-static-after-ghidra-recheck.md`. The Ghidra full analysis confirmed the
rows below have **no native body** — their logic is Blueprint Kismet bytecode. This pass takes
them as far as the offline CUE4Parse kismet route allows.

- **Tool**: `C:\riseonlinepoc\tools\cue4parse-export` — `kismet`/`export` modes (ReadScriptData=true).
  `EGame.GAME_UE5_8`, usmap `RiseOnline-Win64-Shipping-Ingame_1701.usmap`, client paks at
  `…/RiseOnlineUE5/Game/RiseOnline/Content/Paks`. No ue5cedumper / x64dbg used.
- **Method**: dump Kismet per asset, flatten each UFunction's EX_* AST to a linear token stream
  (string/name/int/byte consts, `EX_FinalFunction`/`EX_VirtualFunction` targets, property reads,
  `EX_SwitchValue`), then read the Set/Get-field keys and the called functions per the brief.
- **Note on "merged HUD" widgets**: `WebShopWidget_C`, `NationWD_C`, `Nation_ChangingWD_C`,
  `ClanWareHouse_C`, `WBP_RowaPanel_C` all expose the *same* ~1000-function set — they derive from
  one common HUD parent, so an identical inherited function list appears on each. The
  feature-specific logic is the handful of uniquely-named functions + the per-widget ubergraph.
- SDK header: `C:\riseonlinepoc\docs\RiseOnline-Win64-Shipping_SDK-Ingame_17.h`.

## Verdict summary

| Row | Verdict | One line |
|---|---|---|
| **P11-016** | **RESOLVED (field→event bound) + enum question answered** | 0x81 fields are the raw `ByteProperty` params of `ModularPlayerCharacter_C::OnExecuteMagicTrigger`/`OnClearMagicTrigger`; they are **not** `EMagicTriggerExecutionTypes` in the client (small display-category bytes). Exact server numeric meaning still needs the native 0x81 handler. |
| **P11-012** | **RESOLVED** | `PazarBackupDb` (native `TArray<InventorySlotInfo>` @0xC50) is **read** by `MMOPlayerController_C::LoadPlayerData` and handed to `ModularPlayerCharacter_C::RecoverPazarItem`. No BP writes it (native login fill). Holds the player's stall (Pazar) items to recover. |
| **P11-020** | **RESOLVED** | ROWA = the "AutomaticAttack" auto-hunt assistant. The start path has **no** client area/zone/volume/radius check; it loads saved settings and calls native `CharacterHelperSystem::StartHelper`. The Death-Valley refusal is **left to the server**, returned via `CharacterHelperComponent_C::OnStartHelper(ErrorMessage)`. |
| **P11-106** | **NEEDS-LIVE (refined)** | `Client_CharacterNationChangeResult` has **no BP body** (native-delivered RPC) and there is **no client self-exit primitive** (`ReturnToMainMenu`/`QuitGame`/`OpenLevel`/`ClientTravel`) anywhere in the faction-change BPs → the client does **not** navigate to login by itself; it waits for the server/native to drive the transition. Exact trigger still needs a capture. |
| **P11-108** | **RESOLVED (client contract)** | The client reads socket.io `warehouse_slot`, `FTrunc`s it, and uses it **directly as the total** slot count (no `+6` base add). So the server must send the final total in `warehouse_slot`; the base-vs-increment arithmetic of the "Item slot +N" building effect is server-side (no clan-building table in client paks). |
| **P11-114** | **RESOLVED** | Showroom shop is a VaRest **GET** to `<WebShopBase>/api.php?session_key=<MySessionKey>&user_id=<MyUserId>&do=<action>`. Ordered id is the **product `id`** (`results[].id` → `ShopProdIds` → `BuyProd`), never `item_id`/`item_id_1`. `type`/`message`/`balance` are all strings. Base URL is config-driven, not hardcoded. |

---

## P11-016 — s2c 0x81 `trigger_clear_type` / `trigger_exec_type` vs `EMagicTriggerExecutionTypes`

**Field→event binding RESOLVED. Enum association: answered (it is NOT that enum in the client); exact server value meaning needs the native 0x81 handler (P11-015).**

The 0x81 records map one-to-one to three BP events on
`ModularPlayerCharacter_C` (asset `…/MMO/Blueprints/ModularPlayerCharacter.uasset`):

| 0x81 record | BP event | Parameters (from Kismet param flags) |
|---|---|---|
| `magic_trigger_execute` | `OnExecuteMagicTrigger` | `TriggerExecType: **ByteProperty (Enum=null)**`, `BaseTriggerNum: Int`, `TargetName: Str` |
| `magic_trigger_clear` | `OnClearMagicTrigger` | `TriggerClearType: **ByteProperty (Enum=null)**`, `WhoIsCalled: Str`, `CallerSkillID: Int` |
| (charge update) | `OnUpdateMagicTrigger` | `TriggerBaseNum: Int`, `TriggerChargeStatus: Int` |

Key findings:

1. **Both type fields are plain bytes, not the enum.** `TriggerExecType` and `TriggerClearType`
   are `ByteProperty` with `Enum=null` in the Blueprint metadata — i.e. the client does **not**
   type them as `TEnumAsByte<EMagicTriggerExecutionTypes>`.
2. **`EMagicTriggerExecutionTypes` is referenced by ZERO Blueprints.** Across every asset dumped
   (ModularPlayerCharacter, MMOPlayerController, the magic-trigger GM editor, ChargeSkill, all HUD
   widgets) the enum name never appears in bytecode. Only `EMagicTriggerBaseType` is used by BP
   (it types `MAGIC_CHARGEINFO.BaseType`). So `EMagicTriggerExecutionTypes` is a **native/server-only
   UEnum** — the Ghidra recovery of its 18 values stands, but the client never sees it as that type.
3. **The config layer is not the enum either.** The `MAGIC_TRIGGER` DataTable row
   (`struct MAGIC_TRIGGER`, SDK header) stores `ExecuteType`, `ChargeType`, `BaseType` all as
   `int32`. Observed distinct values in the extracted table (`data/database/sqlite-tables-game/MAGIC_TRIGGER.jsonl`,
   24 rows): `ExecuteType ∈ {100,1,2,4}`, `ChargeType ∈ {1,2,4}`, `BaseType ∈ {1,2,4}` — these do
   not span the enum's 0..17.
4. **The client treats the bytes as a small display-category selector.** In
   `ExecuteUbergraph_ModularPlayerCharacter` the two params are copied to temp bytes and fed to
   `ChargeSkill_C` (`…/UserInterface/ChargeSkill/ChargeSkill.uasset`) via:
   - CLEAR: `EX_SwitchValue (n=4)` on `TriggerClearType`, cases **0,1,2,3** → a localized TEXT.
   - EXEC: `EX_SwitchValue (n=3)` on `TriggerExecType`, cases **0,1,2** → a localized TEXT (+ a
     parallel 3-way switch on a second byte picking a color struct).
   These pick the on-screen "magic trigger fired / cleared" notification text+color; the client
   never decodes all 18 enum values.

**Conclusion:** `trigger_clear_type` carries a 0..3 byte and `trigger_exec_type` a 0..2 byte, used
purely to choose a notification string/color. They are **not** the `EMagicTriggerExecutionTypes`
enum as the client sees them. Whether the *server* derives these small category bytes from the
18-value `EMagicTriggerExecutionTypes` (and the exact numeric mapping) is set by the native 0x81
handler, which is runtime-built (P11-015) → that last step still needs the runtime handler or a
recording.

Assets/functions cited: `ModularPlayerCharacter_C::OnExecuteMagicTrigger`,
`OnClearMagicTrigger`, `OnUpdateMagicTrigger`, `ExecuteUbergraph_ModularPlayerCharacter`;
`ChargeSkill_C`; DataTable `struct MAGIC_TRIGGER`.

---

## P11-012 — `PlayerControllerNative.PazarBackupDb` (+0xC50) fill source

**RESOLVED.**

- SDK header: `TArray<struct InventorySlotInfo> PazarBackupDb; // 0x0C50` on `PlayerControllerNative`.
- `InventorySlotInfo` = `{ItemNum, Amount, SlotNumber, Duration, RemainingRentalTime, ExpirationTime,
  Ruin (ItemRuinSlot upgrades), SerialNum, bFlag}` — a normal item-slot record (Size 0x68).
- The **only** Blueprint that references `PazarBackupDb` is
  `MMOPlayerController_C::LoadPlayerData` (asset `…/MMO/Blueprints/MMOPlayerController.uasset`).
  It **reads** the field (an `EX_InstanceVariable` FFieldPath `["PazarBackupDb"]` whose
  `ResolvedOwner` is `Class'PlayerControllerNative' /Script/RiseOnline`) and passes it as the
  `PazarsItems` parameter into `ModularPlayerCharacter_C::RecoverPazarItem(PazarsItems)`.
- **No Blueprint writes it** (grep over the controller/pawn BPs: the only write-side for the item
  caches is `BagsListDb` via the 0x31 sync; `PazarBackupDb` is never a SetField target). It is
  therefore filled **natively** during the login/character-load path — the same native fill as
  `InventoryListDb`/`BankaInventoryListDb`, not the 0x31 market sync and not any market table.

**What it holds:** the array of item-slot records that were sitting on the player's personal-market
(Pazar) stall, carried in the login payload so the client can hand them back to the player via
`ModularPlayerCharacter_C::RecoverPazarItem`. It maps to **no market DataTable** — confirming the
row's premise. (The exact native login packet that populates +0xC50 is outside kismet; the BP
reader + semantics are settled.)

---

## P11-020 — Death Valley centre: does the ROW Assistant start check an area before sending?

**RESOLVED: no client-side area/zone gate; refusal is server-side.**

The "ROW Assistant" (ROWA) is the **AutomaticAttack / auto-hunt** feature (confirmed by
`VFX/FXs/Other/ROWA/NS_ROWAssistant`, `…/UserInterface/AutomaticAttack/ROWA/*`,
`WBP_RowaPanel`, `WBP_RowaSummaryRow`). The engine component is
`…/MMO/AdvancedHelperSystem/CharacterHelperComponent.uasset` (`CharacterHelperComponent_C`).

Start path (Kismet):
1. `WBP_RowaPanel_C :: BndEvt__WBP_RowaPanel_BtnStart_…OnButtonClickedEvent` → panel ubergraph.
2. `CharacterHelperComponent_C :: StartHelperBP(NewStart)` → `ExecuteUbergraph_CharacterHelperComponent`,
   which: formats a save-slot string ("…Helper" / `GameModeSave5`), `LoadGameFromSlot` (the saved
   ROWA config), a single branch, then `CharacterHelperSystem::SetHelperSetting(...)` and the native
   **`CharacterHelperSystem::StartHelper`** (a BlueprintFunctionLibrary call).

What is **absent**: the entire ROWA dump (panel ubergraph = 416 stmts, component ubergraph = 95
stmts, plus every helper function) contains **no** zone/area/region/volume/radius/level/
`GetDistanceTo`/overlap test before the start. The only spatial call is `K2_GetActorLocation` of the
current target (used by the auto-attack targeting, not a start gate). The `AllZoneArray`/`MapRegion`
fields that appear belong to unrelated merged-HUD functions (`RegionMapTextShowPopupWidget`,
`SekkingPartyUpdatePartySeekerList`), not the ROWA path.

Refusal is delivered by the server: `CharacterHelperComponent_C :: OnStartHelper(IsNewStart: bool,
**ErrorMessage: Str**, Mode, Detay)` carries a server error string and fans out to the UI via the
`OnStartHelperUI__DelegateSignature` multicast. So the Death-Valley-centre restriction is enforced
server-side and surfaced through `ErrorMessage`; the client does not pre-check.

Residual: a client pre-check could in principle live inside the native
`CharacterHelperSystem::StartHelper` (native BlueprintFunctionLibrary, not kismet) — but at the
Blueprint layer the start is unconditional and the refusal is the server's.

---

## P11-106 — Faction change: client self-exit to login, or wait for server close?

**NEEDS-LIVE, with a BP-grounded refinement toward "waits for server".**

- The faction-change UI is `Nation_ChangingWD_C` (`…/UserInterface/ClanNation/Nation_ChangingWD.uasset`),
  init `NationChangingInitialize`; `NationWD_C` is the nation panel.
- `Client_CharacterNationChangeResult` has **no Blueprint body** — it is not defined in
  `MMOPlayerController.uasset`, `ModularPlayerCharacter.uasset`, `NationWD`, or `Nation_ChangingWD`
  (grep over all dumps: only `ModularPlayerCharacter_C::NationChangeTest`, a debug stub, mentions
  "NationChange"). Consistent with Ghidra: it is a reflection-only FName / native-delivered client RPC.
- **No client self-exit exists in the faction-change BPs.** A scan of the Nation dumps for
  `ReturnToMainMenu` / `QuitGame` / `OpenLevel` / `ClientTravel` / `RestartGame` returns **nothing**.
  So the client does **not** navigate itself to the login screen after the result.

Therefore the post-result transition is driven by the server/native side (connection close or a
native handler), not by Blueprint. Our current "end the session 5 s after result" is a reasonable
server-driven stand-in, but the real trigger (and whether code 0 waits for a server close vs. an
immediate native travel) can only be nailed from a live capture of a real faction change — verdict
stays NEEDS-LIVE.

---

## P11-108 — Clan warehouse: "Item slot +N" vs a base of 6

**RESOLVED at the client contract level.**

- There is **no clan-building DataTable in the client paks** (the game sqlite set has no
  BUILD/CLAN/WAREHOUSE table) → the "Item slot +N" effect value is server config.
- The warehouse grid is sized from a **single server field**. In
  `ClanWareHouse_C :: ExecuteUbergraph_ClanWareHouse` the client reads the socket.io JSON key
  **`warehouse_slot`** via `SIOJsonObject:GetNumberField`, `FTrunc`s it to int, and feeds that
  value directly into the `RewardItemSlots` grid count. There is **no `Add_IntInt` with a base of 6**
  anywhere near it; the truncated `warehouse_slot` is used as the absolute total.
- The building-info popup (`BluidingInfoWindow_C::ClanWareHouseInitialize`) separately renders
  building buffs from `results[].buffs[].{value,percent}` (display only).

**Answer:** the client expects `warehouse_slot` to be the **final total** number of item slots — it
does not add the building effect onto a client base of 6. So the server must sum any
"Item slot +N" effects (plus whatever base) into `warehouse_slot` before sending. Whether the raw
building-effect *value* is itself an increment on 6 or an absolute is a server/DataTable decision
that is not present in the client paks; the client-side contract ("send the total") is settled, and
"ours reads them as the total" matches it.

---

## P11-114 — Showroom web-shop (WBP_WingPreview): URL, auth, method, ordered id, field types

**RESOLVED** (`…/MMO/Blueprints/UserInterface/WingPreview/WBP_WingPreview.uasset`, `WBP_WingPreview_C`).
Transport is **VaRest** (`VaRestSubsystem::CallURL`), not the game socket.

### URL / auth (`ShopUrl(Action)`)
Assembles, in order:
```
<base>/api.php?session_key=<MySessionKey>&user_id=<MyUserId>&do=<Action>
```
- `<base>` = `MMOUtility::GetURLToBrowserByType(4)` — index **4 = `ELaunchBrowserURLType::URLWebShop`**
  (matches the Ghidra recheck's `URLWebShop` finding); overridable by the `ShopBaseOverride` field.
  A trailing `/` is ensured via `EndsWith("/")`. The base is **config-driven** (read from the
  `MMOInstance` game instance), not a hardcoded literal — consistent with the recheck's "zero native
  URL literals".
- **Session proof** = two query params: `session_key=<MySessionKey>` and `user_id=<MyUserId>`, both
  read from the `MMOInstance`.
- **The key before `order&id=`** is `do=` → the action string is appended after `&do=`.

### Requests (all via `VaRestSubsystem::CallURL(Url, Verb=0, ContentType=0, delegate)`)
`Verb=0` = **GET**, `ContentType=0` = x-www-form-urlencoded-in-URL → everything is in the query
string, no body.

| BP function | `Action` string |
|---|---|
| `ShopFetchInfo` | `info` |
| `ShopFetchPage` | `products&limit=200&page=<ShopPage>` (`&category_id=<ShopFetchCat>` appended when `>0`) |
| `BuyConfirm` | `order&id=<BuyProd>&quantity=1` |

### Ordered id (`id` vs `item_id`/`item_id_1`)
`OnShopProducts` parses `type`=="success" then `results[]`, filling arrays from these keys:
`item_id → ShopItemIds`, `item_id_1 → ShopItemIds2`, **`id → ShopProdIds`**, `formatted_price →
ShopPrices`, `price_type → ShopPriceTypes`, `category_id → ShopCats`, `stock → ShopStocks`
(plus top-level `page_count`). `RefreshBuy` sets `BuyProd = Array_Get(ShopProdIds, sel)`, and
`BuyConfirm` orders `do=order&id=<BuyProd>`. **So the ordered id is the product `id`
(`results[].id`), never `item_id`/`item_id_1`.** The HP-vs-defence choice is a different product
row (its own `id`); `item_id`/`item_id_1` are only used for the preview item-table icon.

### `OnShopOrder` response types
- `type` — **String**; success is `type == "success"` (anything else = failure; message from `message`).
- `message` — **String** (shown as the dialog body; on transport failure the client synthesizes
  "The store did not answer (HTTP <code>)." from `GetResponseCode`).
- `balance` — read as a **String** (via the `JStr` helper), then formatted by `FmtCash` and shown as
  "Rise Cash: <balance>".

All of P11-114's open items (shop URL, the `do=` key, GET + query-string session auth, ordered
`id` = product `id`, string types of `success`/`balance`) are now resolved from kismet.

---

## Files (scratch, not committed)
Kismet dumps + the flatteners used for this pass live under the session scratchpad
(`k_webshop.jsonl`, `k_mmopc.jsonl`, `k_modpc.jsonl`, `k_magictrig.jsonl`, `k_clanwh.jsonl`,
`k_nation.jsonl`, `k_rowa.jsonl`, `k_chargeskill.jsonl`; `kparse.py`, `uslice.py`). Regenerate with
`cue4parse-export kismet '<regex>' <out.jsonl>` under the env in the brief.
