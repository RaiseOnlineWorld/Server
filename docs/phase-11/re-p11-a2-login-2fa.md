# A2 — the game login's 2FA (OTP) step: HTTP GatedJsonRequest, action-based, `message` reply

**Build:** 2026-12-23. **Method:** offline BP kismet of `MainMenu_C`. No client. (Blocks forum K414 (4).)

## Flow

The login/2FA is an **HTTP JSON request** built with `GatedJsonRequest`
(`ConstructGatedJsonRequest` → `SetHeader("Authorization", <token>)` → JSON body via
`SetStringField`), sent to the web backend (host `https://www.riseonlineworld.com/` — redirected to
the LAN login host by the shim's GameInstance HostName patch). It is **not** a zone/login TCP record;
it's the web auth API, same transport as the showroom's order call.

Two-step login widgets: `BLoginButtonServer`/`ClickLoginServer` (step 1 = account+password),
then the **"security"** step — `WBP_GenericInputOTP` (the 6-digit field), `SetSecurritySystemLogin`
("Please Enter OTP"), `MenuSecurritySystemLogin`/`MenuOTPCollapse`, `OtpEnter`/`OtpText`.

## Request keys

The GatedJsonRequest body is **action-based** (`SetStringField("action", <verb>)`):
- **`action:"send_mail"`** — ask the backend to email the 6-digit OTP (the "security" / 2FA
  challenge). This is the step that triggers the code.
- The OTP **verify** then submits the entered code through another `GatedJsonRequest` (the
  `OtpEnter`/`security` action) — the 6-digit code is carried as a JSON body field (the field name
  is set dynamically, not a literal in the BP; the `action`/`security` tag + `Authorization` header
  identify the 2FA call). So the code rides the **JSON body of the authed HTTP request**, not a
  separate opcode.

## Expected answers

The reply is parsed from the JSON **`message`** field (`GetStringField("message")`), with two
client outcomes: **`SUCCESS!`** (OTP accepted → proceed into the server/zone, `OnPlayLogin` /
`OnPlayLoginZoneChange`) and **`ERROR!`** (rejected → `OnPlayLoginError`, the server's message text
shown). "Wrong code" and "too many tries" are **server-supplied `message` strings** on the ERROR
path — the client shows whatever `message` the backend returns; it does not itself enumerate the
failure reasons (no distinct client codes for wrong-vs-locked; both are the ERROR branch with the
server's text).

## Answer

The 6-digit 2FA code is sent in the **JSON body of an authed `GatedJsonRequest`** to the web login
backend (`Authorization` header; `action`-based, the `send_mail` action requests the code and the
`security`/OTP action verifies it) — not a zone/login record. The client expects a JSON reply whose
**`message`** drives `SUCCESS!` (continue) vs `ERROR!` (wrong code / too many tries, shown verbatim
from the server). The server side (K414 (4)) needs the `send_mail` + verify actions on the auth
endpoint and a `message` reply.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
