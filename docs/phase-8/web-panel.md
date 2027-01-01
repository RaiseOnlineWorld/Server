# The account web panel (Phase 8 Task 12)

A web page of our own server where a player sees its account and changes its two passwords and its two-factor authentication of the item lock (section 10), makes an account, adds an e-mail address to an account made in the game and resets a forgotten account password by e-mail. K193 (2), K198, K203, K212, K223 (2), K233 (3), K300 (2) (4), K308 (7) (8), K309 (2) (3) (4), K412 (2), K414. Our own plain design in Turkish and English; nothing of the official site is used. **State: written, never built or run.**

## 1. Pages

| Page | Shows | Does |
|---|---|---|
| `/panel/login` | name and password of the game account; links to the two pages below | opens a session |
| `/panel/register` | name, e-mail address, password twice (section 8) | makes the account and opens a session |
| `/panel/forgot`, `/panel/reset` | account name and e-mail address; then, from the mailed link, the new password twice (section 7) | mails a link; sets the new account password |
| `/panel/overview` | Rise Cash; each character with level, gold and Action Points as last saved; running premiums with their end | — |
| `/panel/orders` | own orders, gifts given and received, 50 a page, newest first. The recipient of a gift sees no price; the giver sees "Given", or that it came back | — |
| `/panel/gifts` | the gifts that wait, with giver and message | refuses one, after a ticked box: the Rise Cash goes back |
| `/panel/transfer` | the characters that can be given to another account, and those on their way | gives one, takes one back, takes one with a code ([character-transfer.md](character-transfer.md)) |
| `/panel/security` | the forms below | changes the account password; adds an e-mail address while the account has none (section 9); changes the item protection password; asks for, stops and ends its reset; sets up, switches on and off the 2FA of the item lock (section 10) |
| `/panel/email/confirm` | from the mailed link, one button (section 9) | stores the confirmed address |
| `/panel/history` | the newest 100 logins (game and page) and changes, with time | — |

It moves no item but the Export Character Scroll and what a transferred character carries. The language follows the browser and can be switched on every page. Without a session every page leads to the login.

## 2. Rules

| Change | Needs | Effect |
|---|---|---|
| account password | the present one | every session of the account ends, in the panel and in the game; a character in the game is disconnected and saved; this browser gets a new session; a running reset ends; every mailed link ends |
| forgotten account password (K308 (7)) | the account name, its e-mail address and the mailed link | at once, no wait; the same effects as above, but no new session: the owner logs in with the new password |
| item protection password | the old one | works in the running game at once |
| forgotten protection password (K233 (3)) | the account password, then 72 hours, then the account password again | see section 3 |
| refuse a gift | the ticked box | order closed and Cash returned in one transaction |

**One count of wrong protection passwords.** The panel asks the game's own desk (`ro_game::item::service::desk`) about the old password. Five wrong ones are free, here and in the game together, then the waits of K198 begin. The desk is told the new hash as soon as the database holds it, so a player in the game needs no message.

**One count of wrong account passwords.** The panel uses the login's own limits (`ro_login::throttle`).

## 3. The reset of a forgotten protection password

1. Asked for with the account password. The account needs a protection password, and its account password must not have been changed in the last 7 days.
2. For 72 hours nothing can be set. **The owner is told** at every entry into the game (a red chat line and the top banner; at once if it plays now) and on every page of the panel, with a button that stops the reset.
3. Then the new password can be set for 7 days, with the account password. After that the reset lapses.

It ends without effect by the button, by a changed account password, by a changed protection password, or by time. The state is the newest event in `game.account_event`, so a restart changes nothing.

**Somebody who took the account over** knows the account password. Asking for a reset shows itself to the owner at every login. Changing the account password first locks the owner out, but bars a reset for 7 days: the thief then waits ten days, not three, and the owner has that time to reach a GM. **An owner who does not log in** is warned by mail since K395 (2026-12-28): when the reset begins, an account with an e-mail address gets a plain warning mail without a link, in the page's language (our own text, `guessed`), that sends it to the panel to stop the reset (`ro_login::panel::recovery::warn_of_seal_reset`, through the mail sender of section 7). An account without an address is told in the game and on the panel only, as before.

