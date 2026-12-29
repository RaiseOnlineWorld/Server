# Security review, part A (P9-517)

K277 makes Phase 9 the review phase. P9-517 asks for a security-only review over every surface of all phases. This part
covers the login API (every HTTP route), the web shop, the web panel (accounts, passwords, the protection reset and its
K395 mail), the GM paths (the rule that every GM function checks the account's authority on the server at each call) and
the Lua host. Part B (the game sockets: zone TCP and UDP, chat, clan, `clan_http`, `subevent`, `game_events`, the market)
is a separate review.

Read on `phase-9-ahead` at 3c857d303 (2026-12-28), graph first, then the code path end to end. Every finding below was
confirmed by reading the code; none was tested against a running server.

**Result: no high-severity finding, one medium, fourteen low or informational.** The one medium needs a decision on
limits (asked at 13:00). A fix round the same day closed three small, clear lows with tests (a9bc3bd16): P9-612 (the
cart is charged only at its confirmed total), P9-615 (a closed account refuses no gift and takes no character back) and
P9-619 (a full GM audit queue loses no row). Each finding is a row of `docs/phase-9/open-list.md`, section "Security
review (P9-517)", with its attack and its fix.

## Findings

| Row | Severity | Surface | Finding | Where |
|---|---|---|---|---|
| P9-606 | medium | login API | One account name can be guessed in parallel from many addresses: each address gets 5 free tries and 2 running logins, and past 20 addresses the only brake is a 2 s delay per answer (an IPv6 attacker gets one address per /64). The shared Argon2 queue then fills, so honest logins fail at the same time | `crates/ro-login/src/throttle.rs:4-10,36-53`; `handlers/login.rs:99-104,131-136` |
| P9-607 | low | admin API (GM paths) | A loopback peer runs every admin command (`authority`, `give_item`, `gold`, `kick`, the script reloads, `/logs/tail`) without the token, even when a token is set: any local process, a same-host proxy or a local user can make an account a full GM | `crates/ro-admin/src/guard.rs:197-207`; `lib.rs:10-19` |
| P9-608 | low | admin API | A non-loopback admin bind (opt-in, CIDR-bound) sends the bearer token over plain HTTP | `crates/ro-admin/src/lib.rs:15-16`; `guard.rs:140-150` |
| P9-609 | low | login API | The pre-login secret is counted, never enforced, and its compare is a plain `==` (a recorded decision; the ticket alone grants nothing) | `crates/ro-login/src/handlers/pre_login.rs:44-49`; `pre_login_secret.rs` `fits` |
| P9-610 | low | login API | With auto-register on (off by default), any free name is claimed by its first login, one per address and hour, no global cap | `crates/ro-login/src/handlers/login.rs:340-397`; `config.rs:288` |
| P9-611 | low | web shop | The shop pages send no Content-Security-Policy (the ticket pages do); defence in depth only, every outside text is escaped | `crates/ro-login/src/webshop/mod.rs:318-337` |
| P9-612 | low | web shop | A cart's confirmed total is checked on one content snapshot and charged on a fresh one: a GM price edit between the two steps charges more than the player confirmed | `crates/ro-login/src/webshop/cart_routes.rs:268-276`; `crates/ro-server/src/web_shop.rs:374-400` |
| P9-613 | low | web shop | The gift window's refusals tell whether a character name exists, and the product's limits narrow its nation, class and level (10 tries a minute per account) | `crates/ro-server/src/web_shop/gifts.rs` `recipient` |
| P9-614 | info | web shop | `/ajax/buy` and `/ajax/gift` are not idempotent: a client that retries after an unknown outcome buys twice (by design; the page blocks a double click) | `crates/ro-login/src/webshop/handlers.rs` `buy`; `cart_routes.rs` `gift` |
| P9-615 | low | panel | A banned or closed account keeps its panel session (up to 12 h), and two forms do not ask the account's status: refusing a gift (the giver is refunded) and taking back a character on its way | `crates/ro-login/src/panel/handlers.rs:207-226`; `crates/ro-db/src/repo/cash_shop.rs:382-400`; `character_export.rs:560-585` |
| P9-616 | low | panel | No mail to the owner when the account password is changed or reset by mail, or an address is added: whoever holds a phished password can lock the owner out quietly | `crates/ro-login/src/panel/handlers.rs:615-700`; `panel/email.rs:263-320` |
| P9-617 | low | panel | Registration and "add e-mail" say an address is taken (decided by K309 (2); rate-limited) | `crates/ro-login/src/panel/register.rs:255-283`; `email.rs:281-290` |
| P9-618 | low | panel | Behind a same-host reverse proxy every visitor is 127.0.0.1, so every per-address limit (reset requests, new accounts, wrong-password waits) becomes one shared limit (documented) | `crates/ro-login/src/serve/panel.rs:23-28`; `panel/recovery.rs:55,415-424` |
| P9-619 | low | GM paths | A GM action taken in the instance is missing from the target's GM history when the audit queue is full: the row is dropped with an error log line only | `crates/ro-game/src/instance/gm_panel.rs:39-44` |
| P9-620 | info | GM paths | The game uses the authority copied into the session at `/login`; the GM panel and the admin `authority` command end the session, but a demotion written straight into the database stays in force until the session ends | `crates/ro-game/src/world/session.rs:23-33,66-73`; `zone/tcp_session.rs:169` |

## Checked and sound

**Login API** (`router.rs:22-49`: `/check`, `/pre-login`, `/login`, `/servers`, `/characters`, `/create-character`,
`/select-character`, `/logout`; the admin API `ro-admin/src/server.rs:620-631`):
- Tokens: HS256 only, one key per token kind, constant-time check, expiry checked, unknown claims refused.
- The token's `user_id` must match World's live session; a GM session is bound to its login address.
- The character ticket names the request's own session, and World checks the character's account.
- An unknown name costs the same Argon2 work as a wrong password (no account enumeration).
- A GM from a network not on the list gets the wrong-password answer; new accounts get authority 1, never 0.
- Bodies, headers and timeouts are bounded; plain HTTP is loopback only; no `X-Forwarded-For` is read anywhere.
- No production `unwrap`, no SQL built by hand, no secret in a log.
- The admin guard refuses `Origin`, checks the `Host` against DNS rebinding, the allowed networks and the token in
  constant time; the audit line redacts the arguments.

**Web shop:**
- World checks the session key, the account and that the character is in the game; a GM session answers only at its
  login address; forged keys are rate-limited per address; every call checks the session again.
- Every state change needs the 128-bit page token in a custom header or form field; no CORS layer; frame-deny,
  no-referrer and no-store headers; no request URI is logged.
- Every query is scoped to the session's account; the order secret is an HMAC over the account and the session key; the
  delivery update checks `coalesce(recipient, buyer)`.
- The client never sends a price; quantities are capped; `price > 0` is a database constraint; payment is one
  conditional update in a transaction; cart lines are taken out before paying; gifts lock their rows `FOR UPDATE`.
- Arithmetic checked or saturating (`overflow-checks` on); every outside text is escaped on the server and server
  messages are shown with `textContent`; asset paths are safe; calls are limited per account and per address.

**Web panel:**
- Cookie `__Host-` with HttpOnly, Secure and SameSite=Strict; 256-bit random ids rotated at login; logout removes the
  session on the server; a password change ends every session in the panel and the game and the mailed links.
- Every POST needs an exact `Origin`, a same-origin `Sec-Fetch-Site`, a `Host` check and the session token (constant
  time).
- Argon2id (19 MiB, 2 passes); unknown name, wrong password and closed account take the same work and the same answer;
  every sensitive change asks for the account password again.
- Form ids are bound to the session's account in SQL; transfer codes are 100-bit, stored as SHA-256, 5 wrong codes an
  hour per account.
- Recovery links: 256-bit, stored hashed, single use, 1 h, tied to the password hash they were asked under,
  rate-limited. The K395 warning mail goes out only after the reset is stored.
- Mail: ASCII addresses, control characters refused in the subject, base64 body, TLS mandatory (no header injection).
- All outside text escaped; the content policy allows no script. The content editor is loopback only, full GMs only,
  re-checked on every request.

**GM paths:** every `GmCall` passes `is_full_gm` at `crates/ro-game/src/instance/gm.rs:547` before any branch (a player
who sends one gets an `UnauthorizedGm` violation); World checks the caller again at each forwarded call
(`crates/ro-server/src/gm_panel.rs:190-204`, `gm_window.rs:78`); an authority change re-reads the actor's authority in
the database, never touches the own account or a full GM's, and grants only 1 or 250
(`crates/ro-db/src/repo/authority.rs:74-96`); no check uses a client-sent level; item and gold grants go through the
item core's checked exchange, and the hourly cap per GM uses saturating sums. Neither `ro-login` nor `ro-server` holds an
HTTP client, so no web route can reach the admin port (no SSRF).

**Lua host** (`crates/ro-script`): only cut-down `table`, `string` and `math` are open (no `load`, `require`, `getfenv`,
`os`, `io`, `debug`, `pcall`, coroutines, metatables or string patterns; `string.rep` capped at 4 KiB, `table.sort` at
256 elements; read-only tables; `sandbox(true)`); steps per call and per tick, a tick time budget, a per-call backstop
and memory caps per call and per VM, all validated at start; scripts read copies and push requests that the apply phase
checks again, with every argument range-checked; only `.luau` files with restricted names are loaded, symlinks refused,
size and count capped, our own bytecode only; loading and reload run off the tick, the reload only through the admin API;
no panic path in the callbacks.

## For part B

- The in-game `ServerSendWebShop` and the Action Points and gold payment (`crates/ro-game/src/instance/web_shop.rs`)
  belong to the game sockets.
