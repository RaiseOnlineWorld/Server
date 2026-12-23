# T14 — Premium

Live read (dumper pid 36176, in-world, local-only, read-only) + static. No PII, no PAK key.

## Q14-1 — `PREMIUM_MAININFO` layout + the login carrier
`PREMIUM_MAININFO` (`/Script/RiseOnline/PREMIUM_MAININFO`, 16 B) via live `read_class`:
| field | offset | type | meaning |
|---|---|---|---|
| `Type` | 0 | u8 | `EPremiumType` {0 None,1 Elite,2 Royal,3 Farm,4 XP,5 Battle,6 Craft} |
| `ActiveServer` | 1 | u8 | which server this premium is active on |
| `ExpirationDate` | 8 | `FDateTime` (8 B) | when it expires |

`PremiumInfoAll` = `TArray<PREMIUM_MAININFO>` (one entry per owned premium). It is carried by **`Client_SwitchPremiumResult`** (`ResultCode:ESwitchPremiumResultCode, PremiumType:u8, PremiumTime:i32, PremiumInfoAll:TArray<PREMIUM_MAININFO>`, @func 0x7FE8DE51F338) and **`Client_PremiumStateChange`**; the **login** premium state rides the 0x31 player-info block (the premium fields there) plus a `PremiumStateChange`/`SwitchPremiumResult` on login. `PREMIUM_INFOEX` (the extended record) members Type/PremiumType/PremiumTag/bIsActive/IPAddress are the admin/ex view — layout flagged for a follow-up read_class if needed.