## 4. Protection

| Against | Measure |
|---|---|
| full places | own listener, places, password checks and call limits; none of them is the login's or the shop's |
| stolen or guessed sessions | 256-bit random cookie; `__Host-`, `Secure`, `HttpOnly`, `SameSite=Strict`; new at every login; ends idle, by time and with the password |
| forged requests | `Origin` must be the panel's, `Sec-Fetch-Site` must not be another site's, the form carries the session's token; the login form too |
| foreign names that point here | `Host` must be the configured one |
| finding out accounts | one text, one status and one Argon2 run for an unknown name, a wrong password and a closed account |
| scripts | no script exists; the content policy allows one style file and forms to itself; every outside text is escaped; no frames |
| a login that overlaps a changed password | it is ended after it opened (`ro_login::password_changes`), in the game's login as well |
| logs | no password, cookie, token or name |

## 5. Set-up

1. A row in `game.game_server_listener`:
   `INSERT INTO game.game_server_listener (game_server_id, service, listen_ip, port, tls) VALUES (1, 'account_panel', '127.0.0.1', 9250, false);`
2. The section `[panel]` of the configuration: `origin`, the address as browsers write it, and in production `[panel.tls]` with a certificate that browsers accept.
3. Start the server. A row without the section, or a `tls` value that does not fit it, stops the boot. Without a row the panel is off.

In production the listener has TLS itself. Behind a reverse proxy on the same machine every visitor would be the proxy's address (loopback), which no limit counts, so the limits per address (reset requests, new accounts, wrong-password waits, the request rate) would hold nobody back, and the GM networks would see only the proxy. The section `[panel.trusted_proxy]` (P9-618, off by default) names the proxy: `addresses`, its addresses, all of this machine (loopback; the load refuses any other), and `header`, `"x-forwarded-for"` or `"forwarded"` (RFC 7239). A request whose connection comes from one of those addresses then counts the last entry of that header, the one the proxy appended; every entry before it may be the visitor's own invention, and a request from any other address keeps its connection's address whatever it sends. A header without an address keeps the proxy's. The proxy must re-encrypt to the panel's certificate: `panel.origin` stays https exactly when `[panel.tls]` names one.

## 6. Not there

- A second factor of the login (the 2FA of section 10 is asked by the item lock only), buying Rise Cash, a form to change or remove the e-mail address an account has (K309 (4) adds one only where there is none; section 9).
- The rule that GM accounts log in only from named networks (K234 (4), Task 21) must cover this login too.
- The address of a login in the history: only its time and place are kept.

## 7. The reset of a forgotten account password by e-mail (K300 (2), K308 (7))

1. `/panel/forgot` asks for the account name and its e-mail address. Since K309 (2) the address alone would name one account; the form keeps both, so a stranger who knows an address still needs the name. **Every well-formed request gets the same page** after the same lookup, whether the account exists, has that address (compared without case), is closed, or not; the mail leaves in a task of its own, so its time never shows in the answer.
2. When both fit an active account, a mail in the language of the page carries the link `<origin>/panel/reset?token=<64 hex digits>`, 256 random bits.
3. The link opens a form for the new password (twice, the rule of the security page). Setting it needs **no wait**: the reset of the item protection password keeps its 72 hours (K233 (3)), this one does not.
4. The new password replaces the one the link was asked under, in one transaction with its history line (`PasswordChanged`). Then, as a change on the security page: every session of the account ends, in the panel and in the game (K300 (2)), and a running reset of the protection password ends.

**The links live in memory only** (K171): only the SHA-256 of each one is kept, for one hour, one per account, used once. A restart loses them; the owner asks again. A newer link, a changed password, a closed account and the hour make a link worthless.

| Limit (guessed) | Value |
|---|---|
| requests of one address | 10 an hour; then "too many requests" (it tells nothing about an account) |
| mails to one account | 3 an hour; more requests get the same page and send nothing |
| unknown or used links of one address | 20 an hour |
| a GM's account (K234 (4)) | a link is mailed and used only from the GMs' networks |

