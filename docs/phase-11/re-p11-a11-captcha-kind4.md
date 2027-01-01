# A11 — Captcha kind 4 (PossesNativeObjects): forced via Client_ForceCaptchaReason, same puzzle UI

**Build:** 2026-12-23. **Method:** live object search + BP kismet of `MacroProtection_C` + SDK. No debugger.

## The force path
The captcha is **server-forced** via an s2c RPC on `PlayerControllerNative`:
`Client_ForceCaptchaReason(reason)` → handler `OnForceCaptchaReason` (native on PlayerControllerNative
+ a BP override on the player-controller BP class). `reason` is an **`ECaptchaType`**:
`0 None, 1 FarmerSellingItem, 2 MacroReporting, 3 UpgradeCount, 4 PossesNativeObjects, 5 KeyPressDetection, 6 _MAX`.

**Kind 4 = `PossesNativeObjects`** is the anti-cheat reason: the client possessing native objects it
should not (a cheat indicator; the client AC is the game EXE itself — see anticheat-surface). The
server sends `Client_ForceCaptchaReason(4)`, and `OnForceCaptchaReason` opens the captcha.

## The captcha UI (`MacroProtection_C`, CaptchaType @0x0475)
`OnForceCaptchaReason` opens `MacroProtection_C`, which stores the reason in its `CaptchaType`
(@0x0475). The puzzle itself — randomized number/key buttons (`InitRandomizeButtons`,
`HandlePressedKey`, `RandomText`/`RotateRandomText`, `CanRotate`), a `CountDown`, and `ForceLock` —
is **the same for every `CaptchaType`**: in the BP, `CaptchaType` is only read/stored (no switch that
changes the puzzle per reason). So kind 4 shows the identical captcha; only the trigger condition and
the reported reason differ. `ForceLock` locks the widget/input while it is up, so the player cannot
act (gather/move/trade) until the captcha is solved or it times out (`CountDown`).

## Answer
Captcha kind 4 (`PossesNativeObjects`) is raised by the anti-cheat's possess-native-object detection
and delivered by the server as `PlayerControllerNative::Client_ForceCaptchaReason(reason=4)`, handled
by `OnForceCaptchaReason`, which opens `MacroProtection_C`. The puzzle UI does not vary by type — the
`CaptchaType` only tags the reason for the reply/logging — and `ForceLock` blocks the player until it
is solved. (`CaptchaDataEx.CaptchaType` is the struct that carries the type alongside the puzzle data.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
