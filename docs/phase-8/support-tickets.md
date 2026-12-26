# Support tickets (K301 (3), K308 (6))

A player opens a support ticket from the game and reads the answers there; a full GM lists, reads, answers and closes the tickets in the GM area of the web panel (the content editor). Tables: [`../data/tables/support_ticket.md`](../data/tables/support_ticket.md).

## 1. What the client does

- The support button (main menu, `support` icons) opens **`WebTicketSystem`**, an embedded browser window exactly like the web shop's (`ShopWebInterface`, `docs/phase-9/re-p9-static-batch10.md` P8-T1). The ticket text is written and read in the web page; no game record carries it, and no chat command opens a ticket.
- The window builds its address like the shop's: a base from `GetURLToBrowserByType(<ticket type>)` and the query `?sessionKey={sessionKey}&user_id={userID}` (`docs/phase-9/re-p9-static-batch13.md` (1)). **The base host and path are not clear text in the client**: a live read settles them (open question 1 below).
- `TicketSystemGame` (in the same folder) is the game's own window of the same tickets, over the clan socket's `clan-tickets` event: it lists the account's tickets, shows one and sends another message to it, but cannot open one (section 8; `re-clan-tickets.md`).

## 2. The player's pages

Served by the login listener beside the web shop (`ro_login::webshop`, module `tickets`), at a configured place:

| Setting | Default | Meaning |
|---|---|---|
| `support_ticket_host` | empty: the shop's host (`web_shop_host`) | the host name the client's ticket address names; the hosts file sends it here like the shop's, and the login's certificate must hold it |
| `support_ticket_path` | `/support` | the path the pages begin with; `/` only on a host of their own |

On a host of their own every path belongs to the pages (the shop is not served there); on the shop's host only the paths under the configured one. The pages are served only while the shop is (`web_shop_dir` set): they share its session.

| Path (under the place) | What |
|---|---|
| `` and `/` (GET) | the account's tickets, the newest change first; a ticket with a GM's answer or close the player has not looked at is marked new |
| `/new` (GET, POST) | the form of a new ticket: subject and text |
| `/view?id=` (GET) | one ticket with its messages, the form of another message and the close button; looking at it clears its mark |
| `/reply`, `/close` (POST) | another message; the close |

**Session.** The shop's: the first open names the login session and its account (`sessionKey` or the shop's `session_key`, and `user_id`); World checks that the session is live, of that account, and that its character is in the game. The page then carries the shop's page token of the session in every link and form, and every request checks the session again. The token is random, never sent by a browser on its own and never logged, so a form without the token of a live session changes nothing (it is also the guard against forged forms).

**Pages.** Server-written HTML without any script, Turkish by default and English with `lang=en`, as the shop. Every text from outside is escaped; the content policy allows the pages' style file and forms to themselves only, and no frame.

## 3. The GMs' pages

In the content editor (`ro_login::panel::editor`, module `tickets`): `/editor/tickets` (the list by state, the tickets no GM has looked at first, 50 a page), `/editor/ticket?id=` (one ticket), `/editor/ticket/answer`, `/editor/ticket/close`. The editor's locks hold: loopback only (an SSH tunnel), the game account's password, **a full GM checked in the database at every request** (K240 (5)), a form's origin and token. Every answer and close writes a `game.account_event` row of the ticket's account (kind `GmCommand`, source `Gm`, the GM as actor, detail `support ticket <n> answered` or `closed`) in the same transaction as the change: no answer without its audit line. The text is never in it.

## 4. Rules

- A player reaches only the tickets of its own account; another's is "no such ticket", for reading and writing alike.
- At most 3 tickets of an account that are not closed and 10 messages of a player in an hour, the first message of a ticket included (guessed, `guessed-values.md`). Both are counted under a lock of the account's row, so two requests at once cannot both pass.
- A message has 1 to 2000 characters (guessed), without control characters but the line end and the tab; line ends are made `\n` and blanks around it removed.
- A player's message makes the ticket open (waiting for a GM) again; a GM's answer makes it answered. A closed ticket takes no message and is not opened again: the player opens a new one.
- The text of a ticket is personal data: no log line, no error and no `Debug` output carries it (`TicketBody`, `TicketMessage`).
- The pages are web requests, never the tick: they read and write the database directly (K171).

## 5. The badge count: not sent

The plan was to push `Client_UpdateClientTicketCount(NewTicketCount)` (social component) with the count of the account's tickets with an unread answer. **It is not built**, because the RE disagrees on what the record carries:

- Phase 4 Task 34 read the client's native body: it stores the value as `NativePlayerState.LuckyDrawTicketCount`, the lucky draw's tickets (`docs/phase-4/re-character-services.md`); the catalog record says so and keeps it with the lucky draw (phase 7, K207 (3)).
- The Phase 9 batch 13 pass found no widget that reads it and leans to "unread support answers" from the name only, as an inference.

Sending the support count through it would show as the player's lucky draw tickets. Under R-PROTO-1/2 the record stays as the catalog has it, and `game.support_ticket.player_unread` (with `ro_db::support_ticket::PgSupportTickets::unread`) waits for the answer. Until then the player sees the mark on the list of the ticket window.

## 6. Open questions

| # | Question | What settles it |
|---|---|---|
| 1 | The base host and path of `GetURLToBrowserByType(<ticket type>)` | a live read of the `ShopWebInterface` URL while the ticket window is open (needs live, K308 (9)) |
| 2 | Whether `Client_UpdateClientTicketCount` is the support badge or the lucky draw's ticket count | a live read of the badge, or the native body read again; then the user |
| 3 | The official categories, limits and message length | none known: our own, guessed |

## 7. Tests

`crates/ro-db/tests/support_ticket.rs` (db): the store's rules, the audit lines, what the tables refuse, two opens at once. `crates/ro-login/tests/api/support_tickets.rs` (quick): the player's pages. `crates/ro-login/tests/panel/editor_tickets.rs` (quick): the GMs' pages.

## 8. The game's own window (`clan-tickets`, P9-224)

The window `TicketSystemGame` of the client asks over the clan socket (`docs/phase-8/re-clan-tickets.md`): `list` when it opens, `detail` when a ticket is clicked, `reply` with the typed text. The server answers with the clan socket's `message` (`event` `clan-tickets`, `self` as asked) from the same store as the web pages:

- **Who.** The account of the clan socket's verified character, never a key of the client; a socket without one is a violation and gets no answer. Another account's ticket is "no such ticket".
- **What.** The list (the account's tickets, the last changed first: number, state, category as the subject, time opened), one ticket's messages (a GM's marked `admin`, which the window puts on the GM's side; reading clears the ticket's mark as on the web page), and another message (the store's rules: a closed ticket takes none, the hourly limit, 1 to 2000 characters). After a stored message the client asks for the messages again.
- **Not here.** The window opens no ticket (the client has no such request), closes none, and has no GM side: the GMs answer in the content editor (section 3), every answer audited there.
- **Refusals** are told with the clan socket's top `notice-message` banner in our own text, in Turkish and English (question P8-TICKET-1); the texts are in `guessed-values.md`.
- **Where.** `ro_social::tickets` (the socket side, over the trait `TicketDesk`) and `ro_server::ticket_desk` (the desk over `ro_login::support::TicketStore`). Each request is one database call when the window asks, never the tick (K171). Tests: `crates/ro-social/tests/clan_tickets.rs` (quick, the socket end to end with a fake desk), the unit tests of `ro_social::tickets` and `ro_server::ticket_desk`.
