# Forum work packages, group 1: items (2026-12-29)

What the official forum facts of Part 1 of `docs/research/guide/forum-2026-12-29.md` changed in the server, with the
user's choices K411 (decision log, 2026-12-29). Every value keeps its source: `F n` =
`forum.riseonlineworld.com/konular/<slug>.<n>/`, read 2026-12-29, in our own words.

## Built

| Package | What the server does now | Source | Where |
|---|---|---|---|
| WP-1.1 | An accessory degrade gives **two** pieces of the grade below: the item becomes the lower grade in its slot (same serial), a second piece takes the first free inventory slot (new serial, same duration, flag and test-shop mark, closed rune sockets) and is told with `ClientReceiveLoot`. A degrade without a free slot is refused with `UpgradeEmptySlotNeeded` before the roll (guessed). Only Epic (class 3) and Unique (class 34) at +4 and +5 can go down: the other six degrade chances are deleted (content 1000), so those degrades are refused (`NoUpgrade::Rate`) | F 21292 / F 21293 (2025-06-05) | `ro-game` `item::become_item` (`Upgrade::second_piece`), `upgrade::{accessory, wire, mod}` |
| WP-1.2 | `content.upgrade_rate`: to +2 and +3 Certain for every quality; with the Arcana Scroll Certain to +5 (Common +6); the refinement 100 %; every refined step 25 %, 50 % with the Lucky Charm; every enchant 100 %. 412 rows `observed`, 470 still `guessed` | F 11848 / F 11847 (chart of patch 4.0.0, 2022-12-28), F 20468 / F 20484 (2024-07-19, edited 2026-10-05) | content 1000; `docs/data/tables/upgrade_rate.md` §7f |
| WP-1.2 | A failed accessory upgrade destroys the item: guessed → official | F 17975 (2023-06-01) | `upgrade::accessory` (unchanged behaviour), register `docs/phase-3/guessed-values.md` |
| K411 (4) | The non-certain anvil cells keep the HDKO numbers in the official order of the chart: a cell below Certain is never 100 %, a lower category of a step never above a higher one. Moved: Common +4 and +5 95 %, Common +6 80 % (Rare's HDKO values of the same steps), Unique +6 39.6 % (held at the Epic Medium). Guessed | K411 (4) | content 1000, `upgrade_rate.md` §7f |
| WP-1.4 | Locking and unlocking an item need an active premium, checked before the password and again when the desk answers; free of charge | F 17945 (2025-04-01) | `ro-game` `item::service::protect` |
| WP-1.4, K411 (5), K412 (2) | **The 2FA lock code.** `game.account` keeps an encrypted TOTP secret and its enable time (game 1003). The owner sets it up in the account web panel (account password; the key shown as text and an `otpauth://` link; the first right code switches it on and ends the account's game sessions; switching off asks the account password and the current code). Once on, `Server_ProtectItem` takes the account's current 6-digit code instead of the seal password: one step of drift, a code taken once, wrong codes counted with wrong passwords (K198), no seal password ever made by a 2FA lock; an unlock of an account with neither 2FA nor a seal password is refused by the desk. The login asks no code. The key: `RO_TOTP_KEY` | F 17945 (2025-04-01) | `ro_db::totp`, `ro_db` `account_panel::two_factor`, `ro-game` `item::service::{two_factor, desk, protect}`, `ro_login::panel::two_factor`, `ro_server::account_panel::two_factor`; [web-panel.md](../phase-8/web-panel.md) section 10 |
| K414 (2), (3) | The 2FA account event kinds 23 to 25 are approved. A full GM switches a player's 2FA off in the content editor (lost phone) with a reason: rank asked again in the write's transaction, kind 25 with source GM, the GM and the reason in the player's history, the player's sessions of the game end | user 2026-12-30 | `ro_db` `account_panel::two_factor::gm_disable_two_factor`, `ro_login::{gm_two_factor, panel::editor::two_factor}`, `ro_server::account_panel::GmTwoFactorBridge` |
| K414 (4) | **The 2FA code at the game login.** For an account with 2FA on, `/login` answers `redirect: "security"` with the usual token and session key and keeps the session closed; `POST /security {code}` with that token as `Authorization` opens it once the game's desk took the current code (each code once, K198 waits); no new token. A late code (5 minutes, guessed) ends the session; an unreadable 2FA state refuses the login. Catalog: endpoint `security`, `http.login.redirect_security` and our texts | RE A2 correction (7ea0a8f37, build 2026-12-23 kismet) | `ro_login::{two_factor, handlers::security}`, `ro_server::account_panel::LoginTwoFactorBridge` |
| WP-1.5 | The Renewal Scroll re-rolls every filled shoulder socket, whatever their number; refused only when none holds a rune | F 30935 (2026-08-08) | `ro-game` `item::rune` |
| WP-1.3 | Item recovery: the list holds the newest 100 entries; only rows kept in the current month are served (the month starts at the daily reset of the 1st, guessed hour); stackable items are never kept; a claim pays its gold and the item lands in the Auction House box (`market_claim` reason 8 `Recovered`) in the same database transaction, the market re-reads the box. Thrown-away items: schema proposal (source 3), not built | F 31073 (2026-10-29), PN 6.1.0 | `ro_game::item_recovery`, `ro_db` `recoverable_item`, `ro_server::item_recovery`, `docs/data/tables/recoverable_item.md` |
| K411 (6) | The 2023 rare-stone boss chances as research values (guessed): 15 bosses get a slot at position 12 naming the client's tier pool (15001 S+A .. 15005 D), 18 stone weights set to the forum's shares. Not placed: the Hagard, Narungard and kingdom-Wyvern rows (no such boss list in 17.x), the S+A split of pool 15001 | F 17981 / F 17980 (2023-06-01) | content 1002, `docs/phase-11/rare-stone-boss-chances.md` |

## Kept by decision (no change)

| K411 | The server keeps | The forum says | Why |
|---|---|---|---|
| (1) | Rune fees of the client function `getRuneCostByItemTable` (`rune_fee`): Common insert/remove 1 M, Unique socket 100 M | F 31118 (2026-11-04): 2 M and 85 M | the user chose the client |
| (2) | Refined step fees of the client function (`upgrade_cost`): Epic 250,000, Unique 500,000 | F 20468: 100,000 / 200,000 (text unchanged since 2024) | the user chose the client |
| (3) | Bonus limits of the client's `BONUS_MAXLIMIT` (`content.bonus_max_limit`) on the five rows that differ (XP 500, attack vs monsters 40, defence vs all monsters 30, BP per kill 50, gathering XP 100) | F 31008 (edited 2026-12-25) | the user chose the client |
| (7) | The Strength enchant on the Priest Radiant pieces, as the client function `upgrade_enchant_scroll` offers it | F 18694: HP only | the user chose the client |

## Built after the user's approvals (K412, 2026-12-29)

| K412 | What the server does now | Where |
|---|---|---|
| (1) | A thrown-away item (the player's delete) is kept for the item recovery as source 3 and bought back for a flat 1,000,000 gold into the Auction House box; stackables, test-shop items and items with an end are not kept | game 1001; `ro_game::item_recovery::thrown`, `item::inbound` delete path, `ro_server::item_recovery` |
| (2) | Two-factor authentication: the account web panel sets up a TOTP secret (sealed at rest with `RO_TOTP_KEY`), verifies a code to switch it on and asks the code to switch it off; once on, `Server_ProtectItem` takes the current 6-digit code instead of the seal password (one step of drift, each code once) | game 1003; `ro_db::totp`, `ro_db` `account_panel::two_factor`, `ro_game::item::service::{desk, two_factor}`, `ro_login::panel::two_factor`, `ro-server` config and wiring |
| (3) | The New Year pool of broken items: a failure on the way to +7 or higher of a Common/Rare/Epic/Unique item during the event pools its +1 form; the Christmas Present Box gives the oldest pooled item on 10 of 100 rolls, else a Christmas Stocking (the box confirmed by K414 (1)) | game 1004 `game.event_broken_item`; `ro_game::broken_pool`, `ro_content::UpgradeTable::first_grade` |
| (4) | A stone drawn from pool 15001 is S or A half and half: S 1667/1667/1666, A 1000 each (a group has 10,000 cells) | content 1002 (extended in place, never applied before) |

## Changed in documents only

- (23) The New Year pool of broken +7 items includes Common (F 31188, the 2027 text): `docs/data/new-year-event.md`
  section 3 (built with K412 (3)).

## Not built: needs the user or RE

- K414 (4): `send_mail` (the client's request for a mailed code) is not served: the RE names no route for it, and our
  TOTP mails nothing.
- RE-1.3: whether the official degrade answer sends the second piece as one more record (ours: `ClientReceiveLoot`).
- The anvil chart for gathering tools: not in F 11848; the tool rows keep the start values.
- A fresh database gets no rare-stone slot until `ro-import copy-drops` reads the research register files (Rust work,
  proposed).
- 2FA: changing `RO_TOTP_KEY` makes stored secrets unreadable (no re-seal tool). (A GM path for a lost phone and
  the event kinds 23-25 came with K414 (2), (3).)
