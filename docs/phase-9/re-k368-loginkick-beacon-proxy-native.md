# K368 (1) — the kick is a UMMOnlineBeaconCallProxyBase async node (native, 2026-12-26)

Traced via the live→12-23 bridge (live build == 12-23, so ue5cedumper addresses decompile in the Ghidra
DB). This refines re-k367 / re-k368-logintype: the Yes/"Disconnect Other Player?" path calls the async
Blueprint node **`MMOnlineBeaconCallProxyBase::LoginKickPlayer`**, not a plain ClientTravel; the LoginType=3
URL is the travel URL that async node uses.

## The call chain
- MainMenu_C BP: `KickLoginUser` / the ubergraph calls `Class'MMOnlineBeaconCallProxyBase:LoginKickPlayer'`
  (`CallFunc_LoginKickPlayer_ReturnValue`) and binds its **`OnKickSuccess`** output pin to the BP handler
  `OnKickSuccess_<guid>`.
- `LoginKickPlayer` exec @ **0x14559D9C0** reads **9 params** off the FFrame — the world/outer context plus
  `MyUserId`, `MyCharacterId`, `SessionKey`, `MyHash`, `MySecondaryHash`, `MyClanId` (the exact
  `?LoginType=3?…` option set) — and calls the factory **FUN_14576c8b0**.
- Factory `FUN_14576c8b0` `NewObject`s the proxy (FUN_14575b270), flags it 0x1000000, and stores into it:
  - `+0xC0` = first FString param (SessionKey), `+0xD0/+0xD4/+0xD8/+0xDC` = four int params
    (MyUserId / MyCharacterId / … / MyClanId), `+0xF0` = another FString (a hash), `+0x100` = a string set
    from a const table, `+0x120` / `+0x128` = the two output delegates (**OnKickSuccess** and the
    failure/else), `+0x130` = the world context, `+0x138` = 0 (state). Returns the proxy.
- The proxy's `Activate` (the async step, invoked by the engine after the node is created) is what actually
  **travels/connects with the LoginType=3 URL** and, on the server's acknowledgement, **broadcasts
  `OnKickSuccess`** (delegate @+0x120) → the BP `OnKickSuccess_<guid>` handler → the client proceeds to the
  normal enter.

So (1) "the exact Yes request" + "what fires OnKickSuccess": the client builds the LoginType=3 beacon/login
proxy with (MyUserId, MyCharacterId, SessionKey, MyHash, MySecondaryHash, MyClanId); the server's success
response to that kick login is what makes the proxy broadcast `OnKickSuccess`. Connection = the beacon/login
proxy travel (LoginType=3 URL), the same login channel as a normal (LoginType=1) connect.

## Update (2026-12-27, analysis complete) — offsets pinned; remainder is capture-only
The full xref/instruction table is now built, so the "xref-blocked in this DB" caveat below is lifted — but
it confirms the remainder is NOT reachable by Ghidra xref, because these are reflection/BP constructs:
- **`OnKickSuccess` is `MMOnlineBeaconCallProxyBase+0x30`** (SDK: a `FMulticastInlineDelegate`), one of four
  outcome delegates on the proxy: `OnKickSuccess@0x30`, `OnPlayLogin@0x40`, `OnPlayLoginError@0x50`,
  `OnPlayLoginZoneChange@0x60`. So this one async node is the general login/kick node; the kick path is its
  `OnKickSuccess` outcome. (The factory's `+0x120/+0x128` are the BP-supplied bound delegates it fires.) The
  `OnKickSuccess` **name string has zero code xrefs** (reflected delegate) → the broadcast is an
  offset-based multicast invoke inside the proxy's beacon-response callback, not an xref-reachable call.
- **`DisconetPanel` is an `Overlay*` at +0x610** on the main login/menu widget (the big WBP holding
  Email/Password text boxes, `serverList_C`, Protean/Lunaskar `NationSlect`, `Dialog_Loby`,
  `CreateAnAccount`). The BP only ever HIDES it (confirmed prior); the VISIBLE call is upstream, reached via
  the proxy's login-result callback — again offset/BP, not xref.
- **`66009CD1`** is **not an embedded constant** (raw byte search for the little-endian value → 0 matches),
  so it is computed at runtime (an FName/hash or a wire record id), confirmed only on the wire.

Net: every remaining K368 piece (the OnKickSuccess ack message, the old-session `66009CD1` "Game Kick You"
record, and the native `DisconetPanel` show-call's trigger result code) is **server→client wire data** — it
converges with the two-login capture work (see the capture queue), not with any further client decompile.

## Still open (deepest native / server side)
- The **`ConnectResult` value** that opens `DisconetPanel` — RESOLVED (BP dump, 2026-12-26): `ConnectResult`
  does NOT gate the panel. In MainMenu_C's ubergraph `ConnectResult` (a FString on `BeaconCallProxyStruct`)
  is used exactly once, as a `KismetStringLibrary::Concat_StrStr` argument — it is concatenated into a
  display string, never compared. And the only two `DisconetPanel` code references in MainMenu_C both call
  `SetVisibility(2)` (Hidden) inside the Yes/KickLoginUser block (statement 5310 then 5363, with
  `KickLoginUser()` at 5348) — the BP only ever HIDES the panel. Neither MainMenuInterface nor
  MainMenu_MainMenuGlobal references the panel, ConnectResult, or the login callbacks. So the panel is made
  VISIBLE by native/upstream code (the beacon login-result callback), not by any Blueprint `ConnectResult`
  compare; `ConnectResult` is only the human-readable text shown. The exact native show-call + which result
  code triggers it is a native trace (xref-blocked in this DB) or settles from the two-login capture.
- The **server message that fires OnKickSuccess** and the **`66009CD1` "Game Kick You" record** sent to the
  **old** session are server→client; they are produced by the server and are not in the client beyond the
  proxy's success/az delegate + the FText key — the two-login capture shows both on the wire.

(1)'s client mechanism is now settled to the proxy + its fields + the URL; the server's two messages
(OnKickSuccess ack, old-session kick) remain for the capture. Next: (4) the 0x84 gate via the same bridge.
