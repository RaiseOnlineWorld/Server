# K363 — the MacroProtection captcha is client-generated + client-validated (BP, 2026-12-26)

Extracted `MacroProtection_C` and `MacroZBlocked` BP kismet from the build-17 paks (bp-dump / CUE4Parse),
resolving the captcha mechanism and the "report dialog" question.

## MacroProtection_C — a client-side visual captcha
Functions: `Construct`, `InitRandomizeButtons`, `RandomText`, `RotateRandomText`, `DragDrop_Func`,
`HandlePressedKey`, `OnMouseButtonDown`, `OnMouseButtonDoubleClick`, `CanRotate`, `RotateRandomText`,
`ColorChange`, `CountDown`, `ForceLock`, `UnblockBtns`.

So the captcha is a **drag-drop / randomized-button / rotating-text visual puzzle generated on the client**
(`InitRandomizeButtons` + `RandomText`/`RotateRandomText`), with:
- `CountDown` — the solve-deadline timer (the `dtTerminationTime` of the client's `CaptchaDataEx`);
- `ForceLock` / `UnblockBtns` — lock the UI while the captcha is up;
- `HandlePressedKey` / `OnMouseButtonDown` / `DragDrop_Func` — the player's input;
- `ForceClientMacroDetected` — the force "macro detected" path;
- it sets `bLastTimeCaptchaActivated` (re-activation throttle) and calls **`Server_ResponseCpt(CaptchaType :
  ECaptchaType)`** as the answer.

**The captcha is both generated AND validated client-side** — the client randomizes the puzzle, checks the
input locally, and only tells the server *which* `ECaptchaType` was passed (`Server_ResponseCpt`), never the
digits. This confirms the p8-mgate1 note ("MacroProtection_C checks the digits locally") and is an
anti-cheat weakness by design: a bot can call `Server_ResponseCpt(type)` without solving. Our server should
treat a passed captcha as a weak signal (log it; don't rely on it), per "never trust the client".

## The "report dialog" (K365) is the kind-2 captcha, not a separate widget
No distinct report/context-menu dialog widget exists for the player report. The report path
(`ServerReportingPlayer` → the reported player gets `ClientReceiveMacroReporting`) opens **this same
MacroProtection captcha of kind 2 (`ECaptchaType.MacroReporting`)** on the reported player. So "the dialog"
= the MacroProtection captcha; there is no separate report-complaint form in the client (the *support
ticket* is the web page, K363b). The right-click "report" menu entry just sends `ServerReportingPlayer`.

## MacroZBlocked — the Z-block UI (P9-453 ClientZblock)
`MacroZBlocked_C` is the overlay shown when the "Select closest target" (Z) shortcut is blocked — either by
macro detection (the locres "…Z… is blocked due to macro detection") or the GM `zblock` command
(`ClientZblock`). So `ClientZblock`'s client effect is this Z-block overlay + disabling the Z select-target
shortcut (the player must click targets instead); it is the UI side of the block (the server still refuses
the blocked action itself — never trust the client).
