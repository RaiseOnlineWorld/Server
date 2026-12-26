# Phase 8, the parts written ahead: what to generate, build and run

Branch `phase-8-ahead`. It holds Tasks 2 to 17, 19 and 34; of 18 the pure part; of 25 the pure part and World's side (the server's starter waits for Phase 7 T4a, G-P8-17); of 20 everything but the machine ban; of 21 everything but what G-P8-56 to 58 name; of 22 the reload, the edits in every load and the content editor (the pages of the game's own panel answer with a line); of 23, 24, 26 and 27 what needs no other phase. **Nothing of it was ever compiled, generated or run (K225).** Work from top to bottom; a step that fails stops the list. Builds and tests go through the test queue.

**The snapshot:** Phase 4 batch 4-D brought the manifest this branch reads (`data/builds/2026-12-04`, made by our own tools), and the main checkout holds its files. Nothing is renewed here any more.

## 0. Before anything

- [ ] Phase 4 is finished, and Phases 5 and 6 are built (K235: Phase 4, then 5, then 6 and later).
- [x] **Answers of the user.** `game/0442`, `game/0443` and `game/0452` are approved (K240 (2), 2026-12-22).
- [ ] Migration numbers: content/0400, game/0440 to 0444, 0451 to 0454. No clash with the branches of Phases 5 to 7 on 2026-12-22. game/0450 (a second `account_event`) was dropped for 0440. The controller gives the final numbers. Phase 5 (K317) brought lower numbers than Phase 8's: a database that ran Phase 8 first applies them after the higher ones; the drill of P9-343 runs before a shared database is upgraded.
- [ ] Merge the newest `phase-4-item`. If a new container of gold or items came in, `economy-check.sh` must know its log rows.

## 1. Generate

The order matters: code uses names that do not exist before.

- [ ] `cargo run -p ro-codegen -- schema`, then compare `catalog/schema.json` with the committed one (keys `refusal`, `never_sent`; the text of `removed`, written by hand).
- [ ] `cargo run -p ro-codegen -- validate`, then `-- generate`. New or changed: `generated/refusals.rs`, `generated/mod.rs`, `matrix.rs`, the facts `HTTP_REFUSAL_LOGIN_WAIT` and `TCP_CLIENT_REPORT_NOTHING_FOUND`, the enum `AccountViolationKind`, two RestartHandshake constants in `packet.rs`, `docs/protocol/`. Task 14 adds six refused control messages and 14 refused calls of the player controller; Task 19 sets `E106F975E` and `B9C2B9E` to implemented, Task 21 thirteen calls of the GM panel and four answers, and refuses `Server_GetSpecificCommandStatus`. The fifth round: 25 more refused requests, and 15 other records become implemented (Tasks 20, 21, 24 and 27).
- [ ] `cargo check -p ro-util -p ro-protocol`. This writes `Cargo.lock`: new members `ro-bench`, `ro-build-diff`; `ipnet` (ro-util), `sha2` (ro-db, build of ro-server), `metrics` (ro-login, ro-server), `md-5` (ro-login), `futures` (ro-game), `ro-util` (ro-social), `proptest` (tests of ro-social and ro-login). No package is new to the workspace.
- The GM window (K240 (4)): 30 records become `implemented` in `matrix.rs`; meanings in `rpcs.rs`, `structs.rs` and `docs/protocol/`. One new query for `.sqlx`: `drop_slots` in `ro-content/src/overrides/window/rows.rs`.
- Jail and transfer (K245): `JailEscape`, `Client_UpdatePunishment`, `Client_TeleportBlockStatusRep` become `implemented`. New queries in `ro-db`: `jail.rs`, `character_export.rs`; changed: `character.rs` (three).
- `/playerinfo` (Task 35): six calls of the player controller, the struct `PlayerEquipmentInfoData` and three enums, copied word for word from `phase-4/build-17-login`, there `impl = "none"`: **at the join keep `implemented`**. The layer of 2026-12-04 has no number for them, so the calls work only with the layer of 2026-12-17; `validate` reports six times "no index", as for the beacon calls. Their two lines in `[[unnamed]]` are gone. Counts at the join: `legacy_udp/full.rs` (17 new calls there, these six among them). Changed queries: three of `character.rs`. Every `CharacterSnapshot` and `CharacterRow` written out in the branches of Phases 5 to 7 needs `hides_equipment_info`.
- **The join with `phase-4-item` 9f121d597** (2026-12-23): the shop's orders of Phase 4 (a premium and each free piece an order of its own, K256 (3)) and the kept lines of Phase 8 Task 12 (`game.cash_shop_order_item`) are one: each order gets its own lines (`write_lines` in `ro-db/src/repo/cash_shop.rs`, the same rule in the backfill of game/0441). New or changed queries: `write_lines`, `refuse_gift` (a premium goes back with its pieces), `orders`, `wallet` (`shop_box.rs`), the purchase's gift count, `deliver_order` (`item_pg.rs`). `HASH` is `product[/item][;lines]`. The monitor's upkeep thread is `monitor::Upkeep` now (`tests/metrics_upkeep.rs` uses it). `Client_GetServerTime` and the jail's times follow `server_utc_offset_hours` (`ServerZone`).
- [ ] `cargo run -p ro-codegen -- check`.
- [ ] On a scratch database: all migrations, then `scripts/sqlx-prepare.ps1` for `.sqlx`. New or changed queries in `ro-db`: `content.rs`, `rights.rs`, `save_trial.rs`, `account_event.rs`, `account_hardware.rs`, `account_panel.rs`, `seal_reset.rs`, `cash_shop.rs`, `settings.rs`; `content_edit.rs`, `authority.rs`; in `ro-content`: `load/edits.rs`. Until then `ro-db` does not build offline.

## 2. The snapshot

- [ ] `cargo run -p ro-import -- check-mappings`.

## 3. Compile

- [ ] `ro-util`, `ro-protocol`, `ro-net-tcp`, `ro-net-ue`, `ro-db`, `ro-content`, `ro-game`, `ro-social`, `ro-login`, `ro-admin`, `ro-server`, then the tools `ro-codegen`, `ro-import`, `ro-ramtables`, `ro-build-diff`, `ro-bench`. Then clippy and fmt over the workspace, `cargo deny check`.

Most doubtful: `ro-server/src/logging/day_cap.rs` (writer bounds), `outage.rs` and `maintenance.rs` (`Send` of boxed futures), `ro-login/src/panel/handlers.rs` and `serve/panel.rs`, `ro-content/src/navmesh` (captured lifetimes), `violation_policy/{crowd,ledger}.rs` (returned iterators), `ro-import/src/extract/class_start.rs` and `diff/tables.rs` (closures), `ro-ramtables/src/schema_pages.rs`, `tools/ro-bench/src/{player,zone}.rs`. Of the second round: `ro-content/src/{snapshot,load}.rs`, `ro-game/src/instance/{content,policy}.rs`, `world/admission.rs` (`LeaveReport` is no longer `Copy`), `zone/udp_join/receive.rs`, `zone/endpoint_tcp/connection.rs`, `ro-server/src/{content_reload,violation_config,kick_log}.rs`, `ro-content/src/load/edits.rs` (the macro `lay!` writes into the rows of `query!`) and `overrides/sieve.rs`, `ro-game/src/instance/policy/watch.rs`, `world/faults.rs`. Of the fourth: `ro-content/src/overrides/store.rs`, `ro-login/src/panel/editor/` (long `format!` texts), `ro-server/src/{content_editor,gm_panel,gm_audit}.rs`, `ro-game/src/gm/{forward,server_command}.rs`. `Cargo.lock`: `jiff` in ro-content.

## 4. Tests, in this order

Every new test has to be seen red once (R-TEST-1). Nobody has seen one of them.

**First of all `ro-game::gm_phase3` `gate`** (nobody but a full GM uses a GM function, K240 (5)). To see it red, take the check out of `on_gm_calls` once.

- [ ] Category guard (new binaries are in `.config/nextest.toml` and `ci.md`).
- [ ] `quick`: first `ro-util`, `ro-db` (unit), `ro-codegen::{implementation_matrix,layering,diff,legacy_tcp}`, `ro-protocol::refusals`, `ro-net-tcp::hostile`, `ro-net-ue::{hostile,handshake,channels}`; then `ro-content` (navmesh, overrides), `ro-game::{endpoint,refusals,nav,tick,persist,save,world,anti_dupe,bank,gm,transfer,shop,combat,udp_join,remote_actors}`, `ro-social`, `ro-login::{api,panel}`, `ro-admin`, `ro-server::{config,network,firewall,monitoring,wire_dump}`, `ro-build-diff`, `ro-ramtables::pages`. After the first run set the counts of the hostile tests close to the printed ones.
- [ ] `codegen`, `golden`, `deny`.
- [ ] `db`: `ro-db::{roles,phase8_tables,content_build,bank_repo}`, `ro-content::load`, then `ro-server::{maintenance,crash_safety,content_editor,boot,wiring}`, `ro-import::report`. A failed `ro-db::roles` leaves three roles `ro_roletest_…` in the test cluster.
- [ ] `heavy` (after step 2), then `full` once: `ro-bench::scenarios`, `ro-import::build_diff`.

## 5. The navigation mesh

- [ ] `dotnet run --project tools/ro-uexport/src/RoUexport -c Release -- navmesh --build 2026-12-04 --only Dorion --out tmp/navmesh-try`; look at the numbers named in the report of Task 9; then all levels without `--only` and `--out`.
- [ ] Commit `data/navmesh/2026-12-04`. Over 50 MB: tell the user first. `NavMeshFullTests` fails until the files are there.
- **Before it is wired into the monsters (Task 18):** the instances use none of it today, and `scripts/release.sh` does not pack the folder yet.

**It needs the client's old paks. If no copy of them is found, the meshes come from the new client.**

## 6. The development server

- [ ] Backup, migrations, `ro-import import` (the stamp asks for it), start. `boot:` must show no warning about the import.
- [ ] Log in with the real client: login, zone change, chat, shop. `ro_zone_udp_dropped_total{reason="rate_limited"}`, `ro_zone_udp_panics_total` and `ro_social_chat_panics_total` stay 0, `ro_source_refused_total` too.
- [ ] The content editor at `http://localhost:9132`: change a potion's weight, look at it in the game, take it back.
- [ ] The game's own GM window: load an item, change its damage, save; change a skill's mana and watch a second client's tooltip; take both back in the browser. Save a page without a change: it must say "Nothing was changed" (rounded numbers would show here).
- [ ] Exile Island: open a channel of zone 5500; send a test player there for 10 minutes; log out and in; buy the scroll; click the gate before and after the time ([jail.md](jail.md)).
- [ ] A character to a second account by the page `/panel/transfer`, and back again ([character-transfer.md](character-transfer.md)).
- [ ] The panel in a browser at `http://localhost:9250` ([web-panel.md](web-panel.md), set-up).
- [ ] `reload_content` while somebody fights and somebody has a shop open; then an ordinary GM account online for a minute: no `unauthorized_gm` line, nobody disconnected.
- [ ] A day of play on a copy with `economy-check.sh` where Linux is at hand (step 7).

## 7. Linux, first on a virtual machine

- [ ] CI `all`.
- [ ] `bash -n` passed for every script; nothing else of them ever ran. [deployment.md](../tools/deployment.md), "A new machine", from step 1: roles, rights (`grants.sql` knows the four new tables), firewall (the panel's row included), journal, services.
- [ ] `backup.sh full`, `hourly`, a restore on another machine, the drills of `database-operations.md`.
- [ ] `deploy.sh run <id> --dry-run`, a real run, one broken off in each phase, and one with `--expected-change`.
- [ ] `economy-check.sh` against a restored copy.
- [ ] The monitoring files with `promtool`, `amtool`, `alloy validate`, then one alarm on purpose.

## 8. Measure

- [ ] `ro-bench` in a release build on Linux, each scenario twice; first `growth --scenario combat --players 125,250,500`. Fill L1 to L4 and L8 of the plan.
- [ ] `ro-build-diff --from 2026-12-04 --to 2026-12-04`: time and memory; it must report nothing.

## What must be known before the next parts are wired

1. **A GM's edit** ([content-editor.md](content-editor.md)) writes its rows, loads with `load_content_in` inside its own transaction (repeatable read) and calls `ContentHandle::replace` **after the commit**. It commits only when `Content::edits.set_aside` is empty: the load itself never fails for an edit.
2. **Before `highest_step` goes above `correct`:** one week of reading the lines "held back".
3. **Before the live server's first start: `RO_HARDWARE_KEY`** (made once, kept offline; without it no machine is noted) and `RO_PRELOGIN_SALT`; and **`RO_GM_NETWORKS`** in `server.env`, else no GM can log in ([deployment.md](../tools/deployment.md)).
4. Before the next push: `docs/phase-8/re-anticheat.md` leaves the repository (K233 (2)).
