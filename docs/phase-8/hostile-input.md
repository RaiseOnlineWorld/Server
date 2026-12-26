# What a stranger can send, and what it may cost

Every byte the server reads from somebody who has not logged in (Phase 8 Task 34). Three things must hold for each surface: no input ends a task the server cannot run without (`crates/ro-server/src/tasks.rs`), nothing grows without a bound, and the next client is served.

Values are the defaults of 2026-12-22. "Isolated" means the bytes are worked on in a task of their own, so a panic would cost that connection only.

| Surface | Read in | Memory at most | Time at most | Log lines | Tests |
|---|---|---|---|---|---|
| Login and shop, TLS handshake | isolated | rustls' handshake buffers; 2,048 places (4 N of one address) | 10 s | `debug`; a full address or listener one line a minute | `ro-login::api` (`hostile`), `ro-login::tls` |
| Login HTTP: head, body, JSON | isolated | 64 KiB each way, body 16 KiB, JSON 128 levels | head 10 s, request 10 s, a stalled write 10 s | one line a minute for each reason | `ro-login::api` (`hostile`, `limits`) |
| Shop pages, calls, design files | isolated | as above; a file in chunks; 1,536 places | as above | none for a refused session | `ro-login::api` (`hostile`, `webshop`) |
| Side services: TLS, request head | isolated | read ahead 16 KiB, then 64 KiB of buffer; 1,024 places of a listener (12,000 in production), a share for each address | TLS 10 s, head 10 s, a stalled write 30 s | `debug` | `ro-social::hardening` (`hostile`) |
| Socket.IO: frames, packets, events | isolated | a message 16 KiB, no attachments, 128 answers waiting | connect 45 s, a missing pong 45 s | `debug`; the library's `error` lines are off | `ro-social::hardening` (`hostile`) |
| Chat events of an unbound socket | the chat task, shared; a panic costs the event | 20 events a second and socket into a queue of 1,024 | - | `debug` | `ro-social` unit, `hardening` |
| Zone TCP: frames before the nonce | isolated | one frame of 4,096 bytes | 3 s | one line a minute for each violation, of all strangers together | `ro-net-tcp::hostile`, `ro-game::endpoint` (`hostile`) |
| Zone TCP: first message after the nonce | isolated | the same; an envelope inflates to 4,096 bytes at most; 64 login options | 3 s | the same | the same |
| Zone UDP without a link | the socket task; a panic costs the datagram | none: a cookie, no state | one HMAC | `debug` | `ro-net-ue::hostile`, `::handshake` |
| Zone UDP link in its login | the socket task; a panic costs the link | 16 KiB of waiting bunches a link, 4,096 links, a share for each address; 512 messages a bunch | 30 s; 64 login options | one line a minute for each violation | `ro-net-ue::hostile`, `ro-game::endpoint` (`hostile`) |
| Account web panel (Task 12; off without its row): its listener, pages and the account's forms | isolated | as the login's, 1,024 places of its own, half the share of an address; 10 N requests in 10 s; 10,000 sessions, 5 an account | as the login's | see `web-panel.md` | `ro-login::panel` (`forged`, `hostile`: `the_account_pages_survive_hostile_input`, `the_panel_listener_survives_hostile_requests`: bytes that are no whole request from a client that closes its side at once, for the listener's own refusals; 12 whole requests with odd paths asked as a browser asks, with `Connection: close` and no half-close, each answered with a status line and no server error) |
| Panel: registration, forgotten password, e-mail address (K308 (7), (8)) | isolated | as the panel's; a password check counts at the login's throttle | as the login's | see `web-panel.md` | `ro-login::panel` (`hostile`: `registration_and_email_survive_hostile_input`) |
| Panel: transfer page (K245 (1)) | isolated | as the panel's | as the login's | see `character-transfer.md` | `ro-login::panel` (`hostile`: `the_transfer_page_survives_hostile_input`) |
| Ticket web window beside the shop (K308 (6)) | isolated | as the shop's | as the shop's | none for a refused token | `ro-login::api` (`support_tickets`: `the_ticket_window_survives_hostile_input`) |
| Admin port (loopback only) | isolated, a thread of its own | body 64 KiB, 64 connections, WebSocket frame 4 KiB | head, body, write 10 s | at powers of two | `ro-admin::admin` (`hostile`) |

The generated cases use proptest with its fixed ChaCha seed and no regression files, so every run sees the same input. Each generated test counts what it reached and fails when it reached too little. The panel's tests send every case twice, from a stranger (each from an address of its own, so the login's per-address wait does not hide the handlers) and from a logged-in session with its form token; they check that no answer is a server error, that every answer carries the content policy, that no sent text comes back unescaped, that a stranger asks for no change, and that a browser of its own logs in afterwards.

**World's queue** is shared by all logins. Session lookups that a stranger can cause (shop pages, clan and chat sockets, tokens of the login API) take at most an eighth of it (`WorldHandle::look_up`), and each address has a limit of its own in front.
