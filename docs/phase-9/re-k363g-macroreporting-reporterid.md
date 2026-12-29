# K363 — ClientReceiveMacroReporting / ReporterId, from the BP (2026-12-26)

Answering the peer's follow-up from the MacroProtection_C dump (bp-dump / CUE4Parse). The captcha-receiver
`ClientReceiveMacroReporting(ReporterId : i32, IsGMReporter : bool)` is on `ModularPlayerCharacter_C`
(= `MMO_Native_Player`, a native class), so its handler body is native; what the BP side (the captcha
widget it opens) does is below.

## Does the reported client show the reporter's name? — No.
`MacroProtection_C` (the captcha widget the receiver opens) has **no reporter/name field**. Its only
report-relevant variable is `captchaType` (the `ECaptchaType`); the rest is the puzzle machinery
(`GrupType`, randomized buttons, rotating text, the countdown). There is no text binding that resolves
`ReporterId` to a name and no reporter display anywhere in the widget. So the reported player sees a plain
captcha of kind 2 (`MacroReporting`) and is **not shown who reported them** — the reporter stays anonymous
on the client (and `ReporterId` is not carried into the captcha UI at all).

## What kind of id is ReporterId? — not determinable from the BP.
The captcha widget never consumes `ReporterId`, so the BP gives no name-lookup to classify it. It is an
`i32` set by the reporter's `ServerReportingPlayer(TargetPlayerCharacter, ReporterId)` call and relayed by
the server to the reported player. Whether it is a user id, character id or session index — and whether the
native `ClientReceiveMacroReporting` handler does anything with it (a log, a chat line) — is in the native
handler (`MMO_Native_Player`), on standby for the Ghidra pass. (Given the report RPC pairs it with
`TargetPlayerCharacter` as an object ref while the reporter is an `i32`, a user/account id is the most
likely, but the BP does not prove it.)

## One report, or a server threshold? — server-side, not in the client.
The client only **receives** `ClientReceiveMacroReporting` and opens the kind-2 captcha; it has no counting
or threshold logic. Whether a single `ServerReportingPlayer` opens the captcha, or the server waits for a
count/window of reports, is decided on the official **server** and is not observable in the client BP. It
needs the two-account recording already queued in NEXT-RECORDING (A reports B 2-3×; see whether one or N
triggers B's captcha, and whether B answers `Server_ResponseCpt(2)`).

## Native parts — standby
Per the peer, holding on the native items (LoginKickPlayer URL, ConnectResult trigger, OnKickSuccess server
message, ClientSpyMod handler, the 0x84 login-settings gate) until the user decides whether to reopen
Ghidra. bp-dump remains ready for any further BP-reachable row.
