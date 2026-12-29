# K368 (1) — the duplicate-login / kick URL, native (Ghidra, 2026-12-26)

From the build-2026-12-23 shipping binary (Ghidra). The login/kick is a **UE ClientTravel URL**, not a
beacon RPC (this corrects the earlier BP inference): the client re-connects to the server with a
`?LoginType=N?…` option string, and the server reads `LoginType` to pick the mode. The three format strings
(consecutive in rodata) are:

- **LoginType=3 — the duplicate-kick login** (@0x14a098790):
  `?LoginType=3?MyUserId=%d?MyCharacterId=%d?SessionKey=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d`
  Options **in order**: `LoginType=3`, `MyUserId` (int), `MyCharacterId` (int), `SessionKey` (string),
  `MyHash` (string), `MySecondaryHash` (string), `MyClanId` (int).
- **LoginType=1 — normal login** (@0x14a098860):
  `?LoginType=1?MyUserId=%d?MyCharacterId=%d?MyAccountName=%s?SessionKey=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d`
  (adds `MyAccountName`).
- **LoginType=2 — teleport login** (@0x14a098950):
  `?LoginType=2?MyUserId=%d?MyCharacterId=%d?SessionKey=%s?TeleportHash=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d`
  (adds `TeleportHash`).
- `LoginTypesAllowingDuplicates` (@0x149e64f70) — the config list of login types permitted to **replace a
  live session**; **type 3** is one, which is why the Yes/"Disconnect Other Player?" path uses LoginType=3.

So K367/K368 (1), the **exact Yes request**: the client builds `?LoginType=3?MyUserId=…?MyCharacterId=…
?SessionKey=…?MyHash=…?MySecondaryHash=…?MyClanId=…` and **re-travels to the server** (UE
`APlayerController::ClientTravel` / `UEngine::Browse` with these options) — the same connection path as a
normal login (LoginType=1), not a separate beacon call. The server, seeing LoginType=3 (∈
LoginTypesAllowingDuplicates), kicks the existing session and admits the new one. This matches the
MainMenu_C BP (`KickLoginUser` → the native travel with `MyUserId`/`SessionKey`/character) committed in
re-k367-duplicate-login-mainmenu-bp.md.

## Still open (blocked on this DB's refs / a capture)
The Ghidra DB's **reference table is incomplete** — the auto-analysis was cancelled to free the thread (so
the program could be saved), leaving `get_xrefs_to`/instruction-operand search empty for these string
addresses. So following the format string to its builder (to read the surrounding switch) does not resolve
here without re-running the reference analysis (heavy; deferred under the 3-build RAM load). The remaining
(1) pieces — the `ConnectResult`/result value that opens `DisconetPanel`, the server message that fires
`OnKickSuccess`, and the kicked-client `66009CD1` "Game Kick You" record — need either a completed
reference analysis or the two-login capture (NEXT-RECORDING). The URL options above are the settled core.
