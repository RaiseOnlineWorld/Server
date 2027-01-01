# P11 (section A / P11-114) — RESOLVED: the showroom CEF loads the official external shop domain

The peer's local server saw NO api.php request when the user opened the web shop. Reason found:

## GetURLToBrowserByType(type) is a hardcoded URL switch (native)
`PlayerControllerNative.GetURLToBrowserByType(NavType: byte)` → impl FUN_14554e370 (reached via the exec
thunk FUN_14558CA50 at the UFunction's Func). It returns a **hardcoded** URL per type:
| type | URL |
|---|---|
| 1 | https://forum.riseonlineworld.com/konular/xmas-snowman-etkinligi-2027.31191/ |
| 2 | https://forum.riseonlineworld.com/konular/yilbasi-ayaz-ata-etkinligi-2027.31190/ |
| 3 | https://forum.riseonlineworld.com/konular/xmas-pvp-etkinligi-2027.31192/ |
| **4 (showroom)** | **https://shop.riseonlineworld.com/** (or **http://mobile-shop.riseonlineworld.com/** when the mobile flag DAT_14c67ccf8 != 0) |
| 5 | https://forum.riseonlineworld.com/konular/xmas-bingo-etkinligi-2027.31189/ |
| 6 | https://forum.riseonlineworld.com/konular/xmas-bounty-etkinligi-2027.31188/ |
| 7,8,10..16 | https://www.riseonlineworld.com/ |
| default | "" (empty) |

## Answer
The showroom (H > Trade > View, F 31203 / type 4) opens the **official public shop site
`https://shop.riseonlineworld.com/`** in the CEF browser — a separate external web service, NOT the game
server. That is why the local server observed no `api.php` request: the shop page is served by
shop.riseonlineworld.com, and its `do=products` / `order&id=…` XHRs (P11-114) go to that site's own backend,
not to our server. The in-game `GetURLToBrowserByType` does not point at the game server at all for the shop.
- The other browser types are the H-panel's event/forum links (seasonal event threads) and the main site.
- Note: this is distinct from `LoginGateSettings.PanelUrl` / `BrowsedWD_C.URL` (the GM/info panel base, which
  does use the configured server root) — the SHOP type-4 URL is hardcoded to the public domain, independent
  of PanelUrl.

### For the server team
To serve the showroom from our own backend we must either (a) redirect `shop.riseonlineworld.com` (shim/hosts)
to our shop service, or (b) override `GetURLToBrowserByType(4)`. There is no api.php because the client never
calls one — the external shop page decides its own endpoints. The mobile variant (mobile-shop…) is gated by a
client flag.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
