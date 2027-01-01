# Guessed values of Phase 11 BATCH19-H (client-expected record shapes)

Branch `phase-11/b19-shapes` (2026-12-31). The comparison is in `b19-client-expected-shapes.md`; what it leaves to us
is listed here (R-PROTO-10).

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| Every entry of a party board page carries `seek_open` = the entry's own state (1 it leads a party and looks for members, 2 it looks for a party) | `ro_social::companions::entry_json`, filled by `ro_server::companions::board_entry` from `ro_game::social::finder::Entry::state` | the BP read of 2026-12-23 lists `seek_open` among the keys `SekkingParty` reads for the list, but not on which object or what it does with it; the own state of `party_seek_state` is the one meaning the key has | an official recording of the party board list (`party-message {action: "list"}`) |
| `clan-bank {action: "get"}` is answered with `gold` (the Clan Bank's coins, text) and `is_premium` (1 while the Clan Premium runs) at the top level, `type` `success`, `message` empty | `ro_social::clan::bank_log::header`, catalog `clan_bank_info_reply` | the first BP read names `gold` and `is_premium` in `CBL_FillInfo` (the window's header, label "Clan Premium: None/Active"); RE `e4d362403` names the `get` page but not what it carries | an official recording of the Clan Bank log window |
| A row of the Clan Bank log for coins carries `amount` 0, one for an item `gold` "0" | `ro_social::clan::bank_log::row` | each row reads both keys; a move is either coins or an item | the same recording |
| The log sends the newest 100 moves, found within the newest 1,000 diary entries | `ro_server::clans` (`BANK_LOG_ROWS`, `BANK_LOG_PAGES`) | ours: the window's own limit and paging are not read | the same recording |
| Every member may read the Clan Bank log | `ro_server::clans::ClanDesk::read_bank_log` | who may open the window is not read; the bank takes deposits from every member | the same recording |
