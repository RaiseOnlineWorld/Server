> **SUPERSEDED by re-p11-a2-followup-CORRECTION-login-2fa.md** (commit 7ea0a8f37) — this doc read the
> legacy `/mmologin` + `status` path. The live client uses `Ticket-login` (POST `/login`,
> username/password/ticket/mac/motherboard) + `On Response Login_0` (`redirect=="security"` opens 2FA,
> no `status` key). Read the correction instead.

# A2 follow-up (a)-(e) — login/2FA wire details (for K414 (4) server build)

**Build:** 2026-12-23. **Method:** offline BP kismet of `MMOPlayerState_C` (the login flow lives
here; MainMenu_C is only the UI). No client. Extends A2 (eb0b17878).

Both calls are `ConstructGatedJsonRequest` POSTs with a JSON body (`SetStringField`) + an
`Authorization` header; the base host is the GameInstance login host (shim-redirected on LAN).

## (a) URLs / verb
No literal URL in the BP — the host is a member (GameInstance), and each request is tagged by a
string: the **login** request is tagged **`mmologin`** (`CreateLogin Request`), the **2FA verify**
request **`security`** (`Create Get Security`). Verb = POST (JSON body). So send_mail and verify are
the **same auth endpoint** distinguished by the request tag/action, not literal distinct paths in
the client.

## (b) Verify action literal
`Create Get Security` tags the verify call **`security`** (and MainMenu's step-1 email request uses
`action:"send_mail"`). So: `send_mail` = request the code; **`security`** = submit/verify it.

## (c) OTP code key
`Create Get Security` sets **`SetStringField("code", <OTP>)`** — the 6-digit code key is **`code`**,
value from `OtpText` / `WBP_GenericInputOTP`. The call sends `SetHeader("Authorization", Token)` where
`Token` is the **step-1 login token** (below). So: `{code:"######"}` body + `Authorization: <step1
token>`.

## (d) Step-1 login answer (`On Response Login` / `_0`)
`GetResponseObject` → `GetStringField("status")`, branched:
- **`status == "OK"`** ("Logged in!") → reads `userid`, `accountName`, `sessionkey`, `lastVersion`,
  `nation`, `security`, **`token`** (→ `Token`), `token2`, `token3`, `loginIP`; then the server-select
  block (`type:"Multi"`, `ServerPort`, `ServerIP`, `KanalID`, `ServerID`, `character_id`, `user_id`,
  `session_key`).
- **`status == "securitymenu"`** → opens the 2FA step (`SecuritySystemLogin`) — this is the value
  that makes the client show the OTP screen.
- otherwise → "Server response error."

`SecuritySystemLogin(TypeCodeText1)`: `TypeCodeText` / the **`security`** field value drives the
overlay — **`security == "mail"`** shows the mail/email overlay (triggering `send_mail`); another
value shows the plain 6-digit code field. So the answer that opens 2FA must carry: `status:
"securitymenu"`, **`token`** (used as the verify `Authorization`), and **`security`** (the 2FA kind:
`mail` vs code). `send_mail` is tied to the `mail` security type (the mail overlay sends it); the
plain-code type expects the user to type an existing authenticator code (no send_mail).

## (e) After "SUCCESS!"
`On Response Security` reads only `type` (**`type == "success"`**) + `message` — it carries **no new
token/session key**. The client keeps the **step-1 `token` / `sessionkey`** from `On Response Login`
and proceeds (`Security Succes` / `LobyOtpSuccess`) into server-select with those. So the server's
verify reply needs just `{type:"success", message}` (or an error `type`/`message`); it does not need
to mint a new token.

## Summary for the server
Auth endpoint, POST JSON: step-1 `{login,password,protectionHash,AuthCode,MAC,MotherBoard}` (tag
`mmologin`) → reply `{status: OK | securitymenu | error, token, security, sessionkey, userid,
accountName, token2/3, nation, loginIP, + server block}`. If `securitymenu`: client POSTs
`{code:"######"}` with `Authorization: <token>` (tag `security`) → reply `{type: success|…,
message}`. `security:"mail"` ⇒ mail overlay + send_mail; else plain code field. No new token after
success.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
