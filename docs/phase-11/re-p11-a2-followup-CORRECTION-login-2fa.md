# A2 follow-up CORRECTION — live /login is Ticket-login + On Response Login_0 (supersedes f2f75279c)

**Build:** 2026-12-23. **Method:** per-call argument parse of `MMOPlayerState_C` BP kismet (key =
first string arg of each Set/GetStringField, compare literals from EqualEqual_StrStr) cross-checked
against the official `/login` capture (catalog/http/endpoints.toml, 15 recorded requests). No debugger.

**Why this correction:** f2f75279c read the **legacy classic** login path (`CreateLogin Request` /
`On Response Login`, keyed on `status`=OK/securitymenu) and mis-presented it as the live wire. The
official capture (username/password/ticket/mac/motherboard; answer `{type:"success",
redirect:"authorized", …}`, no `status`) is the **ticket** path. The BP has both; the live one is
`Ticket-login` + `On Response Login_0`. The peer's K414 (4) challenge is correct.

## Q1 — live answer handler: `On Response Login_0` (NOT `On Response Login`)
`On Response Login_0` GetStringField order: `type` → server block (`ServerPort, ServerIP, KanalID,
ServerID, character_id, user_id, session_key`) → `type` → auth block (`userid, accountName,
sessionkey, lastVersion, nation, security, token, token2, token3, loginIP`) → **`redirect`** →
`security, token, message`. Compare literals (EqualEqual_StrStr): **`type=="success"`**,
**`type=="multi"`**, **`redirect=="security"`**.
- The branch to `SecurritySystemLogin` is **`redirect == "security"`** — NOT `status=="securitymenu"`
  (that compare lives only in the dead `On Response Login`). There is **no `status` key** on the live
  wire.
- In a 2FA answer `type` is still **`success`**; `redirect` is **`security`** (empty/`authorized` =
  no 2FA). Besides `token` and `security`, that branch reads **`redirect`** and **`message`**.

## Q2 — the live login body: `Ticket-login`
`Ticket-login` SetStringField keys (in order): **`username, password, ticket, mac, motherboard`** —
exactly the official capture. **No OTP/AuthCode key is ever written here.** (`CreateLogin Request`,
which writes `login, password, protectionHash, AuthCode, MAC, MotherBoard`, is the **legacy classic
path** → POST `/mmologin`; the official client does not use it.)

## Q3 — `Create Get Security` (the 2FA verify)
Path suffix literal **`security`** → POST **`<host>/security`** (the GatedJsonRequest wrapper builds
`host + suffix`; host is the GameInstance login host). Body: **`SetStringField("code", <otp>)`** only.
Header: **`SetHeader("Authorization", <token>)`** (the step-1 `token`). So **`security` is the URL
path, not a body key and not a header** — my earlier "security tag on the wire" was wrong. Only
`code` is in the body.

## Q4 — `On Response Security`
GetStringField `type`, `message`. Success compare = **`type == "success"`** (case-insensitive,
`EqualEqual_StriStri`). It does **not** compare `message=="SUCCESS!"`. The failure text is whatever
`message` carries. So the verify reply the server must send is `{type:"success", message:…}` (or a
non-success `type` with an error `message`).

## Q5 — `send_mail`
Not in `MMOPlayerState`; it is a **MainMenu** request: `SetStringField("action", "send_mail")` +
`SetHeader("Authorization", <token>)`, reply read via `message`. It requests the OTP be emailed. **No
`security=="mail"` gate was found on it in the BP** — it is driven by the security UI (a button/open),
not confirmed as auto-sent when `security=="mail"`. (So f2f75279c's "mail type auto-sends send_mail"
was an unproven inference; treat send_mail as a UI-triggered `{action:"send_mail"}`+Authorization
request.)

## Bonus — Pre-login (/pre-login)
`Pre-login`: POST **`<host>/pre-login`**, body **`{username, secret}`**, where `secret` =
`Concat(<prior>, <RO_PRELOGIN_SALT, client build constant>)` (a hardcoded client build constant). This precedes `Ticket-login`
and yields the `ticket`.

## Corrected flow (for K414 (4))
1. POST `/pre-login` `{username, secret=concat(…,<RO_PRELOGIN_SALT, client build constant>)}` → `ticket`.
2. POST `/login` `{username, password, ticket, mac, motherboard}`.
3. Reply (`On Response Login_0`): `{type:"success"|"multi", redirect, security, token, token2, token3,
   message, userid, accountName, sessionkey, lastVersion, nation, loginIP, + server block ServerPort/
   ServerIP/KanalID/ServerID/character_id/user_id/session_key}`. **`redirect=="security"` ⇒ open 2FA**;
   empty/`authorized` ⇒ proceed. No `status` key.
4. 2FA: POST `/security` `{code}` + `Authorization:<token>`; (OTP email via MainMenu
   `{action:"send_mail"}`+Authorization). Reply (`On Response Security`): `{type:"success", message}`,
   no new token — client keeps the step-1 `token`/`sessionkey`.

**Supersedes f2f75279c** (which described the legacy `/mmologin` + `status` path).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
