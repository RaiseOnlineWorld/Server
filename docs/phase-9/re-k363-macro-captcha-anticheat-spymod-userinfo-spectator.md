# K363 — macro captcha, AntiCheat relay, SpyMod, beacon GetUserInfo, spectator (2026-12-26)

The "never sent" s2c messages the user asked to research + build, from the SDK, the RPC registry, the
captures, and the client **locres** (extracted this session via a standalone CUE4Parse tool — the build-17
paks that retoc can't name; `GamePlayLocalization/{en,tr}` = 7130 strings each).

## 1. Macro captcha — `OnClientRandomMacroCaptcha` / `ClientReceiveMacroReporting`
> **Correction (2026-12-26, p8-mgate1 #2):** the captcha RPCs carry **NO parameters** on the wire — I was
> wrong to put `CaptchaDataEx` on `OnClientRandomMacroCaptcha`. The net-field tables show
> `OnClientRandomMacroCaptcha` (s2c #138), `ModularPlayerCharacter_C.ClientRandomMacroCaptcha` (s2c #263)
> and `ServerRandomMacroCaptcha` (c2s #190) all **parameterless**. `CaptchaDataEx` (CheckTermination,
> dtTerminationTime, CaptchaType) is the client's **local** captcha state, not a payload. The captcha RPC is
> a bare trigger; the client **generates and validates the captcha locally** (`MacroProtection_C` checks the
> digits) and answers **`Server_ResponseCpt(CaptchaType : ECaptchaType)`** (c2s #156) — so captcha
> validation is client-side (the server only learns which CaptchaType was passed). See
> `re-k363c-mgate-priority.md`.

- **`MMOPlayerController_C.OnClientRandomMacroCaptcha`** (s2c, NetReliable|NetClient, #138, **no params**) —
  triggers the client to show a random captcha (kind 5 KeyPressDetection).
- **`ECaptchaType`** (7): None, **FarmerSellingItem**, **MacroReporting**, **UpgradeCount**,
  **PossesNativeObjects**, **KeyPressDetection**, MaxCaptchaDataType — i.e. what triggers a captcha:
  selling as a farmer, a macro report, too many upgrades, possessing native objects, or a key-press
  pattern.
- **`MMOPlayerController_C.ServerRandomMacroCaptcha`** (c2s, registry #190) — the client's **answer** back.
- **`MMOPlayerController_C.ClientReceiveMacroReporting`** (s2c, NetReliable|NetClient) — the macro-report
  notice to the client. `bLastTimeCaptchaActivated : float` (on the controller) throttles re-activation.
- Locres (GamePlayLocalization): title **"Macro Protection Captcha"**; on detect/fail **"Macro has been
  detected. Item upgrade disabled."** and **'"Selecting closest target" shortcut (Z) is blocked due to
  macro detect'**; on success **"Verified {verify_type}."**
- Flow: server detects (ECaptchaType trigger) → `OnClientRandomMacroCaptcha(CaptchaDataEx)` with a type +
  `dtTerminationTime` → client shows "Macro Protection Captcha" → player solves → `ServerRandomMacroCaptcha`
  → "Verified"; unsolved by the deadline (`CheckTermination`) or detected → upgrade disabled + the Z
  shortcut blocked.

## 2. `MMOPlayerController_C.AntiCheatMessageToClient` (s2c)
NetReliable|NetClient; carries **one EOS Anti-Cheat server→client protocol message** (a byte array). Client
handler (exec thunk 0x14550A4F0 → vtable+0x1238 → 0x1456731E0) calls `IOnlineSubsystem::Get("EOS")` and, if
non-null, its anti-cheat interface `ReceiveMessage`. **OnlineSubsystemEOS is not linked into this client**
([[eac-gate-structural]]), so the subsystem is null and **the bytes are dropped unread** — the client does
nothing with it in this build. (Emit it as an inert relay for parity; no client-visible effect.)

## 3. `ModularPlayerCharacter_C.ClientSpyMod` (s2c)
`MMO_Native_Player.ClientSpyMod` (NetReliable|NetClient), present on **both** `ModularPlayerCharacter_C`
and `NPC_C` class net caches — a spy/observer-mode multicast on the possessed pawn. The field set is the
`ClientSpyModParams` codec (not expanded in the SDK type dump); exact fields need the codec/live read.
Flagged: params open, carrier verified.

## 4. Beacon `MMOOnlineBeaconClientServer.ClientGetUserInfo` / `ClientGetUserInfoFailed` (s2c)
Both NetReliable|NetClient on the online beacon — the GM "get user info" replies through the portal beacon
(answer to `Server_GmGetUserInfo`):
- **`ClientGetUserInfo(FindOwnerSesId : int, FindOwnerId : int, UserInfo : BeaconRegisterUser)`** — success;
  carries the found user's `BeaconRegisterUser` struct.
- **`ClientGetUserInfoFailed(FindOwnerSesId : int, FindOwnerId : int, Name : FString)`** — not found;
  carries the searched name.

## 5. `ServerSetSpectatorLocation` — no s2c answer (expected refusal)
c2s, fired **once per login (29/29 captures)**. Checked the captures: the server sends **no s2c reply** to
it — the 16–21 `SpectatorClass` records seen are `APlayerState.SpectatorClass` **property replication**, not
a reply RPC, and there is no `Client*SpectatorLocation`. So it is fire-and-forget → **expected refusal
(no reply)**, as hypothesised.

## 6. P9-165 bonus — the exchange result strings (from the locres)
Confirming the earlier "no BP switch" finding with the actual text: `Client_ExchangeItemRunResult`'s result
shows via the generic message path as **"Exchange Error (1)"**, **"Exchange Error (2)"** (code → numbered
error) and specific reasons like **"You are busy or dead, cannot use exchange system."**; the confirm step
is "Item will be exchanged. Are you sure?".

## Tooling note
The locres came from a standalone CUE4Parse extractor (`scratchpad/locres-dump`, net10.0, CUE4Parse
v1.2.2-202612, `EGame.GAME_UE5_8` + usmap + the pak AES key) — it mounts the build-17 `Content/Paks` that
retoc cannot name. Worth folding a `locres` command into `tools/ro-uexport` (same provider setup). Full
extract (514,863 strings, 26 files) is in scratch; the game text carries no player data.
