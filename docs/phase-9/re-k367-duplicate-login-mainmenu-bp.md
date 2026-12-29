# K367 — duplicate-login / kick flow, from the MainMenu_C Blueprint binary (2026-12-26)

Extracted the login screen's Blueprint kismet from the build-17 paks with a standalone CUE4Parse tool
(`bp-dump`, ReadScriptData on; same provider as the locres tool). `MainMenu_C` holds the whole
disconnect-other-player flow; the pieces below are **BP-confirmed** (function names + control flow from the
bytecode). The URL byte form and the server side are **native** (the beacon C++), flagged for Ghidra.

## The flow (MainMenu_C)
1. **Login** — `ClickLoginServer` starts the login; the result returns on the beacon-proxy delegate
   handlers `OnPlayLogin_<guid>`, `OnPlayLoginError_<guid>`, `OnPlayLoginZoneChange_<guid>` (guid
   6CD56C02…), which forward into `ExecuteUbergraph_MainMenu`.
2. **The prompt opens** — on the "already in game" result the ubergraph calls `To Disconet Panel` /
   `MenuTo Disconet Panel`, which shows the `DisconetPanel` widget (member `DisconetPanel`). That panel
   holds the FText **key `487C6CE3474A805C89EEF6B0770129EE` = "Disconnect Other Player?"**, with **Yes =
   `BDisConetButton`** and **No = `BDisconetCancel`** (the bound events
   `BndEvt__BDisConetButton_…_OnClickButton` / `BndEvt__BDisconetCancel_…_OnClickButton`, and the
   `MainMenu_` -prefixed duplicates for the second instance). The ubergraph references `ConnectResult`, but
   the value that selects this branch is tested in native login-result code (see "native" below).
3. **Yes → kick** — `BDisConetButton` → **`KickLoginUser`** (MainMenu_C function #148). `KickLoginUser` is a
   thin event stub that runs through the ubergraph, which calls the **native beacon node `LoginKickPlayer`**
   with the player's own id (`GetMyUserId` → `MyUserId`) + `SessionKey` + the selected character. The
   connection is the **online beacon** (`MMOnlineBeaconCallProxyBase`, a `BlueprintAsyncActionBase`), not
   the zone TCP.
4. **OnKickSuccess** — when the kick is acknowledged the native beacon fires
   `MMOnlineBeaconCallProxyBase.OnKickSuccess` (a MulticastInlineDelegate), caught by the BP handler
   `OnKickSuccess_<guid>`, which proceeds to the normal enter (the `LoginPlayPlayer` path).
5. **No → cancel** — `BDisconetCancel` closes `DisconetPanel` and stays at the login screen (the existing
   session keeps playing).

## Native (Ghidra) — the remaining byte-level pieces
The BP does **not** contain the `?LoginType=3?MyUserId=…?SessionKey=…` URL — the ubergraph's only string
literals are the web links (`https://www.riseonlineworld.com/…`), so the kick-login option string is
assembled in **native** code (`MMOnlineBeaconCallProxyBase` / `LoginKickPlayer`). So Ghidra on the native
beacon/login code is needed for:
- **(1) the trigger value** — which `ConnectResult`/result code (on which connection: the beacon login, or
  the HTTP `/login`/`/select-character`) the native handler maps to "already in game" to open `DisconetPanel`;
- **(2) the exact Yes request** — the `?LoginType=3?MyUserId=…?SessionKey=…` option order and the beacon
  connection it travels on (the BP confirms `LoginType=3` is a kick login in `LoginTypesAllowingDuplicates`
  and that it carries `MyUserId` + `SessionKey` + the character);
- **(3) OnKickSuccess fire** — the server message that makes the native beacon raise `OnKickSuccess`;
- **(4) the kicked client's record** — the server→old-session message carrying FText key
  `66009CD140ED2B4B8C3C4A967C19D4BE` "Disconnect Other Player Login..! Game Kick You".

So from the binary: the **client side is fully mapped** (functions, buttons, the prompt text, the kick call
and its args, the success/cancel paths); the **wire bytes** are in the native beacon layer — a Ghidra pass
on `LoginKickPlayer`/`MMOnlineBeaconCallProxyBase` + the two-login capture close them. Tooling: `bp-dump`
(scratch) dumps any build-17 BP's kismet via CUE4Parse — reusable for the rest of the UI RE
([[locres-extraction-build17]]).