## Q14-2 — premium modifiers per `EPremiumType`
The per-type modifiers (experience, drop, sell price, repair discount, clan premium) are **not in a UDataTable** — the upgrade/premium data is **SQLite-backed** (the client uses `SqlLiteBlueprintFunctionLibrary`). The premium multipliers are read through the premium-check path (`FUN_14568c440` gates premium; the `g_PREMIUM_ITEM_TSet` table @ the premium-item set holds per-premium-type flags/values, indexed by the player's premium type `player+0x106e`). **To import the exact per-type modifier values, read the client SQLite premium table / `g_PREMIUM_ITEM_TSet` rows** (live `read_memory` over that set, or the extracted SQLite DB). Flagged for the data read — the structure (per-type row with the free-reset flags at [0xD]/[0xE], seen in the reset-cost functions) is confirmed; the modifier columns need the row dump.

## Second pass (2026-12-19, Phase 4 Task 14)

Static reads in the client image and the two premium widgets' Blueprint bytecode. They answer P4-RE-19 and P4-RE-20 but for the points under "Still open".

### State and its end

- **`HasActivePremium` `0x14568C440`.** False when `m_bPremiumType` (+0x106E) is 0. An active premium with `m_iPremiumTime` (+0x1070) `<= now` (Unix seconds) gives its place to the first `PremiumInfoAll` entry whose `ActiveServer` is 0 or this server's number (`0x14BEEB514`, compiled 1) and whose `ExpirationDate` lies in the future; without one, both fields become 0. Ended entries stay in the array.
- **`PremiumTime` is Unix seconds (UTC), the end, not a remainder.** The body fills it with `(ExpirationDate − 1970-01-01) / 10,000,000`; the Blueprints pass it to `GetUTCFromUnixTimeStamp`.
- **`0x1457C55D0` is the server's push.** On every change it copies the kind, the time and the list to the controller (+0xBA8, +0xBAC, +0xBB0) and calls `Client_PremiumStateChange` (`0x1455C0010`) with them and `PremiumInfoEx` (+0x1088).
- **Login.** `PremiumWidgetCheck` of the pawn reads the controller's values (`GetPlayerPremium`), which s2c 0x31 filled. A login needs no premium RPC.

### The switch

- **`PremiumIndex` is the position in `PremiumInfoAll`**, from 0: `WBP_PremiumInfo.CreateSubPremiumButtons` gives each button its array index, and `WBP_PremiumButton` sends it to `Server_SwitchPremiumType` on a click.
- **`Server_SwitchPremiumType`'s body is stripped** (vtable +0x11F0 = `0x1412B41B0`). The order of its checks and the length of its cooldown are not in the client.
- **`Client_SwitchPremiumResult` `0x145678AA0` ignores the code.** It stores `PremiumType` and the list on the controller and the kind on the pawn for every `ResultCode`, so a refusal must carry the state as it is. It copies the controller's **old** `iPremiumTime` to the pawn, so `Client_PremiumStateChange` has to follow a done switch.
- The texts of the codes (`OnSwitchPremiumResult`): 1 "Invalid Premium. Please contact with support.", 2 "This premium is cannot be used on this server.", 3 "Premium has expired.", 4 "Please wait for a while and try again.", 5 "You've already selected this premium", 6 "You cannot switch your premium now."
- `Client_PremiumStateChange` with kind 0 shows "Your premium is expired.", else "{premiumname} is applied until {premiumtime}".

### `PREMIUM_INFOEX`

`bIsActive` shows the extra button, `Type` and `ExpirationDate` fill it, `PremiumTag` is its label. The client's own default is inactive with the label "PREMIUM CAFE". `IPAddress` and `PremiumType` are read by no Blueprint.

### Where the modifiers apply

| Value | Body | Arithmetic |
|---|---|---|
| Gold | `0x1457CAC60`, called by the box pick-up `0x1455CCC30` | `gold + percent × gold / 100`, then the other bonuses, each a truncated percent of the base: the worn gear's `m_bItemNoahGainAmount` (`+0x14B7`, which rune 18 of `0x1457BD490` and the set rows fill; applied since Phase 4 Task 14), the server event, the buffs (`+0x1560`), the clan (`+0x1E3C`) and a flat external bonus of type 22 (not built here); the sum is checked against 2,100,000,000 |
| NPC sale | `0x1457CA9B0` | `p = BuyPrice / 5`, `p + percent × p / 100` |
| Repair | `0x1457CA7F0`, called by `ItemRepair` (`0x14579BCF0`) | `c − (percent + clan discount) × c / 100`: the percent is **taken off**. `GetNeedRepairGold` does the same; only the window text `GetShopGold` multiplies. This closes G-P3-61 |
| Gate | `getGateCostFinal` `0x14557F040` | `v − (percent + clan discount) × v / 100`, held to 0 … 100,000; the server does the same (`teleport::gate::GATE_COST_MAXIMUM`) |
| Weight | the recalc, `0x1457C17AF` | `w + percent × w / 100`, before `m_sMaxWeightBonus` (+0x130C) is added |
| Free resets | `0x1457CAE90`, `0x1457CAA90` | the flag of the active premium, or of **any** entry of the list, ended ones too; the server does the same until the next entry: a login, a zone change or a channel change (decided, K189; the client rebuilds its list from 0x31 at each) |
| Crafting cost | `0x1457CA2C0` | `c − percent × c / 100`, the clan discount and the title bonus taken off the same base |
| Crafting cooldown | `0x1457C9F30` | `t − percent × t / 100` |
| Gathering wait | `0x1457CB380` | seconds between two professions; 120 without a premium |
| Experience of a kill, battle points | stripped | — |

`GetPremiumProperty` `0x14578CD20` returns 0 without an active premium, but for the three gathering waits, which it reads from the row of kind 0.

### Still open

- The order of the switch's checks and its cooldown (a capture of two quick switches).
- What a "Complete" purchase adds to the list (a capture with one).
- `PREMIUM_INFOEX.IPAddress` and `PremiumType`; who sends `ClientUpdatePremiumInfoNotice`; the web shop and coupon calls (P4-RE-21).

### A5 — LIVE READ (2026-12-21, local server, read-only)

Read off the live pawn (`ModularPlayerCharacter_C`, the test character holds Complete Premium). The static offsets are **confirmed exactly**:

| Field | Offset | Live value | Note |
|---|---|---|---|
| `m_bPremiumType` | +0x106E (4206) | **3** | the active kind |
| `m_iPremiumTime` | +0x1070 (4208) | 1800370806 | Unix seconds (UTC) end-stamp |
| `PremiumInfoAll` | +0x1078 (4216) | **3 entries** | see below |
| `PremiumInfoEx` | +0x1088 (4232) | `bIsActive=false, Type=0` | the "PREMIUM CAFE" extra button is OFF |
| `DropPremiumLimit` | +0xFA8 (4008) | count 0 | empty |
| `m_iLoyaltyPremiumBonus` | +0x118C (4652) | 0 | |
| `m_bPremiumMerchant` | +0x1564 (5476) | false | |

**What "Complete Premium" adds to the list — ANSWERED** (closes the second "Still open" item): `PremiumInfoAll` (array of `PREMIUM_MAININFO{ byte Type@0, byte ActiveServer@1, DateTime ExpirationDate@8 }`, 16 B stride) holds **three entries at once — Type 3, Type 4, Type 5 — all with the same `ExpirationDate` and `ActiveServer=0`.** So "Complete" is not one premium kind; it is kinds 3/4/5 granted together as three parallel list entries, and `m_bPremiumType` names which one is currently active (3). `GetPremiumProperty` / the free-reset flags that read "any entry of the list" therefore see all three.

**Auction listing limit (G-P4-51) — RESOLVED (static, 2026-12-21).** The auction-house listing cap is **per premium kind**, enforced server-side and surfaced to the client as `EAuctionHouseErrorCode` values: **`Prem_Max_Items_Count_FARM` / `_ROYAL` / `_BATTLE` / `_XP` / `_CRAFT` / `_ELITE`** (+ `_Unknown`), i.e. a distinct "max items you may list" per premium type, plus `Account_Based_Protection`. The limit value is the field **`AuctionHouseUsageLimit`** (server/premium-DB-backed, not a pawn property — the auction house is the `SocketIOClient_auction` service, so the count check and these error codes live server-side; the client only renders the returned error). So under **Complete Premium** (kinds 3/4/5 active together), the player is governed by the per-type `Prem_Max_Items_Count_*` for whichever premium kind applies — the **numeric** caps are premium-table data (server), not in the client image. Related premium market properties also seen: `MarketDiscountBonusValue` / `MarketDiscountBonusPercent`. The web-shop/coupon calls are in B9 above.

## B9 (G-P4-52) — the web shop calls (for our own web shop), 2026-12-21
Static kismet of `UserInterface/WebShop/WebShopWidget` + `MMOPlayerController`.

**The shop the client opens (embedded browser `ShopWebInterface`):** the base URL is `GetURLToBrowserByType(4)` (a client-config URL for type 4 = the item/web shop; empty → it shows *"WebShop error: shop URL is empty"*). The page the client loads is formatted as:

> `{weburl}?session_key={sessionKey}&user_id={userID}`

i.e. the web shop is authenticated by **two query params, `session_key` and `user_id`** appended to the configured base URL. (Values are per-session/account — not recorded here.) `WebShopWidget` tracks `LastShopUrl` and re-parses the URL on `OnUrlChangedEvent` / `OnBeforePopupEvent` (it splits on `?` to inspect the path).

**c2s (both on `PlayerControllerNative`):**
- **`ServerSendWebShop(int, string, string)`** (ubergraph m0x109e) — an int code + two strings (pulled from JSON via `GetStringField`): the purchase/confirm call the embedded page triggers back to the game server.
- **`ServerPremiumReloadShop(int, string, string, int)`** (ubergraph m0x1588) — int + two strings + int: the premium-shop reload/confirm call.

**s2c:** **`OnClinetSendWebShop(WebShop: string)`** (`MMOPlayerController`, handler `OnClinetSendWebShop`) — the server pushes a `WebShop` string the controller concatenates/consumes (opens/updates `WebShopWidget_C`). A related `TicketSystemGame_C` window is opened from a Clan socket.io generic event.

**Premium info carrier:** `PremiumInfoEx` is set on the pawn from `PremiumInfoExDB` in `LoadPlayerDataClient` (the login/0x31 path, already documented above) — no separate premium RPC at login.

**Not found in the client BPs (native / data — next pass):**
- **`ClientUpdatePremiumInfoNotice`** — not present by name in `MMOPlayerController` / `WBP_PremiumInfo`; likely a native s2c (Ghidra) or a notice string pushed via the premium state path (`Client_PremiumStateChange`, documented above). Flag for a native read.
- **The four premium coupon items (kind, hours)** — no coupon item ids appear in the premium widgets' bytecode; these are item-table/server data (coupon → grants N hours of a premium kind). Would come from `SET_ITEM`/the premium table rows, not kismet. Flag for the data read.

**Server rule (for our web shop):** serve a shop page at the configured `GetURLToBrowserByType(4)` URL that accepts `?session_key=&user_id=`, validate that session against the account, and accept `ServerSendWebShop(code, s1, s2)` / `ServerPremiumReloadShop(code, s1, s2, n)` from the page→client→server, answering with `ClinetSendWebShop(WebShop)` to refresh the in-game window.

### B9 deep pass — the URL source, the browser↔game bridge, and the exact field→RPC mapping (2026-12-21, live + Ghidra + kismet)

**Where the client takes the URL from — the binary, not config/login/DT/server (Ghidra).** `MMOUtility.GetURLToBrowserByType(type)` @`0x14553A910` is an exec-thunk → `FUN_1454f8300(out, type)`, a `switch(type)` of **hard-coded string literals compiled into the client image**. There is no config file, login answer, DataTable or server push — the URLs ship in the EXE:
- **type 4 (the item/web shop): `https://shop.riseonlineworld.com/`**, or **`http://mobile-shop.riseonlineworld.com/`** when the mobile flag `DAT_14c48dfd8 != 0`. (host + path only; the client then appends `?session_key=&user_id=` — session values, not recorded.)
- types 1/2/3/5/6 = forum event pages, 7–16 = `https://www.riseonlineworld.com/`, default = empty (→ the "shop URL is empty" error).

So for our own shop, either repoint `shop.riseonlineworld.com` (DNS/hosts) or patch that string; the client will not read a URL from anywhere else.

**Live (read-only, game 34732, shop open on screen):** `WebShopWidget_C` is instantiated (`0x7FF03E6B4660`) and loading the type-4 base; the live loaded URL carries `?session_key=…&user_id=…` (session values — deliberately not read/recorded).

**The browser↔game bridge (kismet, `Blueprints/UserInterface/WebShop/WebShopWidget`).** The embedded browser is the `ShopWebInterface` component (CEF + VaRest). It drives the widget through **three bound delegates**, not URL-scraping:
- **`OnInterfaceEvent(Name, Data)`** — the **JS→native message bridge** (the page posts a message). The widget routes on **`Name`** and decodes **`Data`** as a VaRest JSON object (`ConstructVaRestJsonObject`→`DecodeJson`):
  - `Name != premiumReload` (the **buy/charge** path): reads `GetStringField('ID')`, `GetStringField('HASH')`, `GetStringField('SECRET')` (and an `insert_id` field used only for a debug `PrintString`), then `ID→int` and calls **`PlayerControllerNative.ServerSendWebShop(ID:int, HASH:string, SECRET:string)`**. JSON fail → "WebShop error: …".
  - `Name == premiumReload` (the **premium/animal reload** path): reads `ID`, `HASH`, `SECRET`, **`animal_id`**, converts `ID` and `animal_id` to int, and calls **`PlayerControllerNative.ServerPremiumReloadShop(ID:int, HASH:string, SECRET:string, animal_id:int)`**. JSON fail → "WebShop error: premiumReload json failed". *(The 4th int being `animal_id` ties the web shop to mounts/pets — matches T13: a web-bought animal arrives server-side.)*
- **`OnBeforePopupEvent(URL, Frame)`** and **`OnUrlChangedEvent(URL)`** — URL tracking/popup suppression (the widget keeps `LastShopUrl`); the **actual purchase signalling is the `OnInterfaceEvent` JSON message, not the URL** (this corrects B9's earlier "re-parses the URL on change" guess — URL change is only navigation bookkeeping).
- **`ShopWebInterface.LoadURL(url)`** — how the widget navigates the browser (to the `{weburl}?session_key=&user_id=` string, or a direct URL).

**So the exact meaning (answers the peer):**
- `ServerSendWebShop(int ID, string HASH, string SECRET)` = a shop purchase/delivery the **page** hands back: `ID` = the transaction/insert id, `HASH`/`SECRET` = the page's auth tokens. Not a fixed enum of "codes" — the int is the page's transaction id; the *selector* is the bridge `Name` (`premiumReload` vs the default buy).
- `ServerPremiumReloadShop(int ID, string HASH, string SECRET, int animal_id)` = the premium/animal-reload variant, same auth tokens + an `animal_id`.
- `OnClinetSendWebShop(WebShop: string)` (s2c) = the server's answer the controller feeds back into `WebShopWidget_C` to refresh the window (per B9 above).
- Error strings the server/page must avoid tripping: "WebShop error: shop URL is empty", "WebShop error: widget not rendered", "WebShop error: premiumReload json failed".

## F7 — the four premium coupons (kind/duration) + ClientUpdatePremiumInfoNotice trigger (2026-12-22)
**Functions (native map):** `PlayerControllerNative.Server_ExchangePremiumCoupon` @0x145566F40 (c2s, redeem a coupon), `PlayerControllerNative.ClientUpdatePremiumInfoNotice` @0x1455126D0 (s2c notice), `PlayerControllerNative.Server_RegisterBingoNumberCoupon` @0x145567610, `MMOUtility.IsPremiumCoupon` @0x145545BA0 / `IsActiveYearBingoCoupon` @0x145542110 / `IsOldYearBingoCoupon` @0x145544EF0.
- **Kind/duration of the four coupons:** NOT in the client. No coupon item ids or hour literals appear in the premium widgets' bytecode (confirmed: grep over the premium BPs = none). A coupon is an **item** whose redemption (`Server_ExchangePremiumCoupon`) grants N hours of an `EPremiumType` kind ({0 None,1 Elite,2 Royal,3 Farm,4 XP,5 Battle,6 Craft}); the (kind, hours) of each of the four coupons live in the **item/premium table rows (SET_ITEM / premium DB)**, server-side → **needs the data read / a capture**. `IsPremiumCoupon` only tests whether an item is a premium-coupon kind; it carries no duration.
- **What triggers `ClientUpdatePremiumInfoNotice`:** it is an **s2c notice the server pushes** — `0x1455126D0` is its exec-thunk entry (Ghidra has no defined body there; the client only receives it), and by name it is absent from `MMOPlayerController` / `WBP_PremiumInfo` (see §"Still open" above). So the **server** sends it (on a premium grant/expiry/coupon redeem); the client has no self-trigger. The premium state itself rides `Client_PremiumStateChange` / `Client_SwitchPremiumResult` (documented above). → close F7 server parts as **needs a capture** (observe `Server_ExchangePremiumCoupon` → `ClientUpdatePremiumInfoNotice` on a real redeem); client surface is proven.
