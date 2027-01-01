# Guessed values of Phase 11 BATCH21-K (castle tax history, chat socket binding)

Branch `phase-11/b21-k` (2026-12-31). Rows P11-116, P11-105 and P11-012 of `open-list.md`; what the RE answers
(RE 67fa7689b `docs/phase-11/re-p11-116-cdw-tax-history.md`, RE 93b1b391c `docs/phase-11/sweep-b20-chatquery-pazarbackup.md`,
both on phase-4-item) and the user's K418 leave to us is listed here (R-PROTO-10). It replaces the rows of
`guessed-values-b20j.md` marked so there.

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| A history row's `type` is the text "1" for a withdrawal and "2" for a collection | catalog `castle_tax_window_reply`, `ro_social::clan::castle_tax::{WITHDRAWAL, COLLECTION}`, `game.castle_tax_history.kind` | RE 8d7a520c7: the window reads `type` with GetStringField, shows it and never branches on it, so the values are server-defined | an official recording of the history page |
| A row's `created_at` is the event zone's local minute (`2026-12-31 11:40`; `event_time_zone`, Turkish time by default) | `ro_server::castle_tax::local_minute` | RE 8d7a520c7: the window shows the text verbatim, it parses nothing; a readable local time is ours | the same |
| A row's `value` is the gold's plain decimal text (`1000`, no separators), `character_name` empty for a collection, `clan_name` the clan's name now (empty when no clan row has the id) | `ro_social::clan::castle_tax::row`, `ro_server::castle_tax::row` | RE 8d7a520c7: every field is a text shown as it is; how the official server formats the gold is not known | the same |
| A collection entry is the weekly assignment of the owner's share into the balance, for the owner at that moment; the minute's write into the share not yet assigned is no entry | `ro_db::EventStateRepo::assign_tax` | the balance the window shows grows only weekly (K409 (7)); an entry a minute would be thousands of rows a week | an official recording of the history page across a week's turn |
| The history page lists the newest 50 movements | `ro_game::event::castle_war::tax::HISTORY_PAGE` | the window scrolls a list the RE does not bound | the same recording |
| `stats` and `manage` answers carry an empty `results` | `ro_game::world::event::service::castle_tax` | the RE reads `results` on the history page; the other pages are not read to use it | the same recording |
| The answer carries no `self` key (the J build sent the request's `self`) | catalog `castle_tax_window_reply` | the RE's envelope is `{type, action, message, balance, clan, results}`; nothing reads `self` | the same recording |
| A chat socket bound by the address rule waits while the same character's clan-verified chat socket is connected; a socket bound by a zone admission alone is still replaced by a newer one | `ro_social::chat::registrations` (`verified_holder`) | K418 (2) option (a) names the clan-verified socket; a zone admission alone proves less than the newer socket's own clan-socket candidate | a live reconnect of the official client read on our server (how long a half-open old socket keeps the new one waiting: the Socket.IO ping timeout) |
| A set `RO_CHAT_IDENTITY_KEY` is ignored (warned at the boot) | `ro_server::wiring::start` | RE 93b1b391c: `TKN` is a per-connect value, so a token check would bind nobody (K418 (2) replaces K397 (1)) | none: the decision stands until an RE answer shows a session-derived field |