**The sender** is `[panel] mail` of the configuration: `log` (the default) sends nothing and logs that a mail was due, never to whom or the link; `files` writes each mail with its live link into `mail_dir` (default `tmp/panel-mail`, ignored by git; refused in production). `smtp` (TLS from the first byte, port 465) and `smtp-starttls` (port 587, TLS required before anything is sent) send through the mail server of `RO_SMTP_HOST` (`host` or `host:port`), `RO_SMTP_USER`, `RO_SMTP_PASSWORD` and `RO_MAIL_FROM` (a plain address) from the environment ([deployment.md](../tools/deployment.md), "Secrets"); the load of the configuration refuses a missing or malformed one, naming the key, never the value. The sender (K309 (3), `ro_login::panel::smtp`) is `lettre` over rustls with the platform's root certificates, no native TLS; it writes the plain-text mail itself (UTF-8, base64; lettre's builder is not used, its licence is not allowed by `deny.toml`), waits at most 30 s for a command (guessed), and logs a failure by its kind and reply code only. The code sees one trait, `ro_login::panel::MailSender`.

No log line holds an e-mail address, a link, a token or a password: the account id only.

## 8. Registration (K300 (4), K308 (8))

`/panel/register` takes an account name (the table's rule: 3 to 32 of `A-Z a-z 0-9 _ . -`), an e-mail address (the table's check `account_email_check`, with a dot in the domain) and a password twice (6 to 64 characters, as on the security page). The account is made with `game.account.email` set; the browser is logged in at once.

