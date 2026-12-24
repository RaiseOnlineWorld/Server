# P9 static loop — batch 13 (2026-12-24): P8-T1 ticket follow-ups

Two follow-ups to P8-T1 (re-p9-static-batch10). Both are partially settled statically; the exact
remainders need a live read (the ticket URL is not clear-text in the dump, and the count badge is a
different widget).

## (1) The exact URL `WebTicketSystem` opens
`WebTicketSystem` builds its URL exactly like the web shop: the embedded **`ShopWebInterface`** (CEF)
is fed a base URL from **`GetURLToBrowserByType(<ticketType>)`** and the widget appends the query
**`?sessionKey={sessionKey}&user_id={userID}`** (same `sessionKey` + `OnInterfaceEvent`/
`OnUrlChangedEvent` bridge as the shop). So the **query shape is `?sessionKey=&user_id=`** (confirmed
from the widget's `sessionKey` string + the ShopWebInterface binding).

**The clear-text base host/path is NOT recoverable statically this pass:** the widget BP holds no
literal URL (it calls `GetURLToBrowserByType`), and a Ghidra string search for `ticket` / `support` /
`riseonlineworld` returns **zero** — the URL-by-type strings are not clear-text in the unpacked dump
(obfuscated / in a protected section; `GetURLToBrowserByType` itself wasn't resolvable at the L6
address in this Ghidra program). For reference the shop's type-4 base is `shop.riseonlineworld.com`
(B9/L6 `re-premium.md`); the ticket type returns an analogous support/ticket base.
**What settles the exact host/path:** a live read of the `ShopWebInterface` URL field while the ticket
window is open (or a live `GetURLToBrowserByType(ticketType)` call) — one in-world read. The query
(`?sessionKey=&user_id=`) is already known.

## (2) Meaning of `NewTicketCount` in `Client_UpdateClientTicketCount(NewTicketCount)`
**Not pinned from the ticket widgets.** Neither `WebTicketSystem` nor `TicketSystemGame` reads
`Client_UpdateClientTicketCount` in its bytecode, and the SDK `TicketCount` at +0x18 belongs to
`LuckyDrawParticipantInfo` (unrelated — lucky-draw tickets). So the counter drives a **separate badge
widget** (a top-menu / notification element), not the ticket window itself. Its exact semantics
("tickets with an unread answer" vs "open tickets") therefore can't be read from these two widgets.
The naming — `Client_Update…Count` (a server→client push) of a `NewTicketCount` — **leans to "new /
unread-answer tickets"** (a notification badge the server increments when a support reply arrives),
but that is inference, not proven. **What settles it:** kismet of the badge widget that binds
`Client_UpdateClientTicketCount` (a broader widget sweep for the binding), or a capture of the value
changing when a ticket gets a reply vs when one is opened.

Evidence: kismet of `WebTicketSystem`/`TicketSystemGame` + SDK header + Ghidra string search
(build-17). Game data; no network addresses / player data / keys.
