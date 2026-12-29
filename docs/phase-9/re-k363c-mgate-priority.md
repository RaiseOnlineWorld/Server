# K363 / P8-MGATE-1 priority group — captcha shape, anti-cheat exchange, beacon user-info, one-char kick (2026-12-26)

Answers to the peer's p8-mgate1 follow-ups, from the net-field-table RPC params, the SDK, the 2026-12-22
recording tally, and the locres.

## #2 — Macro-captcha wire shape (resolved; corrects the earlier K363 doc)
The three captcha RPCs are **parameterless** on the wire (net-field tables):
- `MMOPlayerController_C.OnClientRandomMacroCaptcha` — s2c #138, **no params**: triggers a **random** captcha
  (RE8-2 kind 5 = `KeyPressDetection`).
- `ModularPlayerCharacter_C.ClientRandomMacroCaptcha` — s2c #263, **no params**: the pawn-copy relay of the
  same trigger (Task 20 treated it "never sent"; who calls the pawn copy vs the controller copy is open).
- `MMOPlayerController_C.ServerRandomMacroCaptcha` — c2s #190, **no params**: the client's periodic ask
  (an `expected` refusal). The 2026-12-22 tally has a c2s controller call at **index 187** (no bits, 3×,
  once per join) that fits either `ServerRandomMacroCaptcha` or `ServerCaptchaSystemLog` — not yet resolved.

So **neither captcha RPC carries `CaptchaDataEx`**. `CaptchaDataEx` {CheckTermination, dtTerminationTime,
CaptchaType:ECaptchaType} is the client's **local** captcha state. The client **generates and checks the
captcha locally** (`MacroProtection_C` validates the digits) and answers **`Server_ResponseCpt(CaptchaType
: ECaptchaType)`** (c2s #156) — i.e. captcha validation is client-side; the server only learns which
`ECaptchaType` was passed, not the digits. `ClientReceiveMacroReporting(ReporterId : i32, IsGMReporter :
bool)` (s2c) goes to the **reported** player; with `IsGMReporter` it opens a **kind 2** (`MacroReporting`)
captcha. Build Phase 8 sends these as bare triggers (no payload); the server trigger (count/window) is
`guessed` until a recording measures it.

## #3 — AntiCheatMessageToClient: a live 1:1 EOS Anti-Cheat exchange (not dropped)
The 2026-12-22 recording shows **AntiCheatMessageToClient (s2c #94) 611×** paired **1:1** with
**AntiCheatMessageToServer (c2s #95) 611×**, same bit range (209..4113), c2s lagging s2c by ~1 s
(20:11:33 vs 20:11:32) and both stopping together (~21:07) — **all in the first of the three zone
sessions** (the 3rd, 47 min, has none). The exact 1:1 count + matching sizes + the request→response lag
mean this is a **request/response exchange**, not an independent client timer: each s2c AC message is
answered by a c2s AC message of matching size. Payload = `Message : array<u8>` (uint16 count + bytes) = one
**EOS Anti-Cheat protocol message** (opaque; carries an EOS type + sequence).

This **contradicts the static "dropped unread" conclusion** ([[eac-gate-structural]], from the EOS-not-linked
read): a client that silently dropped the s2c would not emit 611 matched replies. So on **17.0.0 the
anti-cheat message channel is live** and the client does process+answer it (via EAC/EOS AC, however it is
linked in this build — the static EOS-null path is not the whole story for 17.0.0; re-check which AC
interface the handler reaches at runtime). **A server without the EOS/EAC server SDK cannot answer
sensibly**: the content is opaque EOS AC data we cannot generate validly — we can only relay the observed
framing (count-prefixed bytes) if the client needs the channel present. Open: why only session 1 (the
channel change at 21:08:54 + the second login differ), and the first-message/header structure.

## #4 — Beacon ClientGetUserInfo / ClientGetUserInfoFailed: portal-only
Both are received by the **portal beacon**, never by a game client. Provenance (R-14 #5, C-5): they are the
reply of `Server_GmGetUserInfo` **through the portal** — "a server-to-portal beacon call, not the GM
client's reply." So a game client never receives them; do not model them as a game-client s2c. (Params as
before: `ClientGetUserInfo(FindOwnerSesId:i32, FindOwnerId:i32, UserInfo:BeaconRegisterUser)`,
`ClientGetUserInfoFailed(FindOwnerSesId:i32, FindOwnerId:i32, Name:FString)`.)

## #5 — P8-ONECHAR-1 (duplicate login / kick), from the binary
- **(1) The question's opener:** the login/select returns an "already in game" state and the client shows
  **"Disconnect Other Player?"** (TR "Diğer Oyuncuyu Bağlantıdan Kes?", locres key
  `487C6CE3474A805C89EEF6B0770129EE`). The exact server record that sets the state needs a two-login capture
  (open) — the client side (the prompt) is the above.
- **(2) Yes:** re-logs with the format string `?LoginType=3?MyUserId=<MyUserId>?SessionKey=<key>…`.
  **LoginType=3** is the "kick/replace" login — `MainMenu`/beacon config `LoginTypesAllowingDuplicates
  : TArray<FString>` lists the login types permitted to duplicate (replace a live session); type 3 is one.
  It carries the player's own `MyUserId` + `SessionKey` + the chosen character, and goes on the **beacon**
  (`MMOnlineBeaconCallProxyBase`, via the candidate `LoginKickPlayer`), not the zone.
- **(3) OnKickSuccess:** `MMOnlineBeaconCallProxyBase.OnKickSuccess` (a MulticastInlineDelegate) fires when
  the kick is acknowledged; the client then proceeds with the normal enter (the `LoginPlayPlayer` /
  `LoginTeleportPlayer` candidate) using the same key + character.
- **(4) The kicked client receives:** **"Disconnect Other Player Login..! Game Kick You"** (TR "Başka Bir
  Oyuncu Girişi Kesildi..! Oyun Sizi Attı", locres key `66009CD140ED2B4B8C3C4A967C19D4BE`) and is
  disconnected.
- **(5) No:** cancels — the client does not send the LoginType=3 kick login and stays at the login screen
  (the existing session keeps playing).

Open (needs the two-login capture in NEXT-RECORDING): the exact "already in game" server record and the
byte form of the LoginType=3 kick request + the kicked-client disconnect record.