- **Switched by configuration:** `[panel] registration`, on by default, at the opening too (K300 (4)). The game's own automatic registration at `/login` is the setting `auto_register` (K21) and stays on for now; the two are switched apart.
- **The same limits as the game's automatic registration:** the login's count of new accounts per address (`[limits] new_accounts`, one count for both), its limits of attempts at once, and the shared Argon2id hasher.
- A taken name is told (as the game's login tells it in effect). **An e-mail address belongs to one account only** (K309 (2)): the unique index `account_email_key` (game 0459) compares addresses without case, and an address of another account is told ("belongs to another account"), after the same steps as a taken name (the hash, then the insert that the index refuses), so its time tells nothing more. The migration stops, naming only the count, if existing accounts already share an address; it changes no row.
- No log line holds the name, the address or the password; "account created in the panel" names the account id.

## 9. Adding an e-mail address (K309 (4))

Accounts of the game's automatic registration have no address, so they cannot reset a forgotten password by mail. While an account has none, the security page shows a form: the address and the **present account password** (a session alone must not bind a way back to the password).

1. The address is checked as at the registration (section 8). Refused, each with its own text: a malformed address, a wrong password (counted with the login's), an account that has an address already, and **an address of another account** (K309 (2), compared without case). Nothing is mailed then.
2. Else a mail in the language of the page goes to the address with the link `<origin>/panel/email/confirm?token=<64 hex digits>`. The mail names no account: a mistyped address reaches a stranger. The account keeps no address yet.
3. The link opens a page with one button, in any browser, without a session; only the button stores the address (a mail scanner that opens links stores nothing). The table refuses an address another account took meanwhile, and an account that got one meanwhile keeps its own; both are told. A closed account makes the link worthless.

**The links live in memory only** (K171), as the reset links: the SHA-256 of each one, one per account, used once; a newer link and a changed account password make the older ones worthless; a restart loses them. Unknown or used links count with those of the reset (section 7).

| Limit (guessed) | Value |
|---|---|
| a link works | 24 hours |
| confirmation mails to one account | 3 an hour; then the page says so |
| links kept at once | 10 000; the oldest goes |

Changing or removing an address an account has is not offered. The log names the account id only, never the address or the link.

## 10. Two-factor authentication of the item lock (K412 (2), K411 (5), K423 (2))

Official: once an account has 2FA, locking and unlocking an item takes the 6-digit code of the account's 2FA instead
of a lock password (F 17945, 2025-04-01). Our panel offers the setup; since K414 (4) the game login asks the code too (below).

| Step | Needs | Effect |
|---|---|---|
| set up | the present account password | a new random secret (160 bits) is sealed with the server's key and stored as pending (`game.account.totp_secret_encrypted`, no `totp_enabled_at`); the page shows it as base32 text for typing by hand and as an `otpauth://totp/<panel host>:<login name>?…` link that opens an authenticator app on a phone (SHA-1, 6 digits, 30 s) while it is pending, to the panel session that started the setup alone (r2-gm-auth-2); that page also offers a new start. A new setup replaces a pending secret. Another panel session of the account never sees the pending key: it is told a setup waits elsewhere and offered a new setup. The binding is in memory and lives with the starting session (K423 (2)), so a restart leaves the key shown to nobody; a password change (which ends the other sessions) also deletes the pending secret in the database, in the password's own statement (K423 (2)). No QR code: the panel has no script, and drawing one would need a new dependency |
| switch on | the present account password again (K423 (2)) and the app's current code of the pending secret, in the session that started the setup | `totp_enabled_at` is written for exactly the secret whose code was checked; the account's sessions of the game end, so the next entry and every lock use 2FA |
| switch off | the present account password and the current code | both columns are cleared; the code is judged by the game's own desk |

**In the game.** The seal desk (`ro_game::item::service::desk`) reads the state itself at every lock and unlock, so a
change here counts at once and no message reaches the player. With 2FA on: exactly the current code (no extra digit
of K194; one step of drift before and after); a code is taken once (RFC 6238 section 5.2: the same or an older step
is wrong); wrong codes count with wrong passwords, in the game and on this page alike (K198 (1)); no seal password is
ever made by a lock. An account may lock with 2FA before it ever had a seal password; after 2FA is switched off it
unlocks with its seal password, and an account with neither is refused ("no item protection password").

**Wrong codes of a pending secret** count in the panel's own limit: five an hour, then it waits (the limit of the
transfer codes, guessed). The pending secret protects nothing yet, so they need not slow the game's desk.

**The key.** `RO_TOTP_KEY` (at least 32 characters, never in a file; [deployment.md](../tools/deployment.md),
"Secrets"). Without it the section says 2FA is not available and the forms refuse; an account that has 2FA on then
cannot lock or unlock (never a fall back to the seal password). A changed key makes every stored secret unreadable.
The seal (`ro_db::totp`): HMAC-SHA256 as a keystream in counter mode, encrypt-then-MAC, tag compared in constant
time.

**Lost phone** (K414 (3)). The page offers no way around the code: switching off needs it. A full GM switches it off in the content editor's 2FA page ([content-editor.md](content-editor.md)) with the player's account name and a reason: the rank is asked again in the write's transaction, the history gets kind 25 with source GM, the GM as the actor and the reason, and the player's sessions of the game end.

**The game login** (K414 (4); [re-p11-a2-followup-CORRECTION-login-2fa.md](../phase-11/re-p11-a2-followup-CORRECTION-login-2fa.md)).
For an account with 2FA on, `/login` answers as always (`type` `success`, the token, the session key and the rest) but
with `redirect: "security"` and our message; the client then shows its 6-digit field and sends `POST /security`
`{code}` with that token as `Authorization`. The session is open from `/login` on but closed for every other endpoint
until `/security` took the account's current code (the game's desk: each code once, wrong codes counted with the item
lock's, K198 waits); the reply is `{type: "success", message}` and no new token: the client goes on with the token
and session key of `/login`. A wrong or used code, a waiting account and a session that waits for no code get the
shared refusal envelope with our text; a code later than 5 minutes ends the session (log in again). A 2FA state that
cannot be read refuses the login (never a login without its code). Without 2FA nothing changes. `send_mail` (the
client's request for a mailed code) is not served: its route is not known, and our TOTP mails nothing. The 2FA answer
carries no `security` key: its official value is not known, and the client shows the plain code field for every value
but `mail`, so a missing one (read as empty) shows it (guessed).

No secret, code or key reaches a log line; the history names the three changes (setup started, switched on, switched
off; `account_event` kinds 23, 24, 25).
