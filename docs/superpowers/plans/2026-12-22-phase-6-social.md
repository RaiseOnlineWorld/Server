# Phase 6 — Social: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development to run this plan task by task. Each task's steps use checkboxes (`- [ ]`).

**Goal:** players group, form clans, keep friends and trade through stalls and the marketplace, on the real client, with no way to duplicate an item, gold or a point.

**Architecture:** the party lives in World (Phase 5 core). Clans, friends, the party finder and the market each get one owning actor in `ro-game::social`; zone instances hold read-only projections that the actors push as messages. `ro-social` stays a transport crate: it decodes Socket.IO events and calls traits that `ro-server` wires to the actors. Everything the market moves goes through database escrow and waits in the seller's or buyer's "My Orders" box until that player collects it.

**Tech stack:** Rust, tokio, sqlx on PostgreSQL, the catalog with `ro-codegen`, Socket.IO in `ro-social`. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md` §8 (World), §10 (messages), §11.4 (anti-dupe), §17 (phase exits).

**Branch:** `phase-6-social`, from `main` after Phase 5 is accepted. Code is written before that, unbuilt, on branches of its own: see "Written ahead (K225)".

**Binding sources (R-PROC-1), named in every subagent prompt:**
- `docs/rules/code-and-architecture-rules.md`
- `docs/brainstorm/2026-12-06-decision-log.md` (K27, K46, K59, K101, K113, K126, K128, K135, K145, K171, K189, K193, K195, K207, K213, K214, K215, K216–K228)
- the spec above, and `docs/superpowers/plans/2026-12-06-roadmap.md` (Phase 6)
- `docs/superpowers/plans/future-phase-row-coverage.md`
- `docs/phase-6/re-party.md` (Q8, Q9), `re-clan.md`, `re-friends.md`, `re-market.md`, `re-mail.md`
- `docs/phase-4/re-blueprint-server-bodies.md` (server bodies of party, chat, clan, stall), `docs/phase-4/re-premium.md`
- `docs/phase-3/formulas-progression-loot.md`

## Global Constraints

- **Protocol:** catalog first, then `ro-codegen`; generated code is never edited by hand; no magic numbers (R-PROTO-4/5). A field with an unresolved meaning is not coded (R-PROTO-1/2). The entity writes its own packet (R-PROTO-6). Decoding never panics and never trusts the client (R-PROTO-7). Each message gets a golden where a capture exists, a round trip and a malformed-input test (R-PROTO-8). No replay (R-PROTO-9). A guessed value is registered (R-PROTO-10).
- **Architecture:** nothing awaits in the tick (R-ARCH-1); state changes only in apply (R-ARCH-2); no shared mutable state (R-ARCH-3); dependencies point one way: `ro-social` does not import `ro-game`, only `ro-server` ties them (R-ARCH-5); the server decides (R-ARCH-6); clock and random source are injected (R-ARCH-8).
- **Items, gold, points:** every change goes through `item::txn` or the records of Task 15 and Task 12: lock, commit, apply, with the economy log in the same transaction (R-ARCH-7). Money is `i64`, checked. An unknown commit outcome is never retried: the acting player is disconnected and loads the stored state (K145).
- **Memory first (K171):** membership, clans and listings are read from memory. The database is written only for a durable change, never per event.
- **Rust and tests:** no `unwrap` in production code; files around 500 lines; TDD red first, no soft skip, a vacuum guard on every test, no arbitrary tolerance. Every anti-dupe guard gets a mutation check.
- **Tables:** proposals below; approval is separate (K27, K46). The controller gives out every migration number.
- **Process:** one worktree per task under `.superpowers/wt/p6-*`; builds and tests only through the test queue; CI `quick,db,golden,codegen,deny` per merge, `heavy` as well when a merge touches the import, a mapping or a migration, `all,full` every fifth merge (K117); graph queried before grepping and updated after each merge; questions through the controller (K43); docs and comments in English (K42).
- **Lua (K226 (2)):** scripts read a player's party and clan through the host API of Phase 5 Task 4. No script changes a clan, a listing or a balance; that stays in the Rust transactions.
- **Security:** `session_key`, socket nonces, the client's compiled constants, player names and addresses never reach a log line, fixture or document. Fixtures made from captures are scrubbed.

## Review Focus

Five failures the requirements do not spell out. Each has a test in the owning task.

1. **Two buyers, one listing, two instances.** Both see the last piece. Expected: exactly one commit; the other gets `Item_Already_Sold` and keeps the gold. Task 15, `two_buyers_race_for_the_last_piece`.
2. **A purchase whose commit outcome is unknown.** The listing must be neither sold again nor returned to the seller before the database was read. Task 15, `unknown_purchase_outcome_freezes_the_listing_until_reread`.
3. **A leaver keeps the benefits.** A player kicked during a zone transfer still holds the old party or clan projection and earns shared experience, chat or bonuses. Tasks 4 and 6, `kick_during_transfer_reaches_the_new_instance`, `a_kick_between_projection_and_admission_is_not_lost`.
4. **A clan donation and a disband at the same moment.** The gold must land in the clan or stay with the player. A refused donation stays with the player; one that committed first keeps the clan from ending (K273 (4)). Task 12, `a_donation_racing_a_disband_lands_on_one_side`.
5. **A chat socket that speaks for another player** behind the same address (G-P6-08). Task 5, `a_housemate_socket_cannot_speak_as_the_other_player`.

## What exists and what is new

| Area | Exists | New in this phase |
|---|---|---|
| Party | Phase 5 core (below); formulas `loot::gold::{eligible, party_coin_drop}`, `loot::owner` modes; `party_id` and `player_party_id` fields | sharing, notices, roll, finder, damage meter, party casts, zones |
| Clan | `ro-social::clan` stub (`handshake_login` with `clan: null`, empty `get-server`, `get-members`, `buffs`); `player_clan_id` in the TCP records | everything else; a start template with a clan stays refused at boot (K101) |
| Friends, block | `pmBlock` handled on the client side; `World::subscribe_presence` | friend list, status, trade block flag |
| Chat | Say, Yell, Global, Whisper; party, clan, alliance only logged (K126) | those three, binding rule, channels, `/who` |
| Market | `ro-social::auction` stub; generated `MerchantProxyLiteCRep` | stall, orders, escrow, box |
| Item core | `ItemTxn`, `TradeRecord`, `push_trade`, `PersistJob::Barrier`, `AntiDupeSim` | escrow containers, `MarketRecord` |

**Ownership (the point the brief asks to settle).** One server process holds everything.

| State | Owner | Durable | Seen by instances and sockets as |
|---|---|---|---|
| Party, invitations | World (Phase 5) | no; a party ends when the process ends | `PartyUpdate` message, projection in the instance |
| Party target | World, beside the `PartyBook`; set through `PartyPort`, removed with the party or the target | no | `InstanceInput::Party` |
| Clan, members, applications, bank, cape | `ClanActor` | yes, commit before the answer | `ClanUpdate` message, projection |
| Friends | `FriendActor` | yes | reply and `FriendUpdate` |
| Party finder | `FinderActor` | no | reply only |
| Listings, orders, boxes | `MarketActor`, the only writer | yes, escrow in the database | reply, `MarketUpdate`, stall actors in the zone |
| A player's gold and bag | the player's instance, as today | yes | unchanged |

An actor never touches a player's gold or bag. It asks the player's instance to build the transaction, or answers the instance's reservation. Both ways are in Task 4.

**No mail (docs/phase-6/re-mail.md).** The client text (C5 below) sends players to **My Orders**: "First, you need to get the products from the My Orders section." So sold money, bought items, and unsold or cancelled items wait in that box and are collected by hand. Rewards of later phases do not use this table: Phase 7 keeps them in `game.pending_reward`, which delivers them by itself. The reasons here are only: sold, bought, cancelled, expired, clan refund. The official texts call the same place the auction Inbox, where the player presses Take (F 31075). The client's box shows market entries only and its record has no reason field (P6-R7), so the two stores stay apart. Our `reason` column is for the audit and is never sent.

**Party interface.** There is one definition: Phase 5 plan, Task 7, "Interfaces (produces)" (`PartyId`, `PartyMember`, `PartyCommand`, `PartyUpdate`, `PartyCause`, `PartyInput`, `PartyView`, `PartyBook`, `PartyPort`, `WorldHandle::{party_command, subscribe_party, party_of}`, `Instance::party_of`). It is not copied here. Code written ahead takes that text as the interface until Phase 5 merges. `PartyMember` carries `vitals`, and `PartyCommand` has `Refresh`, `Vitals` and `Resync`. This phase relies on these points of it:
- An instance sends through `PartyPort` without waiting and gets `InstanceInput::Party(PartyInput)`. An instance never calls the async handle and never listens to the broadcast.
- `subscribe_party` is for services outside the tick: the chat service, the finder, the channel placement. One that gets `Lagged` asks `party_of` again for its members. (An instance uses `Resync`.)
- A member whose connection broke keeps the place for 60 seconds (K223 (3)).

This phase adds one command and one update beside them, in Task 4: `PartyCommand::SetTarget(Option<ActorId>)` and `PartyInput::Target`. The other types stay as they are. Party size, nation and invitation time are Phase 5 decisions.

**Also consumed from Phase 5:** `game_day(now, reset_minute_utc)` with the setting `daily_reset_minute_utc` = 1140 (22:00 Turkish time, K219 (5); its T13). A game day carries the **Turkish calendar date on which it starts**: the monthly reset of day 1 is therefore at 22:00 on the 1st. Phase 5 builds no `PointChange`: Task 12 here builds it, and Phases 7 and 8 consume it.

**Client texts this plan relies on.** Read from the client's Blueprint assets, `zendecoded/Content/MMO/Blueprints/UserInterface/<asset>.uexp` in the prototype directory (asset dump of 2026-12-04). Task 2 copies the table to `docs/phase-6/client-texts.md` and checks it against the current build.

| No | Asset | Text key | Text |
|---|---|---|---|
| C1 | `ClanSystem/ClanCreate` | `47A17AE14B7C364631D62E863D4B4ED2` | Create (1.000.000 gold ) |
| C2 | `ClanSystem/ClanCreate` | `DCBE23054686D48EB7FD1AB1D95EB950` | Between 3 and 21 letters. |
| C3 | `ChatBlockList/ChatBlockList` | `245277AB42F31B1100A5DDB7DEAD06F8` | You can add a maximum of 50 users. (kinds in the same asset: all chats, private msg, trade, party, duel, Merchant) |
| C4 | `PartySekking/SekkingParty` | read by Task 2 | (Max 40 characters), in the title field |
| C5 | `OfflineStore/AuctionHouse` | `2110DF7F45D40877E3E184BD04C8FB2F` | First, you need to get the products from the My Orders section. |
| C6 | `OfflineStore/AuctionHouse` | `D42D5A294ADA1DC17303689EC61F62FC` | Tax price(2%) won't be received. Are you sure? |
| C7 | `OfflineStore/AuctionHouse` | `EF2AF55A49FA2AFF054645B605E3FA39` | You will pay a ({2}%) tax price. Are you sure? (`{2}` is a parameter, not the number) |
| C8 | `SellingPazar/SellingPazar` | `F395F09C43ED91C8F15CAD9FED211F80` | Hire an NPC to sell your items for a small tax rate. |
| C9 | `SellingPazar/SellingPazar` | `1084B8744BAAE012C9C5038D17DD8DE5` | You cannot put items for more than 2.100.000.000 |
| C10 | `SellingPazar/SellingPazar` | `01306D4C48AEAFC11364F5B3D34581D2` | You can't have the same items with different prices on your merchant. |
| C11 | `SellingPazar/BuyingPazar` | `2F7247BE48FE70F3751AD19ECE5E1126` | There is a character around, try a different place. |
| C12 | `PartySekking/SekkingParty` | `4BAACDC5433BDAB030D869A664541E1D` | You cannot use this function. Because you are already in a party! |
| C13 | `ClanSystem/Buildings/ClanBluildingShop` | `86D681E2416C891767C744993B022E16` stands beside it | Only clan leader can buy items from the clan shop. Purchased items are added to the Warehouse. |
| C14 | `ClanSystem/Buildings/ClanBluildingBuy` | read by Task 2 | Your donation will be added to your clan's warehouse. You can't get your materials back. |
| C15 | `ClanSystem/ClanManage` | read by Task 2 | the list of rights: Accept / Reject Clan Requests; Change Member Roles; Change Clan Message & Description; Clan Bank - Deposit Items; Clan Bank - Withdraw Items; Warehouse - Deposit Items; Warehouse - Withdraw Items; Clan Buildings Upgrade / Repair / Stop Construction; Rally For Clan Boss; Change Clan Name / Symbol / Cloak; Disband Clan; Change Title; All Chat |

**Public rules this plan uses** (`docs/research/web/2026-12-22-open-rules.md`; ruling 14: an official text replaces a guess, a guide text stays `guessed`, a player report changes nothing alone). **K220 (4): rows of the player guide never enter the repository**, neither as import data, seed, migration nor fixture. One value rests on it and is marked `guessed`: the shared 10-hour drop limit of the player helper (Task 7). `PN` = official patch note, `F` = official forum thread.

| Rule | Value | Source |
|---|---|---|
| Market tax | 3 %, out of the **seller's** income, in the marketplace; **as built: 2 % at a hired merchant** (`GameShopTax` 2.0 in the official recording of 2026-12-22; Phase 6 close audit C-10, P9-435) | PN 9.5.0, official and newer than the client's fixed text (C6 says 2 %); payer: a player's sale that came to exactly 97 %. The client only shows a rate (`GameShopTax` in the stall setup, `GameAHTax` in the confirm prompt C7); no client body takes anything from the buyer (P6-R7) |
| Sell orders | Elite 8, Farm, XP and Battle 16, Craft 20; Complete 15; none 8, the old general limit | F 31075; official shop; none: PN 4.3.0, guessed for today |
| Buy orders | Farm, XP, Battle and Craft 16; none with Elite | F 31075 |
| Order time | 48 h with Craft and Complete, otherwise 24 h | official shop; PN 4.3.0 |
| Hired merchant | 24 h with Craft, Battle, Farm or XP; 8 h with Elite or none | PN 14.0.0 |
| Marketplace | purchase only in Dorion, not on channel 10; search from 3 letters; selling from level 40 | F 31075, F 20464, PN 3.1.1 (old). PN 9.5.0 (21 August 2024) says 3 letters and is newer than F 20464 (16 July 2024): ruling 14 gives **3** |
| Stall spacing | 3 m | PN 4.3.0 |
| Clan members | 30, and up to 24 more by the Main Hall (54 at level 12) | PN 5.0.4, F 31129 |
| Clan ally | one; both leaders agree; same nation; not during castle war; a week's wait after leaving | PN 12.0.0, 12.0.1 |
| Removed member | gets 50 % of the donations back, as far as the clan's balance reaches, the rest is lost (K227 (1)); who leaves by choice gets nothing | F 17977 |
| Clan Bank (items) | clan grade 3 **and** an active Clan Premium; everybody deposits, only leader and assistants withdraw; nothing bound or protected goes in | F 31205, PN 17.0.0 (newer than our client), K227 (2). 160 slots. PN 17.0.0 names coins too, with a balance of their own, and opens it with a "Storage" tab that our build does not have |
| Clan Premium | 30 days for 10,000 Rise Cash of the **clan's** balance; only the leader buys; +20 % experience, +5 % gold, +5 battle points; one free race change; bought in the clan shop (PN 17.0.0); an animated clan name | F 31205 |
| Box owner | a party or player needs 5 % of the damage | PN 7.0.1 |
| Party drop bonus | the average of the members' drop bonuses, on every map | PN 12.0.0 |
| Action points | a player kill gives 8, divided by the members in range; monthly reset | PN 11.0.3, 12.0.0 |

**Two stores, not one (C14, C15).** The client keeps the **Warehouse** (building 13: building materials, given for good) apart from the **Clan Bank** (items that leader and assistants take out again). F 31205 names the Clan Bank as what needs grade 3 and Clan Premium. K227 (2) says "warehouse". If that condition stood on the material Warehouse, no clan could ever fulfil it: grade 3 is Main Hall 5, and every hall level already costs materials that come out of the Warehouse. So this plan puts the condition on the Clan Bank and leaves the Warehouse open; question U12 asks the user to confirm.

Phase 5 also shares kill credit with members in range. This phase does not write that rule a second time.

## Tables proposed

**For the user's approval, in plain words.** 17 new tables, 1 new column, 1 changed rule; nothing is removed or renamed.

| What | Why |
|---|---|
| `game.clan` | one row per clan: name, nation, notice, cape, ally, its money and points, and until when its Clan Premium runs |
| `game.clan_member` | who is in which clan, with which rank, and how much each has donated |
| `game.clan_application` | open requests to join |
| `game.clan_log` | the clan's diary: who donated, bought, joined or was removed |
| `game.clan_building` | the level of each clan building and when an upgrade ends |
| `game.clan_material` | the building materials in the clan's Warehouse: which one and how many |
| `game.character_friend` | friend lists |
| `game.market_stall` | hired merchants, so that they stand again after a restart |
| `game.market_listing` | goods for sale and buy orders |
| `game.market_claim` | the "My Orders" box: sold money, bought or returned goods waiting for the player |
| `game.chat_report` | reports of players about chat |
| `content.clan_cape` | capes with price and bonus, from the client |
| `content.clan_building` | the 15 buildings: number, name, highest level |
| `content.clan_building_requirement` | which building must stand before which |
| `content.clan_building_level` | cost and time of each level, Aarvad and Galantis |
| `content.clan_building_material` | materials of each level, for building and repair |
| `content.clan_building_effect` | what each level gives (members, slots, bonuses) |
| new column `game.character.action_points_reset_day` | the day the monthly reset of the action points last reached this character |
| changed rule of `game.inventory_slot` | two more places an item can lie in: goods on sale (100) and the "My Orders" box (101). The check that limits the slot numbers is replaced; existing rows stay valid |

**Asked later, with the Clan Bank (Task 12c):** the place 103 for items of a clan. An item there belongs to a clan and not to a character, so `game.inventory_slot` needs a new column `clan_id`, a changed owner check and a unique key `(clan_id, container, slot_number)`.

Names follow `docs/data/tables/`. Each gets its own table document in the task that creates it: Task 3, and Task 12b for the six of the buildings. All ids are `bigint` identity unless noted; `character_id` references `game.character`; every foreign key is `ON DELETE RESTRICT`.

| Table | Columns | Keys | Reason |
|---|---|---|---|
| `game.clan` | `clan_id` integer identity, `name`, `nation`, `type_flag` (`EClanTypeFlag`), `grade`, `notice`, `description`, `symbol`, `application_type`, `minimum_level`, `minimum_points`, `leader_character_id`, `cape_id` null, `alliance_parent_clan_id` null, `alliance_left_at` null, `gold`, `battle_points`, `cash`, `action_points`, `premium_ends_at` null, `premium_nation_change_used` boolean, `created_at`, `name_changed_at` null, `disbanded_at` null | PK; unique `lower(name)` where not disbanded; unique leader where not disbanded; balances ≥ 0 | the clan and its balances. `battle_points` is what the code calls loyalty and the client national points |
| `game.clan_member` | `character_id`, `clan_id`, `authority` (`ECLANYETKI`), `joined_at`, `donated_gold`, `donated_battle_points`, `donated_cash`, `donated_action_points` | PK `character_id` (one clan per character); index `clan_id` | roster, rights and donation totals |
| `game.clan_application` | `clan_application_id`, `clan_id`, `character_id`, `created_at` | PK; unique `(clan_id, character_id)` | join requests; joining any clan deletes all of the character's rows |
| `game.clan_log` | `clan_log_id`, `clan_id`, `character_id` null, `event_kind`, `currency_kind` null, `delta` null, `balance_after` null, `happened_at` | PK; index `(clan_id, happened_at)` | audit of the bank and the client's `clan-logs` |
| `game.clan_building` | `clan_id`, `building_id`, `level`, `upgrade_ends_at` null | PK `(clan_id, building_id)` | K220 (3), Task 12b. `bonus_ends_at` and `bonus_available_at` follow when the length of a bonus is known |
| `game.clan_material` | `clan_id`, `item_id`, `amount` | PK `(clan_id, item_id)`; amount > 0 | the Warehouse. The client's record is entry, item and amount, without runes, flags or durability (RE 7-28), and a donation never comes back (C14): a count is enough and no item keeps a serial there |
| `content.clan_building`, `content.clan_building_requirement` | building: `building_id`, `name_protean`, `name_lunaskar`, `maximum_level`; requirement: `building_id`, `level`, `required_building_id`, `required_level` | PK `building_id`; PK `(building_id, level, required_building_id)` | the client's `DT_ClanBuildingInfo` (227 rows), checked against the prerequisites of `01-clan-buildings.csv` |
| `content.clan_building_level`, `content.clan_building_material`, `content.clan_building_effect` | level: `cost_version` smallint (1 Aarvad, 2 Galantis), `building_id`, `level`, `gold`, `battle_points`, `blueprints`, `upgrade_seconds`; material: `cost_version`, `building_id`, `level`, `is_repair`, `item_id`, `amount`; effect: `building_id`, `level`, `effect_kind`, `value` | PK `(cost_version, building_id, level)`; PK `(cost_version, building_id, level, is_repair, item_id)`; PK `(building_id, level, effect_kind)` | K220 (3): the official table (F 31129) of `docs/research/web/tables/01-*`. **Seconds**, because the first levels take 1, 6 and 12 of them. Both official versions are stored, a setting picks one: Aarvad (K227 (3)) |
| `game.character_friend` | `character_id`, `friend_character_id`, `created_at` | PK both; check different; stored as two rows in one transaction | friend list |
| `game.market_listing` | `market_listing_id`, `character_id`, `kind` (`EPazarOpType`), `stall_character_id` null (the hired stall it lies in; empty for a marketplace order), `item_id`, `unit_price`, `amount_left`, `item_serial` null, `escrow_gold`, `rune_filter` null, `listed_at`, `expires_at` null | PK; unique `item_serial`; index `(kind, item_id)`, `(character_id)`; check: a sale has a serial and no gold, a buy order has gold = `unit_price * amount_left` and no serial; `stall_character_id` references `game.market_stall` and equals `character_id` | sell and buy orders, and the lines of a hired stall. `EPazarOpType` has one value for a buy stall and a buy order, so the parent tells them apart |
| `game.market_stall` | `character_id`, `zone_id`, `channel` smallint, `position_x`, `position_y`, `position_z`, `yaw`, `title`, `opened_at`, `closes_at` | PK `character_id`; check `channel >= 1` | a hired-merchant stall that survives a restart |
| `game.market_claim` | `market_claim_id`, `character_id`, `reason`, `item_serial` null, `gold`, `market_listing_id` null (no foreign key: the listing is gone by then), `created_at` | PK; unique `item_serial`; index `character_id`; check: exactly one of item and gold | the My Orders box |
| `game.chat_report` | `chat_report_id`, `reporter_character_id`, `target_character_id`, `title`, `body`, `created_at` | PK; index `created_at` | `ReportPMChat` |
| `game.character` (new column, additive) | `action_points_reset_day` date null | – | the game day of the last action point reset (Task 18) |
| `content.clan_cape` | `cape_id`, `required_grade`, `price`, `pay_type`, `bonus` (the bonus fields per nation and class, as the client's table has them) | PK; price ≥ 0 | imported from the client's `DT_CloakSkinBonusTable` (87 rows), not guessed |

**Change that is not purely additive, asked separately:**
- `game.inventory_slot`: two server-only containers, 100 MarketEscrow (slots 0–127: the highest order limit, 20, plus every line a merchant window holds; Task 2 reads that number and the check is set to the sum if it is larger) and 101 MarketClaim (slots 0–255). 102 is Phase 7's, 103 the Clan Bank's. Only the slot check changes; the owner check already fits, because both belong to a character. An escrowed item still has exactly one place, the deferred key of `item_instance` holds, and the serial registry keeps working; the expiry sweep needs the actor's own part (Task 15). The character load skips containers of 100 and above. The numbers are not values of the client's `ELogTimingProcessSourceType`: they get a server-side enum `ServerContainer` in the catalog (R-PROTO-5).

**Additions without a schema change:**
- `game.economy_log` (its reasons and counterpart kinds are catalog enums without a database check): reasons `MarketListed`, `MarketReturned`, `MarketBought`, `MarketSold`, `MarketCollected`, `MarketExpired`, `MarketTax`, `ClanCreated`, `ClanDonated`, `ClanMaterialDonated`, `ClanSpent`, `ClanRefund`, `ClanDisbanded`, later `ClanBankMoved`; a sale at an attended stall is a trade row with counterpart `Market`; counterpart kinds `Market` and `Clan`.
- `content.mechanic_setting` rows: clan creation cost 1,000,000 (C1), clan name 3–21 letters (C2), finder title 40 characters (C4); from the table of public rules: market tax 3 %, sell and buy order counts, order hours, merchant hours, stall spacing 3 m, clan members 30, ally wait 7 days, refund 50 %, damage share 5 %; `season_reset_day_of_month` = 1, owned by Task 18; `clan_building_cost_version` = 1 (K227 (3)); Clan Premium price 10,000, 30 days, 20 %, 5 %, 5 (F 31205); Clan Bank grade 3; guessed: clan creation level, box capacity. `LootPartyDropAverageOn` changes from 0 to 1 (PN 12.0.0).

## Dependency map

| Task | Needs | Main files | Shared with |
|---|---|---|---|
| T1 carry-in | – | docs, catalog tags | T2 (catalog) |
| T2 review, vocabulary | T1 | `catalog/` | all |
| T3 tables, repositories | T2 | `migrations/`, `ro-db/src/repo/{clan,friend,market}` | – |
| T4 actors, projections | T1, T3 | `ro-game/src/social/`, `instance/input.rs`, `ro-server/src/wiring/` | all code tasks |
| T5 chat | T4 | `ro-social/src/chat/` | T14, T19 |
| T6 sharing | T4 | `progression/`, `loot/`, `instance/loot/` | T7 |
| T7 party extras | T4 | `ro-game/src/party/` | T6, T9 |
| T7b party and clan skills | T7, T12 (clan part) | `magic/`, `buff/` | – |
| T8 finder | T4 (its socket line is in T11) | `social/finder.rs` | – |
| T9 damage meter | T4 | `party/meter.rs`, `instance/combat.rs` | T7 |
| T10 clan core | T4 | `social/clan/`, `zone/clan.rs` | T11–T13 |
| T11 clan service | T5, T8, T10 | `ro-social/src/clan/` | T12, T13, T18 |
| T12 clan economy | T10, T11, T15 (box) | `social/clan/bank.rs`, `repo/clan/bank.rs`, `item/txn.rs`, the character save | T15 (economy log, `item/txn.rs`; T15 merges first) |
| T12b clan buildings, Warehouse | T12 | `social/clan/{building,material}.rs` | T13 |
| T12c Clan Premium, Clan Bank | T12, T12b (grade) | `social/clan/{premium,item_bank}.rs` | – |
| T13 cape, alliance | T10, T11, T12 | `social/clan/{cape,alliance}.rs` | T12 (bank) |
| T14 friends, status | T4 | `social/friend.rs`, `ro-social/src/chat/` | T5, T19 |
| T15 market core | T3, T4 | `social/market/`, `persist/queue/market.rs` | – |
| T16a attended stall, viewing | T15 | `ro-game/src/stall/{mod,open,view,buy,wire}.rs` | T16b |
| T16b hired merchant, buy stall, box window | T15, T16a | `ro-game/src/stall/{offline,buy_stall,collect}.rs` | T17 |
| T17 marketplace | T5, T15 | `ro-social/src/auction/`, `zone/market.rs` | T16 |
| T18 action points, travel | T4, T12 (the point part of the save), T11 for the socket line | `ro-game/src/player/`, `teleport/` | – |
| T19 moderation | T3, T4 | `gm/`, `player/punishment.rs`, `ro-social/src/chat/` | T5, T14 |
| T20–T22 | all | tests, docs | – |

**Waves**

| Wave | In parallel |
|---|---|
| 0 | T1 → T2; the peer list goes out on day one |
| 1 | T3 → T4; T5 starts its catalog and binding part beside them |
| 2 | T5, T6, T8, T10, T14, T15, T19 (merge order in `ro-social/src/chat/`: T5, T14, T19) |
| 3 | T7, T11, T16a |
| 4 | T9, T12, T16b, T17 (T16b merges before T17) |
| 5 | T7b, T12b, T13, T18 |
| 6 | T12c |
| 7 | T20 → T21 → T22 |

## Written ahead (K225)

Until Phase 4 is finished: no cargo, no `ro-codegen` run, no test, no boot. The working rules are `.superpowers/sdd/ahead/BRIEF.md`. Branch `phase-6/<task>`, commits `wip(unbuilt):`, never merged before stage B. Shared places (`MechanicKey` and its lists, `effect.rs`, `instance/tick.rs`, `wiring.rs`, the gap lists) are not edited; what they need goes into the task's report. Tests are written with exact values.

**Stage B, for every task:** generate, build, show each test red by stubbing the code it proves, then green (mutation check for every test written in stage A), review, CI, merge. A step below that says CI, `ro-codegen`, simulation, boot or "commit `feat`" is stage B.

| Task | Write now (stage A) | Build and prove later (stage B), and what it waits for |
|---|---|---|
| T1 | – | all of it: needs Phase 5's closing scan |
| T2 | catalog sources, `client-texts.md` | generated code and round trips |
| T3 | table pages, migrations, repositories, memory twins and their tests; migrations are applied only after the approval | the PostgreSQL tests, `.sqlx` |
| T4 | the ports, inputs, records and actor skeletons in new files, tests of versions and reservations | the arms in `input.rs` and `tick.rs`; the `wiring.rs` split, after Phase 4's last merge |
| T5 | audiences, routing, TCP side; both binding variants behind the one function | the binding variant is chosen by the answer to R1 |
| T6 | `party/share.rs`: gold split, receiver, experience split | the hooks in loot and progression; needs Phase 5's owner |
| T7 | target, depot, status and list-target encoders | cast hooks; needs Phase 5 T7 |
| T7b | the list of skills and the effects that need no shared file | needs Phase 4's skill matrix (its Task 38) |
| T8, T9 | finder actor, meter and tests | RPC and combat hooks |
| T10, T11 | commands, rights, name rules, router, service trait | end-to-end over sockets; messages with unknown fields wait for R2 |
| T12 | `PointChange`, the relative save in new functions, bank and refund logic | the change of `save_snapshot`, `item/txn.rs` and the save queue, after Phase 4 |
| T12b | import, costs, upgrade logic, material store | import run (`heavy`) |
| T12c | premium state, bonuses, expiry | the purchase message and the bank's messages wait for R9, R10 |
| T13 | cape import and purchase, alliance rules | `NPC_C` copy, late joiner in the instance |
| T14, T19 | friends actor; punishments reader, report | hooks in chat, trade and login |
| T15 | records, rules, reservations, SQL, simulation steps | the 100,000-step simulation, faults, mutation checks |
| T16, T17 | stall states, wire, marketplace query and limits | spawn and observers; filling a buy stall waits for R7 |
| T18 | reset rule, kill points | merge after T12 |
| T20–T22 | the live list | all of it |

Order to start now: **T2 and T3; then T4; then T15, T10, T12 and T5 beside each other; T6's pure part, T9, T12b's import, T13's cape and T19 at any time.**

A task that waits for a peer answer starts with the parts that do not need it. If the answer is still missing at its merge, the row stays open, listed and refused with a log line; it is not guessed into code (R-PROTO-1).

---

## Wave 0 — baseline

### Task 1: carry-in from Phase 5 and the row baseline

**Files:**
- Modify: this plan (interface block, coverage table), `docs/superpowers/plans/future-phase-row-coverage.md`, `docs/phase-1/gap-list.md`, phase tags in `catalog/`
- Create: `docs/phase-6/carry-in.md` (the list, with the owning task of each entry). **Not created** (Phase 6 close audit A-3/D-6, P9-407): superseded by the closing scan; the guard `no_skill_waits_for_party_or_clan` was written in Phase 7 Task 1 (`tools/ro-skill-matrix/tests/matrix.rs`).

**Interfaces:** Consumes the Phase 5 gate report and closing scan. Produces the final row list that Task 21 checks.

- [ ] Read the Phase 5 closing scan (K215). Give every missing row, open gap and deferred test a task here, and write it into that task's step list.
- [ ] Check the tags: no `NPC_C` copy in phase 6 except the cape row (K207 (4)), the seven ranking rows in phase 7, both `Client_ClanCapeSkinUpdate` rows in phase 6, `character_helper_set_target` in phase 6, `SendClientActionPointsChange` in phase 4 (built by Phase 4 T28). Re-tag `Client_AtanPlayerNotify` from 7 to 6.
- [ ] Count by script against the merged catalog. Today's count, with the open Phase 4 branches laid over it: **131 own rows**, and 13 more consumed from Phase 5. Correct the coverage table if the merged catalog says otherwise, and rerun `future-phase-row-coverage.md`.
- [ ] Check the 13 party-core rows below against the matrix. Each must be implemented and tested. One that is not comes into Task 7.
- [ ] Compare the party interface of Phase 5 Task 7 with the merged code and with the code written ahead here; correct the latter.
- [ ] Take in every row of the skill matrix (K224) that waits for a party or a clan: the list goes to Task 7b.
- [ ] Confirm which of these Phase 3 refusals Phase 5 already lifted: `PartyWarp` skills, party buffs, `Blood Sacrifice` on a member, type 9 party stealth. The rest are Task 7.
- [ ] Commit `docs: Phase 6 carry-in and row baseline`.

**Party-core rows consumed from Phase 5 (13):** `party_invite`, `party_invite_accept`, `party_invite_decline`, `party_leave`, `party_disband`, `party_kick_member`, `party_change_leader`, `party_membership_set`, `ClinetSendPartFrame`, `ClinetSendInsertPartFrame`, `ClinetRemovePartFrame`, `ClinetStatePartyInvite`, `ClinetPartyInviteUI`.

### Task 2: enum and struct review, socket vocabulary (K124)

**Files:**
- Modify: `catalog/enums/rise/*.toml`, `catalog/udp/structs.toml`, `catalog/udp/rpcs/*.toml`, `catalog/socketio/events.toml`, generated code through `ro-codegen`
- Test: `crates/ro-protocol/tests/` round trips of every new struct

**Interfaces:** Produces the generated types used below: `MMOPartyFrame`, `FindPartyInfo`, `SeekingPartyFilter`, `PartyMemberDamageState`, `ClanMembersStructClinetInfo`, `ClansDataStruct`, `ClanBuffBonuses`, `FriendInfo`, `PazarSlotInfo`, `PazarAIinfo`, `PazarPreview`, `ServerListInfo`, and the clan, auction and finder socket events.

- [ ] Resolve the array element types the catalog still marks unknown, from the SDK: party frames, finder results, friend list, clan members, stall items, server list.
- [ ] Review the enums against the SDK: `ECLANYETKI`, `EClanTypeFlag`, `EPazarOpType`, `MerchantState`, `EMerchantStatementOpcodes`, `EAuctionHouseErrorCode`, `EFindPartyType`, `EPointResetType`, `ELootErrorCodes`, `EPlayerStateMessageType`, `EPunishmentTypes`, `EMessageType`.
- [ ] Enter the clan socket vocabulary: client events with the keys of P6-R2 as `verified` (static), names without keys and every payload inside the server's `message` as `guessed`: `create-clan`, `update-clan`, `get-clan`, `get-clans`, `join-clan`, `get-requests`, `quit-clan`, `update-member`, `invite`, `store`, `get-clan-balances`, `deposit`, `building`, `building-upgrade`, `get-building-levels`, `get-warehouse`, `clan-logs`, `clan-capes`, `alliance`, `guild-boss`, `party-seek`, `friends`, `clan_name_change`, `clan-tickets`, `buy-market-blacklist`, `item-failed-pool`, `character-shortcuts`, `nation-change`. Give each a phase; these are new rows, counted apart from the 131. Seen in recorded sessions, so `verified` by capture (`docs/phase-7/re-daily.md`, "Socket mining"): `get-server`, `get-members`, `buffs`, `friends` (`invite`, `list`), `update-member`, `quit-clan`, `teleport-event {action: 'servers', self: 'gate'}`, `buy-market-blacklist`, `shout-iteminfo`, `shout-monsterinfo`, `notice-message`, the chat and the auction events, and the `handshake_login` keys. Fixtures are shapes with invented values: the logs hold names, ids, keys and addresses.
- [ ] Tag what is not this phase, and record it in the coverage document: `guild-boss` to Phase 7 Task 11c; `lucky`, `lucky-message` to Phase 7 Task 30b; `clan-tickets` (the support tickets of the game, RE 7-26) to Phase 8 Task 21; `spin-message` to Phase 7 Task 28; the king events to Phase 7 Task 26; `building`, `get-building-levels`, `get-warehouse` to Task 12b (K220 (3)). `item-failed-pool`, `character-shortcuts` and `nation-change` go to Task 11 here; what stays unproven goes on to Phase 8 T23.
- [ ] Read from the client: the number of lines a merchant window holds (container 100), and the asset key of C14 and C15.
- [ ] Add the server-side enum `ServerContainer` (100 MarketEscrow, 101 MarketClaim, 102 EventStake for Phase 7, 103 ClanBank).
- [ ] Write `docs/phase-6/client-texts.md` from the table above: asset, key, English string, build. A value without such a row is registered as guessed.
- [ ] Close G-P6-05 (the event is `create-clan {name, symbol, description, application_type, min_point, min_level}`), G-P6-01 and G-P6-02 with a pointer to their successor rows. An array decoder caps its count before it allocates: `a_huge_array_count_is_refused`.
- [ ] Run `ro-codegen generate`, `check`, `validate`; commit `catalog: Phase 6 types and socket vocabulary`.

---

## Wave 1 — foundations

### Task 3: tables, migrations and repositories

**Files:**
- Create: `docs/data/tables/{clan,clan_member,clan_application,clan_log,character_friend,market_listing,market_stall,market_claim,chat_report,clan_cape}.md`, one migration per group in `migrations/game/` and `migrations/content/`
- Create: `crates/ro-db/src/repo/{clan,friend,market}.rs`, `crates/ro-db/src/repo/memory/{clan,friend,market}.rs`
- Modify: `docs/data/tables/{inventory_slot,economy_log,character}.md` (with the column `action_points_reset_day`), `_approvals.md`, the item loader's container filter
- Test: `crates/ro-db/tests/{clan_repo,friend_repo,market_repo}.rs`

**Interfaces — Produces:**

```rust
pub trait ClanRepo { async fn load_all(&self) -> Result<Vec<ClanRow>, DbError>;
    async fn read(&self, id: ClanId) -> Result<Option<ClanState>, DbError>;
    async fn commit(&self, record: ClanRecord) -> Result<ClanCommitted, ClanError>; }
/// "Character side plus clan change" in one database transaction; every task that moves gold, items or
/// points between a character and a clan uses it.
pub struct ClanRecord { pub character_side: Option<ItemTxnRecord>, pub change: ClanChange }
pub enum ClanChange { Create(ClanRow), Rename { clan: ClanId, name: String }, Join(..), Leave(..), Kick { .. }, Role(..), Leader(..),
    Disband { clan: ClanId }, Donate { clan: ClanId, member: CharacterId, currency: ClanCurrency, amount: i64 },
    DonateMaterial { clan: ClanId, member: CharacterId, item_id: ItemId, amount: i32 }, Cape(..), Alliance(..),
    Upgrade(..), Premium { clan: ClanId, until: Timestamp } }   // fields in full in the task that uses the variant
pub trait FriendRepo { async fn load(&self, c: CharacterId) -> Result<FriendRows, DbError>;
    async fn commit(&self, change: FriendChange) -> Result<(), FriendError>; }
pub trait MarketRepo { async fn load_all(&self) -> Result<MarketRows, DbError>;
    async fn listing(&self, id: ListingId) -> Result<Option<ListingRow>, DbError>;
    async fn commit(&self, record: MarketRecord) -> Result<(), MarketError>; }
```

- [ ] Write the table documents; the controller asks for approval. No migration before the yes; the changed slot check of `inventory_slot` has its own.
- [ ] Red tests, then migrations and repositories: `clan_name_is_unique_without_case`, `a_character_has_one_clan`, `friend_pair_is_written_or_not_at_all`, `escrowed_item_has_one_place`, `character_load_skips_escrow_and_claims`, `bank_and_bag_slot_checks_are_unchanged`.
- [ ] A soft-deleted character: deleting is refused while it leads a clan; otherwise its membership, applications and friend rows go, and its listings are returned to its box. Tests `leader_cannot_be_deleted`, `deleting_a_seller_closes_the_listings`.
- [ ] Joining a clan deletes the character's other applications in the same transaction. Test `joining_clears_the_other_applications`.
- [ ] Memory and PostgreSQL repositories run the same test body. Closes G-P6-06 except title bonuses (`ExternalTitleBonuses`), which Phase 7 T26 owns.
- [ ] Commit `db: Phase 6 social tables`.

### Task 4: social actors, projections and wiring

**Files:**
- Create: `crates/ro-game/src/social/{mod,port,reservation,clan/mod,friend,finder,market/mod}.rs`, `crates/ro-game/src/instance/social.rs`, `crates/ro-game/src/persist/queue/clan.rs`
- Modify: `crates/ro-game/src/instance/input.rs`, `crates/ro-game/src/world/routing.rs`
- Split: `crates/ro-server/src/wiring.rs` (1,384 lines, still changed by Phase 4: split it after Phase 4's last merge) into `wiring/{mod,world,chat,clan,market}.rs`
- Test: `crates/ro-game/tests/social_projection.rs`

**Interfaces — Produces:** two ways into an actor, and one way from an actor into an instance.

```rust
// 1. For sockets and other async code: ClanHandle, FriendHandle, FinderHandle, MarketHandle (clone, the `ask` pattern of WorldHandle).
// 2. For the tick: send without waiting, in the shape of TransferPort and PartyPort. A full queue is a refusal, told to the player.
pub trait ClanPort: Send + Sync + Debug { fn send(&self, by: Asker, command: ClanCommand); }
pub trait FriendPort: Send + Sync + Debug { fn send(&self, by: Asker, command: FriendCommand); }
pub trait FinderPort: Send + Sync + Debug { fn send(&self, by: Asker, command: FinderCommand); }
pub trait MarketPort: Send + Sync + Debug { fn send(&self, by: Asker, request: MarketRequest); }
pub struct Asker { pub character: CharacterId, pub admission: AdmissionId }
// 3. Into an instance, routed by World to the admission that is current:
pub enum SocialInput {
    Clan(ClanUpdate), Market(MarketUpdate), Friend(FriendUpdate), Finder(FinderReply),   // projections and answers
    Reserved(Reservation), Refused { request: RequestId, reason: SocialRefusal },
    Pay(SocialPayment),                                     // an actor asks for the character's side
    PointsStored { battle_points: i64, action_points: i32 } // Task 12
}
pub struct SocialPayment { pub request: RequestId, pub character: CharacterId, pub admission: AdmissionId, pub kind: PaymentKind }
pub enum PaymentKind { CreateClan, Donate { .. }, DonateMaterial { .. }, RenameItem { .. }, BankDeposit { .. }, BankWithdraw { .. } }
// InstanceInput::Social(Box<SocialInput>); PersistJob::Clan(ClanJob { record: ClanRecord, .. })
```
`Instance::clan_of(CharacterId) -> Option<&ClanTag>` with `ClanTag { id, name, authority, grade, cape, alliance, bonuses, version }`.

- [ ] **A payment asked by a socket** (create a clan, donate, rename): the socket asks the actor; the actor checks, reserves and sends `Pay` through World; the instance checks the bag or the gold, builds the `ItemTxnRecord`, and queues `PersistJob::Clan` with the whole `ClanRecord` in that character's queue; the result goes to the instance and to the actor. A character that is in no instance, or in a transfer, is refused at once with a text. Tests `a_payment_of_a_player_in_transfer_is_refused_and_released`, `the_clan_job_waits_behind_the_characters_jobs`, `transfer_waits_for_the_clan_job`.
- [ ] **A reservation always ends.** It carries the character and the admission. It ends when the instance settles it, when the instance or World reports that the player is gone, or when presence says that the admission ended; in the last two cases a `PersistJob::Barrier` for the character runs first, then the rows are read again. World answers an input it cannot deliver. A dropped line is therefore a released reservation, never a lock. Tests `a_reservation_of_a_player_who_left_is_released`, `a_dropped_reply_does_not_lock_the_object`.
- [ ] **An unknown outcome freezes the object** (clan, listing, friend pair) for every actor: no further command on it until a barrier has passed, where a character is involved, and the rows were read again. Tests `unknown_clan_commit_rereads_balance_and_roster`, once with the commit present and once absent, `a_frozen_clan_refuses_and_recovers`.
- [ ] **No circle:** World never asks a social actor. The actors push to World what it needs: the clan members' channel hints for the placement.
- [ ] Subscribe the chat service and the finder to `subscribe_party`. One that lagged asks again. Tests `a_party_change_reaches_chat_and_instance`, `a_lagged_chat_subscriber_resyncs`.
- [ ] Each actor is one tokio task that owns its state, loads at boot, and spawns database work; a slow query never stalls another request. Test `a_slow_commit_does_not_block_a_read`.
- [ ] An update carries a version. An older one is dropped. An admission receives the current projection with the player, and every actor sends its member's projection **once more after World reports the admission complete**: a kick that commits between the two is then not lost. Tests `kick_during_transfer_reaches_the_new_instance`, `a_kick_between_projection_and_admission_is_not_lost`, `an_old_update_never_overwrites_a_newer_one`.
- [x] ~~The party target: `PartyCommand::SetTarget` through `PartyPort`, kept beside the `PartyBook`, answered by `PartyInput::Target`. Tests `target_ends_with_the_party`, `a_lost_leader_clears_the_target`.~~ **Changed by K353 (1)** (P9-405): the target stays an echo to the members in the same instance (`instance/party/target.rs`); World keeps no target and the two tests are dropped.
- [ ] **A member whose connection broke** keeps the place for 60 seconds (K223 (3)). Meanwhile: no share of gold, experience, items or action points; the frame stays; a finder request to an absent leader is refused at once; chat lines are not kept for the member. Test `an_absent_member_gets_no_share_and_keeps_the_frame`.
- [ ] Shutdown (K94): actors stop accepting, finish running commits, then the persistence drain runs. Test `shutdown_waits_for_a_running_clan_commit`.
- [x] Channel placement: a selection prefers the channel where a party member plays, then one with a clan member, if it has a free seat; otherwise the first with room (question U7). Tests `selection_follows_the_party`, `full_channel_falls_back`. Built with K298 (3) (`world/placement.rs`): the stored channel (K127) after the companions, an asked channel never overruled; tests in `crates/ro-game/tests/world/placement.rs` (`full_channel_falls_back` is `a_full_channel_is_skipped`).
- [ ] The wiring split changes no behavior; do it as its own commit first.
- [ ] Commit `feat(social): actors and projections`.

### Task 5: chat — binding, party, clan, alliance, whisper, channels

**Files:**
- Modify: `crates/ro-social/src/chat/{binding,route,mod}.rs`, `crates/ro-server/src/wiring/chat.rs`
- Create: `crates/ro-game/src/zone/chat_social.rs` (TCP and RPC side)
- Test: `crates/ro-social/tests/chat.rs`, `crates/ro-social/tests/chat_binding.rs`

**Interfaces:** Consumes `subscribe_party`, `ClanHandle`, the clan socket's verified session. `chat/mod.rs` has 1,167 lines: audiences and the TCP side go into new files, `chat/{audience,social}.rs`. Produces `ChatDirectory::audience(ChatScope) -> Vec<CharacterId>` (from `ro-util`; the trait's older `i64` ids move to it in the same change) with `ChatScope::{Party, Clan, Alliance}`, and `SocketIdentity` (the verified character of a clan or auction socket) used by Tasks 11 and 17.

- [ ] **Binding (G-P6-08): an entry condition of this phase (K135).** Today's rule, `chat/binding.rs`, stays until the answer is there (K128): the candidates are the verified clan sockets and the zone admissions of the same address; the socket is bound to the one candidate that `ClientRegistration {clanID, zoneID}` confirms; two that confirm it bind nothing. From this phase on `clan_id` in `ChatIdentity` is the real clan, so two players of one address are confused only when zone **and** clan are the same. Chat and auction are two sockets (the `Host` header tells them apart), so `pazarItems` proves nothing for a chat socket. Tests `two_players_of_one_address_in_other_clans_are_told_apart`, `same_zone_and_clan_stays_unbound`, `a_changed_clan_checks_the_binding_again`, `zone_change_keeps_the_right_speaker`, `a_housemate_socket_cannot_speak_as_the_other_player`.
- [ ] **What is asked (R1):** the client builds a token `md5(UserId + CharId + SecretKey)`; the server can compute it, because the key is a constant in the client (`re-clan.md`, "P6-R1 refinement"). Open is where the token travels. Both outcomes sit behind one function, `ChatDirectory::candidates(&ChatHandshake)`:
  - **A, it reaches the chat socket** (handshake key or event): World keeps the token of each admitted character; the socket is bound to the character whose token matches **and** who is admitted from the same address, no `ClientRegistration` needed. The token alone is no proof: whoever knows the constant can compute it for another player, whose ids are visible in chat. The constant comes from the server's secret settings, never from code, log, fixture or document (R-SEC-1). Tests `a_token_picks_one_of_two_players_behind_one_address`, `a_token_from_another_address_is_refused`, `a_wrong_token_binds_nothing`. G-P6-08 closes, and the address rule stays as the fallback for a socket that sent no token.
  - **B, it travels in an HTTP header only:** it names a character at an address, which the zone admission already does. Today's rule stays; the remaining case (one address, same zone, same clan, or both without a clan) has no chat, and the user is asked whether that is good enough for a public start.
- [ ] Every chat line is the socket event `chatMessage`, routed by its message type (P6-R1): 4 party (by membership, no distance filter), 5 clan (`channelId` = clan id), 6 whisper, 8 global, 12 alliance. The server fills in the sender's identity; a client's own claim about it is dropped.
- [ ] Party 4, clan 5 and alliance 12 go to the members wherever they play (closes G-P6-09, with Task 4's placement). A sender who is not a member is refused. The clan and party of the line come from the server, never from `clanID` in the event. Tests `party_line_reaches_other_zones`, `a_forged_clan_id_is_ignored`, `kicked_member_stops_hearing_at_once`.
- [ ] `chat_party_message` and `ClinetClanMessagePM` are built and tested but not sent: the chat goes by socket only, and a second copy would show the line twice. TCP 0x27 chat messages from a client were never seen: refused and logged.
- [ ] Whispers: to an offline name the sender gets system message 6 `Player is not online` (server body, proven). Today's server also sends the line back to the sender; `docs/phase-2/blockers.md` records that the official one does not, so the echo goes (G-P2-30). The note P6-R1 mentions a sender echo; the capture is the stronger evidence. Test `sender_gets_no_echo`.
- [ ] `Server_JoinChannelID(ChannelType, ChannelID)`: types 0 and 1 join the global channel with that id (server body); any other type is refused. `ChatWhoResponse(NumberOfPlayers)` answers the who command with World's player count.
- [ ] An item shown in chat (G-P4-172) gets the party, clan and alliance audience (kinds 18, 19, 9), with the limits already read: 100 characters, 20 seconds, no muted player.
- [ ] Review the Phase 8 rows here: `chat_clan_send`, `chat_clan_receive`, `chat_private_send`, `chat_private_receive`, `Server_CreatePrivateMessage`, `Client_ReceivePMMessage`, `Client_CommandPm`. Take one back only if the live client sends it; else leave the tag and note why.
- [x] `Server_isOnline(Name, Message, PlayerID)` (from Task 14, written unbuilt): opens the window of a whisper. Answered with `Client_CommandPm(ID, PlayerName, false, Message, 0)`; an id of -1 is "Player Not Online". The two last parameters are read (`docs/phase-6/re-friends.md`).
- [ ] A mute is checked before delivery (Task 19). The block list is the client's own (Task 14). Commit `feat(chat): party, clan and alliance chat`.

---

## Wave 2 to 4 — party

### Task 6: experience, gold and loot sharing

**Files:**
- Create: `crates/ro-game/src/party/share.rs`
- Modify: `crates/ro-game/src/progression/exp.rs`, `loot/{gold,owner,pickup}.rs`, `instance/loot/`
- Test: `crates/ro-game/tests/party_share.rs`, `tests/anti_dupe/party_loot.rs`

`loot::gold::PartyMember` exists (`gold.rs`, the generator's view of a member) and is not Phase 5's `party::PartyMember`: `share::ShareMember::from_instance` builds both views from the instance, and nothing converts one into the other. The generator leaves out merchants and "excluded" members; whether the split of `NpcItemGet` does too is question R4. Until then it follows the read body, which tests only alive and distance.

**Source:** the body of `NpcItemGet`, `0x1457A1520` (`re-party.md` Q9 and P6-R4). It splits gold and items and is **ported**. It holds no experience arithmetic (P6-R8). Its weight `+0x1051` is the member's level; its mode word `0x14BEEB6B8` is the setting `LootGoldMode`, compiled value 3. Distances are metres, straight line.

**Interfaces — Produces:** `share::gold(pool: i64, mode: GoldMode, members: &[ShareMember]) -> Vec<(CharacterId, i64)>`, `share::experience(pool: i64, members: &[ShareMember]) -> Vec<(CharacterId, i64)>`, `share::receiver(victim, damage, &PartyView, item) -> Receiver::{Own, Given(CharacterId), All, Nobody}`, and `LootOutcome` with the values of `ELootErrorCodes`.

- [ ] Members that share gold: alive, in the same instance, within 50.0 m (`PARTY_RANGE_M`) of the **victim**. This is the split; the party factor of the generator measures from the looter and stays as it is (`loot/gold.rs`). Tests `dead_member_gets_nothing`, `member_at_50_m_shares_and_beyond_does_not`.
- [ ] Gold: the pool is the box entry's amount. `loot::gold::gold_amount` already put the party factor and the 32,500 cap into it, so nothing is multiplied again. One sharer: outcome 1. More: outcome 2. Mode 1: `amount / count`, integer. Modes 2 and 3: `(level / sum of levels) × amount` in `f32`, truncated, with the division first. **The remainder is dropped.** Tests `mode_one_is_even`, `mode_three_is_by_level`, `remainder_is_dropped`, `party_factor_is_applied_once`.
- [ ] Bonuses of a share are each member's own, each `rate × share / 100` truncated, then added: premium, server gold rate (`0x14C48DEF2`), event, worn gear (`+0x14B7`), clan (`+0x1E3C`), external type 22. Extend `loot::pickup::gold_of`, which has premium and gear today. A rate without a source in this phase stays 0; `+0x2AC` and the clan object's `+0x3A4` are not coded until R4 names them (R-PROTO-1). Test `premium_of_one_member_changes_only_that_share`.
- [ ] Commit rule: shares are computed once, from the members present when the pickup is accepted. The box entry is taken at that moment and never offered again. Each share is that member's own Exchange. A refused share (gold cap, member gone) is lost and not given to others (guessed). An unknown outcome disconnects only the member it belongs to (K145). Tests `a_refused_share_is_not_paid_twice`, `an_unknown_share_disconnects_only_its_member`, `a_member_leaving_during_the_pickup_is_paid_once_or_not_at_all`, `one_member_at_the_cap_does_not_stop_the_others`.
- [ ] Item: the receiver is the owner by damage. If that player is dead or farther than 50 m from the victim, the choice runs again without them; nobody left means no item is given. Outcome 5 when the taker receives it, 4 when another member does, 6 without room. An item whose type byte is `0xBE` goes to the whole party, outcome 7: one new item with its own serial and one Exchange per member, not one transaction. A member without room gets nothing and the notice says so. Tests `item_given_away_reaches_the_owner`, `far_or_dead_owner_is_chosen_again`, `no_room_leaves_the_item_in_the_box`, `party_all_with_one_full_bag_gives_the_others_theirs`.
- [ ] Notices: `PartyLootNotification(ItemID, Count, RecvPlayerName, Slot)` to every member. `LootNotificationMultiCast(ItemID, Count, PlayerName)` is a net multicast: it goes to the players who see the receiver, in the party-all branch only (answers G-P3-121). Test `multicast_reaches_observers_and_only_for_party_all`.
- [ ] Experience (guessed; the server path is not in the client, a capture settles it). The member test is known (`formulas-progression-loot.md` 1.2): alive, and level at most the monster's `maximum_experience_drop_level` when that is 1 or more. Range 50.0 m, split by level as the gold, pool bonus from the setting `PartyExperienceBonusPercent` (question U2). Each member's own bonuses come after the split; the rune rate of a party member (G-P4-26) enters here. Tests `solo_party_equals_solo`, `shares_never_exceed_the_pool`, `member_above_the_level_limit_gets_nothing`.
- [ ] A receiver other than the taker needs room and weight in their own bag; the box entry is locked while it commits. Tests `two_members_take_the_same_entry_once`, `unknown_outcome_keeps_the_entry_locked`.
- [ ] A party or solo player with less than 5 % of the monster's damage cannot own the box (PN 7.0.1); if nobody reaches it, there is no owner and no box (guessed). Tests `below_five_percent_owns_nothing`, `a_party_reaches_five_percent_together`.
- [ ] Drop chance: the looter's drop percent becomes the average over the party (members without a bonus count as 0). The port exists (`drop_pct = sum / n`, members alive within 50.0 m); this task passes the members in and sets `LootPartyDropAverageOn` to 1. Test `drop_percent_is_the_party_average`.
- [ ] The party-sum owner (`loot_owner_mode0`) is built by Phase 5 Task 10 for loot and quest credit alike; this task checks it, writes `OwnerParty` instead of −1 and closes G-P3-126. The 5 % rule is a parameter of the loot call only; the quest credit keeps Phase 5's owner (guessed). Runs `AntiDupeSim` with party pickups.
- [ ] `Server_ExecutePartyCommand`: only `Roll` acts; the other seven names are empty in the client's own server body and are logged and ignored. Roll draws 1–100 on the server from the injected random source, whatever range `Server_PartyLeaderGetRoll` asked for. The result is `OnClient_ResultPartyRoll(RollerName, minRollValue, maxRollValue, resultValue)` on the social component, sent to every member. The name is neither in the catalog nor in the class field tables, so Task 2 can add its row only when R4 gives the net record behind it. Test `client_cannot_choose_the_roll`.
- [ ] Commit `feat(party): experience, gold and loot sharing`.

### Task 7: party target, member state, casts and zones

**Files:**
- Create: `crates/ro-game/src/party/{target,depot,gm}.rs`, `crates/ro-game/src/zone/party_extras.rs`
- Test: `crates/ro-game/tests/party_extras.rs`

**Interfaces:** Consumes `PartyView`, `request_transfer`. Produces `PartyWarp` handling and `Instance::party_mates_in_range`.

- [ ] Target: `party_set_target` sends `PartyCommand::SetTarget` and echoes `party_target_set` to the members in the same instance; a target outside the sender's view is refused. The assistant's side (G-P4-133): the leader's living target also goes to the members as s2c 0x08/0x07 (`character_helper_set_target`; built by Phase 9, K383 G8: `Instance::helper_party_target`, test `npc_wire/helper_target.rs`), and members share the assistant's 10-hour drop limit (**guessed**: only a player guide names it; a setting, off until an official text or the user confirms it).
- [ ] `ServerPartyListTarget(Texture, Level, PlayerName)`: the server body relays it to the **trade partner's** client as `ClientPartyListTarget`. Level and name are taken from the server, not from the message. Without an open trade it is ignored. Test `a_forged_name_is_replaced`.
- [ ] `Client_UpdateAcceptedListTarget`: written where the core and the clan removal need it (clan removal: `('', 101, 0, id, true)`, server body).
- [ ] Skill depot: `Client_SyncAllPartySkillDepot` on join, `Client_SyncPartySkillDepot` on a change, `party_member_remove_skill` on an end. `party_member_equip_duration` and `party_member_weapon_durations` on a change, at most once per second per member (built by Phase 9, K383 G8: `party/durations.rs`, test `party_wire/durations.rs`).
- [ ] Party in other zones: the frames, their health and mana come from Phase 5 Task 7 (`Vitals`); this task checks them with the skill depot and the durations below. A transfer never removes a member. Test `party_survives_a_zone_change`.
- [ ] `ClinetSendGameMasterParty`, `Server_GmSummonParty`: only with the server-side GM right; a normal client is refused and a violation recorded. (`Server_GmSummonParty` built by Phase 9, K383 G8, as the typed `/PartyTeleport`; `ClinetSendGameMasterParty` waits: `TeamID` and `TeamName` have no meaning, R-PROTO-1.)
- [ ] `ClinetroomTargetMaster(AIName, DefenseString, MaxHp, hp, Mage_SSID)` is not a party record: it is the health banner of an event room's boss or crystal (P6-R5). Its encoder and `Instance::room_target_banner` are built here; Phase 7's event rooms call it.
- [ ] `autoParty` (no parameters) asks for the group search, whose answer `ClientShowMatchMakingWidget` and queue (TCP 0x41) are Phase 7 rows. Here it is decoded, rate-limited and logged; Phase 7's queue answers it.
- [ ] `ClinetSendUserStatusUpdate(character_id, type, behaviour)` shows a **combat effect** on a member (damage over time, poison, speed, blind, black; cured or inflicted), not the online state (P6-R5). It goes to the party when a member's effect of that kind starts or ends. Test `a_poisoned_member_is_shown_to_the_party`.
- [ ] Commit `feat(party): target and member state`.

### Task 7b: skills that need a party or a clan (K224)

**Files:** modify `crates/ro-game/src/magic/unbuilt.rs`, the handlers of type 8 and 9 in `magic/`, `buff/`; test `crates/ro-game/tests/party_skills.rs`, `clan_skills.rs`.

**Consumes:** the skill matrix of Phase 4 Task 38, `PartyView`, `Instance::party_mates_in_range`, `ClanTag`, `request_transfer`.

- [ ] Take from the matrix every row whose state is "waits for party" or "waits for clan". The 600 skills without a class count as much as the class skills (K224). The list with skill id, description and missing part goes into `docs/phase-6/carry-in.md`; the count is written there, and no row may be left when this task ends. Test `no_skill_waits_for_party_or_clan` (reads the generated matrix; fails when the list is empty at the start of the task, as its vacuum guard).
- [ ] Party casts: they arrive as cast mode 1 with the member's actor as the target (a self cast as mode 2 with the zero point); the client never sends modes 3 (`BosYolla`) and 4 (`PartyId`) (P9-145, `docs/phase-9/re-p9-145-0x19-modes-3-4.md`; G-P3-32 closed), so those stay refused. Lift the refusal of party buffs, `Teleport`, `Recall`, `Swap`, `Blood Sacrifice` on a member and party stealth. A warp moves a member only in the same instance; another zone goes through `request_transfer`. (K357 (4), P9-406: a member that changes zone or channel leaves the party, so no party warp crosses instances.) An absent member (60 s) is no target.
- [ ] Placed skill actors (SK-1, K290 (3); `magic::skill_actor::pulse`, branch `phase-4/skill-actors`): the friendly ones (`Vital Touch`, `Dispelling Aura`, "party members") and the gate of `Teleporting Portal` ("party members who step on the entrance") take their owner alone; widen their candidates to the owner's party members. `Healing Circle` ("only party members") stays refused while no row holds its heal (G-P3-135).
- [ ] Clan skills and buffs, and the battle point buff type 55 (the part of G-P3-112 that Phase 6 owns), which changes the battle points a kill gives. Test `buff_55_raises_battle_points`.
- [ ] Each skill is checked against its own description and gets one test with a member in range and one out of range, or with and without the clan. Then its row is ticked: `implemented`, `tested`.
- [ ] Source of a missing effect: client, online research, HDKO (`guessed`), in this order.
- [ ] Commit `feat(magic): party and clan skills`.

### Task 8: party finder

**Corrected 2026-12-22 (written, unbuilt):** the board runs over the **clan socket**, not over the RPCs this task first named: event `party-seek`, answers as `party-message`, all keys known (`docs/phase-6/re-party.md`, last sections).

**Files:** `crates/ro-game/src/social/finder/{mod,board}.rs`, `social/{roster,companions}.rs`, `instance/companions.rs`, `zone/udp_join/companions.rs`, `crates/ro-social/src/companions.rs`, `crates/ro-server/src/companions.rs`; tests `ro-game/tests/party_finder.rs`, `ro-game/tests/companions_wire.rs`, `ro-social/tests/companions.rs`.

- [x] Memory only. Socket actions `list` (page, search, zone, levels), `new`, `delete`, `my_list`. A page holds 10 entries, the title 60 characters (40 of C4 and the client's own prefix), both guessed.
- [x] An entry ends at logout, on joining a party, when the leader loses the lead, when the party is full or ends, or by withdrawal. A player already in a party cannot seek (C12).
- [x] The state 0, 1 or 2 is `seek_open` of `handshake_login`, `ServerChangeSeekParty` and `party_seeking_set` (s2c 0x27/0x30) alike.
- [x] `Server_SeekPartyCanYouAddMeRequest` forwards one question to the leader as `Client_SeekPartyCanYouAddMeRequest`; it adds nobody by itself: the leader sends a normal party invitation. One open question per pair, 30 s (guessed).
- [x] `Server_RefreshSeekingPartyByFilter` and `Server_RemoveSeekingParty` are named by no asset of the client: refused by name as a violation (K219 (7)). `ClinetSendSeekingPartyStatusUpdate` is not sent: the socket carries it (pending the user's word, as K218).
- [ ] Stage B: generate, build, red and green, commit `feat(party): finder`.

### Task 9: damage meter

**Files:** Create `crates/ro-game/src/party/meter.rs`; modify `instance/combat.rs`; test `crates/ro-game/tests/damage_meter.rs`.

**Interfaces — Produces:** `Meter::{record(attacker, skill, damage), snapshot(&PartyView) -> Vec<PartyMemberDamageState>, reset(CharacterId)}`.

- [ ] Count the damage that was applied after clamping to the target's HP, per skill, kills and deaths included. Never the client's number.
- [ ] `Server_GetPartyDPSMetrics`, `Server_UpdateDPSMeterRequest` answer with `Client_SyncDPSMeter`, at most one per second. `Server_ResetPartyDPSMetrics` resets the party for the leader, otherwise only the sender (guessed).
- [ ] Bounded: 64 skills per member, dropped on leaving. Tests `overkill_is_not_counted`, `reset_by_a_member_resets_only_itself`, `meter_is_bounded`. Commit `feat(party): damage meter`.

---

## Clan

### Task 10: clan membership

**As built (2026-12-22, unbuilt).** Commands: `Own`, `Create`, `Invite`, `AcceptInvite`, `DeclineInvite`, `Apply`, `AnswerApplication`, `Leave`, `Kick`, `SetLeader`, `SetAssistant`, `Notice`, `Recruit`, `Rename`, `Donate`, `Disband`, `ReadAgain`, `Hearers`, `Look`; a member is named by id or by name (`MemberRef`). Files: `social/clan/{mod,types,member,bank,rights,name,follow,refund,event,wire}.rs`, `instance/clan.rs`, `zone/udp_join/clan.rs`; tests `ro-game/tests/social/clan.rs`. An invitation lives in the owner's memory. A way into a clan holds the character as well as the clan (`ClanKey::Of`). The player's own nation change (a scroll) is refused in its transaction while any character of the account is in a clan; a GM's nation change ends those memberships in its transaction, as a leave, the clans' owner tells them as leaves (`ClanCommand::LeftWithNation`), and a leader is refused until it hands the clan over (K306 (4), P4-C36).

**Files:** Create `crates/ro-game/src/social/clan/{mod,member,rights,name}.rs`, `crates/ro-game/src/zone/clan.rs`; test `crates/ro-game/tests/clan.rs`, `tests/anti_dupe/clan_create.rs`.

**Interfaces — Produces:**

```rust
pub enum ClanCommand { Create(ClanDraft), Invite(CharacterId), AcceptInvite(ClanInviteId), DeclineInvite(ClanInviteId),
    Leave, Kick(CharacterId), SetLeader(CharacterId), SetAssistant { target: CharacterId, on: bool }, Disband }
pub enum ClanRight { Invite, Kick, Applications, Notice, Roles, Buildings, Bonuses, BankWithdraw, Boss, Look, Disband }   // the client's list, C15
impl ClanHandle { pub async fn command(&self, by: CharacterId, c: ClanCommand) -> Result<Result<(), ClanRefusal>, ActorGone>; }
```

- [ ] **Create:** name 3–21 letters (C2) and free, not in a clan, level per question U3 (no source names one), cost 1,000,000 gold (C1). The gold and the clan row commit together: `Pay(CreateClan)` of Task 4 and one `ClanRecord`. The client creates by the socket event `create-clan {name, symbol, description, application_type, min_point, min_level}`; the TCP `clan_create {name, motd}` is legacy, its window never sends it (P6-R3), but it takes the same path and the same checks. Tests `create_takes_the_gold_once`, `two_creators_one_name`, `unknown_create_outcome_disconnects_and_loads_the_truth`.
- [ ] **Invite:** the leader only (server body, P6-R3). Test `an_assistant_cannot_invite`. The target sees `Client_ClanInvite(id, name)`; the inviter then gets `Client_AtanPlayerNotify(id, answer)`, `true` for accept and `false` for refuse (server body). An invitation is server-side, single use, 30 s (guessed), and dies with the inviter's right. The ids in `clan_invite_accept` are checked against it. Test `a_forged_accept_joins_nothing`.
- [ ] **Leave, kick, promote, disband:** the leader cannot leave or be kicked; `clan_change_leader` swaps the two in one transaction; up to 3 assistants (the SDK's `ClansDataStruct` has `ViceChief_1`, `_2` and `_3`; the enum has one value, `ECLANYETKI::Assistant`); kick, promote, assistant and disband are the leader's alone (P6-R3). On the wire a leader has role 50, an **assistant 5**, a member 0; in `clan_authority` they are 0, 1 and 2, and 3 without a clan. Test `role_numbers_match_the_client`. Assistants build, upgrade, repair, activate bonuses and take items out of the Clan Bank (F 17974, PN 17.0.0); everything else on the client's list is the leader's alone until R11 says otherwise (guessed). Leaving by choice returns nothing; a kick pays the 50 % refund, which Task 12 adds, and is never refused for money (K227 (1)). Disband (TCP `clan_disband`, no fields, no warning in the client) is refused while the clan has an ally or items in its Clan Bank; the materials of the Warehouse go with the clan (C14). Gold and points can never be withdrawn (P6-R2); K273 (4) answers U10: a clan whose treasury holds gold is not disbanded (`TreasuryNotEmpty`, "Spend the gold of your clan first."), the leader spends it first; the points are lost with the clan. Test `a_clan_with_gold_in_its_treasury_does_not_end`. `disbanded_at`, the final balances in the log and the removal of the members are one transaction.
- [ ] Every change commits first, then goes out as `clan_membership_set` to the player and its observers, `write_log_from_server` types 7–15 to the clan, and a `ClanUpdate` to the instances. Tests `observers_see_the_new_clan_tag`, `offline_member_is_kicked`, `only_three_assistants`, `disband_settles_the_bank_as_decided`, `disband_with_items_in_the_clan_bank_is_refused`, `a_kick_is_never_refused_for_money`.
- [ ] Member limit: 30 plus the Main Hall's bonus (0 without buildings); nation must match. Test `member_31_needs_the_main_hall`. `ServerStatePartyInviteClan`, `ClinetClanInvite`, `ClinetGuiInviteUI`, `Server_InviteClanMember`, `Server_ClanInviteAccepted`, `Server_ClanInviteRejected`, `Server_ClanMemberRemoved` route into the same commands.
- [ ] A faction change is refused with the client's code 2 while the character is in a clan (clan half of G-P4-152). Test `faction_change_needs_no_clan`.
- [ ] Commit `feat(clan): membership`.

### Task 11: clan service (Socket.IO)

**As built (2026-12-22, unbuilt).** `ClanService` has two calls, `clan` and `act`; the server ties it in `ro-server/src/clans.rs` and starts everything in `social_services.rs`. Built: `handshake_login` with the clan, `get-members`, `create-clan`, `join-clan`, `quit-clan`, `update-member` with its reply, the pushes `quit-clan`/`kick_clan` and `role_change`. A recorded key without a known meaning is left out. Every other event waits for R2 and is logged by name. The session is asked again before each change.

**Files:** Split `crates/ro-social/src/clan.rs` into `clan/{mod,wire,router,members,list,applications,notice}.rs`; create `crates/ro-server/src/wiring/clan.rs`; test `crates/ro-social/tests/clan.rs`.

**Interfaces — Produces:** `trait ClanService: Send + Sync` in `ro-social` with plain types, implemented in `ro-server` over `ClanHandle`: `snapshot`, `members`, `list(ClanQuery)`, `apply`, `answer_application`, `set_notice`, `set_role`, `rename`, `log(page)`.

- [ ] **Which answers are built.** A message goes out only when every field in it has a meaning (R-PROTO-1/2). Known and built: `handshake_login` (`character` {id, level, loyalty, nclan_id, nation, class, race, awakelevel, seek_open} and `clan` {id, flag, nation, symbol, name} with its further captured keys), `get-server`, `get-members`, `friends`, `notice-message`, `teleport-event`, `buffs`, and the requests of P6-R2. The inner fields of `message` for the windows ClanCreate, ClanDonate, Buildings, ClanRequestList, Status, Info, Name and Rankings are question R2: which JSON keys does each window read. The actor and its commands are built without them; the answer of such a window is written when its keys are there, and until then the request is carried out, logged, and the plain chat log line of the server tells the player the result. Test `no_message_leaves_with_an_unresolved_field`.
- [ ] The identity is the session-verified character. An id, clan or role in an event is a request, never a fact. Test `another_clans_id_in_the_event_is_refused`.
- [ ] `handshake_login`: the `character` object becomes a generated struct (G-P6-07); `clan` carries the 43 keys seen in the capture. `seek_open` stays 0 as the user decided; P6-R5 found no meaning for it.
- [ ] `get-members`, `get-server` with real data; `ServerGetGuildMemberInfo` answers `ClinetGetGuildMemberInfo(members, point, found, flag)` from the same snapshot. The flag is `EClanTypeFlag` (from the server body's `ClanFlag`; an ordered tier from 0 None to 12 Royal1, not a bit mask; P6-R3). The binding is the strongest fit, not proven byte by byte: guessed, and G-P6-03 closes with a capture. **RE P6-R6 (2026-12-23, `docs/phase-4/re-p6-clan-structs-rights.md`):** the meanings are verified (`Points`, the separate `ClanPointFund`, `Flag` = the grade `EClanTypeFlag`); still open before the call is coded: the wire width of `Flag` (one live read_class of the parameter) and which server balances fill the two points.
- [ ] Clan list, detail, applications, settings, roles and log: the events of Task 2. The client's keys are known (P6-R2): `join-clan {id}`, `get-clan {id, hash}`, `update-member {character_id, role}`, `quit-clan {}` to leave and `quit-clan {type: 'kick', character_id}` to kick. `hash` is never trusted and never needed: rights come from the session. The answers go out as `message` with an inner `MessageType`, under the rule above. There is no error event: a refusal is the status text inside `message`. Pages are capped at 50 and the search text at 21 characters. A second application replaces nothing and is refused.
- [ ] Notice: `Server_UpdateClanNotice` → `Client_UpdateClanNotice` to all members, or `Client_UpdateClanNoticeError`. Length and control characters are checked.
- [ ] Name change: `Server_ClanNameChangeRequest` → `Client_ClanNameChangeResult`, then `Client_ClanNameChangeInfo` to all. It uses the clan name-change item that the premium or store data names; the item and the name commit together (`Pay(RenameItem)`, `ClanChange::Rename`). Tests `rename_consumes_the_item_once`, `rename_to_a_taken_name_keeps_the_item`.
- [ ] `item-failed-pool`, `character-shortcuts` and `nation-change` arrive on this socket too: P6-R2 proves only `nation-change {action: 'price'}`, which is answered with the price of the existing nation change path. The other two are refused, logged and handed to Phase 8 T23. *(K376 (3), 2026-12-26: `nation-change` is refused for now, level `low`, without an answer (catalog `refusal`): the keys of the official answer are not known; research row P9-470.)*
- [ ] `party-seek` calls Task 8's handle; `teleport-event` answers with the list of Task 18 (the line is added by whichever of the two tasks merges later).
- [ ] Each event has a rate limit from the existing `chat/limit.rs` pattern. Commit `feat(clan): socket service`.

### Task 12: points in the save, clan balances, refund

**As built (2026-12-22, unbuilt).** The ledger is `player/points.rs`; a save carries `CharacterSnapshot::points`. Three differences from the text below. (1) Owed battle points of a quest are **not** granted into the delta: the save that names the mark pays them out of the quest's row, so memory uses `Player::credit_battle_points`, never `change_loyalty`. (2) The refund reaches memory as the difference (`ClanEvent::Credited`), not as stored totals: a total would be wrong beside a save under way. (3) `ItemTxnRecord` got no point riders: a payment of points is `Step::PayPoints` with `ClanRecord::points`; Phase 7 adds a rider when an item transaction needs one. Bonuses wait for Task 12b.

**Files:** Create `crates/ro-game/src/social/clan/{bank,bonus}.rs`, `crates/ro-db/src/repo/clan/bank.rs`, `crates/ro-db/src/repo/points.rs`; modify `crates/ro-game/src/item/txn.rs`, `CharacterSnapshot` and `save_snapshot` in `ro-db`, `persist/queue.rs`; test `crates/ro-game/tests/{clan_bank,point_save}.rs`, `crates/ro-db/tests/point_save.rs`, `tests/anti_dupe/clan_bank.rs`.

**Interfaces — Produces** (Phases 7 and 8 consume the first two):

```rust
/// Earned or lost since the last write; relative, like `item_decrements` (K173).
pub struct PointDelta { pub battle_points: i64, pub battle_points_monthly: i64, pub action_points: i32, pub action_points_day: GameDay }
/// Points as a price or donation (negative) or a gift of a game master (Phase 8, positive); a rider of ItemTxnRecord.
/// Refused when a value would fall below 0 or overflow.
pub struct PointChange { pub loyalty: i64, pub loyalty_monthly: i64, pub action_points: i32, pub cash: i64, pub exp: i64 }
// CharacterSnapshot::points: PointDelta          -- replaces loyalty and loyalty_monthly of CharacterProgress
// CharacterSnapshot::level_and_experience: Option<LevelExperience>   -- None leaves both columns as they are
// ItemTxnRecord::{ points: Option<PointChange>, carried_points: PointDelta }
```
`ClanTag::bonuses: ClanBonuses`, consumed by the experience, gold, stat and repair formulas; the existing struct (`player/stats/terms.rs`) gets the experience, gold, battle point and crafting terms it lacks.

**Why the save changes.** Today it writes battle points as absolute numbers inside `CharacterProgress`, and nothing but transactions writes action points. A second writer (donation, kick refund, monthly reset) would be overwritten by the next save. From here on **every writer of battle points and action points is relative**, and the order of the writers no longer matters.

- [ ] **The relative save.** Stats, stat points and skill points stay in `progress` as they are. A save takes the unsaved `PointDelta` from the player when it is queued. A snapshot that a newer one replaces hands its delta on; a save whose commit is unknown is retried without it; a dropped save loses it: the rules that `item_decrements` already follows in `persist/queue.rs`, in the same places. A loss in PvP is a negative delta, and the stored value never falls below 0. Tests `two_saves_add_up`, `a_replaced_save_hands_its_points_on`, `an_unknown_save_never_adds_twice`, `a_pvp_loss_stops_at_zero`, `stats_are_saved_without_the_points`.
- [ ] **Owed points of a turn-in** (Phase 5 Task 11, `owed_battle_points`): they are granted into the `PointDelta`, and the save that writes this delta clears them in the same transaction. A save that is retried without its delta clears nothing, so an owed value is paid once. The season part gets the period it belongs to when Phase 7 Task 25 adds `loyalty_period_id`: it uses the same rule as the action points in Task 18. Test `an_owed_turn_in_is_paid_once_across_an_unknown_save`.
- [ ] **`PointChange`.** The transaction first adds the carried unsaved delta, then takes the price under the condition that nothing falls below 0. After an unknown outcome the carried delta is not written again: at most the points since the last save are lost, never doubled; what is earned later is saved as usual. `cash` is on `game.account`, conditional like the others. Tests `a_donation_uses_points_earned_a_second_ago`, `a_final_save_after_an_unknown_donation_writes_no_points_twice` (commit present and absent), `points_never_go_below_zero`.
- [ ] **Experience as a price** (first used by Phase 7's spin board) is the one absolute value: level and experience move together. The transaction writes the counter after the price, as `AwakeChange` does, and after an unknown outcome the later saves of that session carry `level_and_experience = None`. Test `experience_paid_with_an_unknown_outcome_is_not_restored`.
- [ ] **Donate** battle points (`clan_donate_np` → `ClinetPlayerClanDoneteNP`), gold, cash and action points through the socket event `deposit {type, value, quantity}` (P6-R2). Any member may donate. Both sides change in **one** `ClanRecord`, keyed on the member row and `disbanded_at IS NULL`. The donor who leaves by choice gets nothing back (F 17977).
- [ ] **Kick with refund (K227 (1)).** For each currency the member gets `min(half of the donation, rounded down, the clan's balance)`; the rest is lost; the kick is never refused for money. One transaction of the clan deletes the member row, takes the balances and pays: gold as a claim in the member's My Orders box (reason clan refund), battle points and action points as relative updates of the member's character row, cash on the account row. That is right for a member who plays, is away or is in a transfer, because every other writer is relative too. The refund never raises `loyalty_monthly`. After the commit the actor sends `PointsStored` with the stored totals; memory becomes stored total plus its own unsaved delta, and the message is sent again after an admission. Tests `kick_refunds_half_once`, `a_poor_clan_pays_what_it_has`, `leaving_refunds_nothing`, `a_refund_to_an_online_member_survives_the_next_save`, `a_refund_during_a_transfer_is_paid_once`, `an_offline_member_finds_the_refund`, `a_refund_does_not_change_the_season`.
- [ ] No withdrawal of gold, points or cash: the client has no message for it (P6-R2), and none is invented.
- [ ] **Bonuses:** `ClanBuffBonuses` (experience, gold, defence, resistance, battle points, each value and percent), computed from the clan's state: the active bonus of a building (Task 12b) and Clan Premium (Task 12c). Sent by `Client_UpdateClanBonusses`, `buffs` and `Client_ClanGradeUpdate`, and gone the moment the player leaves the clan. The clan's percent on crafting cost and experience enters here (clan part of G-P4-111). `SetFiveClanCrystalClass(CrystalClass)` ties a player or NPC to its crystal in the Five Clan event (P6-R6): encoder and test here, sent by Phase 7's event.
- [ ] Until Task 12b has merged, the events of the buildings answer empty and are logged. The clan boss is Phase 7 Task 11c in any case.
- [ ] **Tests:** `a_donation_racing_a_disband_lands_on_one_side`; `a_refused_donation_keeps_the_gold`; `concurrent_spending_never_overdraws`; `kicked_member_cannot_spend`; `no_message_withdraws_gold`; `unknown_donation_outcome_is_not_retried`; `bank_sum_equals_the_log`; `negative_or_zero_amount_is_refused`; `overflow_of_the_balance_is_refused`; `bonus_ends_with_membership`.
- [ ] Commit `feat(player): relative points` first, then `feat(clan): balances, refund and bonuses`.

### Task 12b: clan buildings and the Warehouse (K220 (3))

Decided for this phase; Phase 7 Task 35 is struck. The clan boss stays in Phase 7 Task 11c.

**Files:** create `docs/data/tables/{clan_building,clan_material,content_clan_building}.md` and their migrations, `crates/ro-game/src/social/clan/{building,material}.rs`, `crates/ro-db/src/repo/clan/building.rs`, `crates/ro-social/src/clan/building.rs`, a mapping file per CSV; test `crates/ro-game/tests/clan_building.rs`, a case in `anti_dupe/clan_bank.rs`.

**Consumes:** `ClanRecord`, `ClanTag::bonuses`, the clan socket router of Task 11.

- [ ] **Import** `01-clan-buildings.csv` (346 rows: 15 buildings, up to 12 levels, both official versions) and `01-clan-building-materials.csv` (2,528 rows, upgrade and repair) from `docs/research/web/tables/`. Every row is official (F31129). The player guide's version of the Main Hall is only a local file and is not imported (K220 (4)). Building ids, levels and prerequisites come from the client's `DT_ClanBuildingInfo` (227 rows; it has no costs) into `content.clan_building` and `content.clan_building_requirement`; where the `prerequisites` column of the CSV differs, the row is listed and the official text wins. Material names are resolved against the item data: 37 of the 39 names exist; `Onyx Stone` (probably `Onyx Block`) and `Tanned Bear Leather` (probably `Tanned Leather (Bear)`) need an alias row, `guessed`; `Fabric` and `Cotton Yarn` stand for 4 items each and the blueprint for 9: the import lists the candidates and the choice is written down, never taken silently. A building level without a cost cannot be built. Tests `every_building_level_has_a_cost_or_is_listed`, `every_material_name_has_one_item`, `galantis_is_twenty_times_the_gold_of_aarvad` (a check of the copy; its one printed exception is Tavern level 1).
- [ ] The setting `clan_building_cost_version` picks the version, Aarvad (K227 (3)); changing it needs no import and touches no building already started.
- [ ] **Main Hall:** members +1 a level for levels 1–4, +2 for 5–8, +3 for 9–12 (together 24). Clan grade by hall level: 1–2 = 1, 3–4 = 2, 5–7 = 3, 8–9 = 4, 10–11 = 5, 12 = 6. Tests `hall_twelve_allows_54_members`, `grade_follows_the_hall`.
- [ ] **Upgrade:** price and materials (out of the Warehouse) leave the clan and `upgrade_ends_at` is written in one transaction, conditional on level and balance. The end is reached on the injected clock and once at boot. Only the `ClanActor` writes. From hall level 3 the Library and the Treasury must stand one level below it; the other prerequisites come from the table. Leader and assistants build, upgrade and repair. Messages: `building`, `building-upgrade` with `id` and `type` `cancel` or `repair`, `get-building-levels`, `buffs` with `action` `active` (RE 7-28). What a stopped construction gives back is question R9; until then `cancel` is refused. The speed-up items (`store {name: 'UseSpeed', action: 'use', resource_id, building_id}`) are built (K242 (2), Task 12c). Tests `two_upgrades_pay_once`, `an_upgrade_survives_a_restart`, `a_member_without_the_right_is_refused`, `disband_ends_the_buildings`, `hall_needs_library_and_treasury`.
- [ ] **Bonuses** of the other buildings enter through `ClanBonuses` after a leader or assistant activates them; again after 24 h (F 17974). How long one lasts is only on the server (P6-R2) and goes to online research. Until then nothing can be activated. Test `building_bonus_reaches_online_members`.
- [ ] **Warehouse** (building 13): the clan's store of building materials. 4 kinds of material at level 1, 2 more per level, 26 at level 12; Main Hall 1 needs exactly 4 kinds. Any member donates with `deposit {type: 'ITEM', value, quantity}`; it cannot be taken back (C14). Accepted are the items that a building needs, not bound and not protected (K227 (2)); others are refused. `value` names an item kind, so the pieces leave the donor's stacks from the lowest slot on. Item out of the bag, count up and log row are one `ClanRecord`. The list is `warehouse_slot` and the entries `{type, id, resource_id, resource_quantity}` (RE 7-28); `id` is our row's item kind, as the client sends back item kinds only. Tests `a_donated_material_leaves_the_bag_once`, `a_full_warehouse_refuses_a_fifth_kind`, `a_bound_material_is_refused`, `a_protected_material_is_refused`, `an_upgrade_racing_a_donation_counts_once`, `materials_end_with_the_clan`. It has **no** grade or premium condition: see "Two stores", question U12.
- [ ] **Clan shop** (C13; `store {type: 'shop'}`, `store {name: 'ITEM', action: 'buy', id, quantity}`; only the leader buys, into the Warehouse): its goods and prices are sent by the server and are in no source yet (R9). It is built when they are found, once, and directly into the Warehouse. Until then the shop answers with an empty list. `store {action: 'history', page}` shows the donations from `clan_log`.
- [x] **As built (unbuilt, 2026-12-22).** No `ClanRecord` of its own per task and no new tables: the rows of Task 3 and content/0260 serve. `ro-content` `clan_building.rs` loads both price lists, `ClanRules::cost_version` picks one; the row `clan_building_cost_version` in `content.mechanic_setting` waits for its key. Owner: `social/clan/{building,sweep}.rs`. A bonus runs 3 hours, waits 24 hours and wants a repair after three times (recorded socket); Main Hall, Warehouse and Marketplace have no repair on the official page and are always on. The bonuses are in `ClanTag::bonuses` with their ends, summed by the recalc (`player/stats/clan.rs`), which also drops each at its last second. Windows: `ro-social/src/clan/buildings.rs`, keys in `docs/phase-6/re-clan.md`. A clan without a Warehouse stores 4 kinds (guessed): the first Main Hall and the first Warehouse need four. Not sent at first: `Client_UpdateClanBonusses` and `Client_ClanGradeUpdate`; both are sent since (`instance/clan.rs`, `social/clan/wire.rs`), and the speed-ups and the clan shop purchases are built (`social/clan/speed_up.rs`). Refused by a line until R9: `cancel`, `delete` (corrected by the Phase 6 close audit B-8, P9-421).
- [ ] Commit `feat(clan): buildings and warehouse`.

### Task 12c: Clan Premium and the Clan Bank (K227 (2))

Newer than our client build (F 31205, 16 December 2026; PN 17.0.0), so its windows know neither the product nor the condition. `ClanManage` only names the two rights "Clan Bank - Deposit Items" and "Clan Bank - Withdraw Items" (C15).

**Files:** create `crates/ro-game/src/social/clan/{premium,item_bank}.rs`; test `crates/ro-game/tests/clan_premium.rs`, a case in `anti_dupe/clan_bank.rs`.

- [ ] **Product:** 10,000 Rise Cash out of the clan's balance (`game.clan.cash`, filled by donations), 30 days, only the leader (F 31205); the four numbers are settings. `premium_ends_at` and the balance change in one conditional update. Buying again while it runs adds 30 days to the end (guessed). Tests `premium_is_paid_once`, `only_the_leader_buys`, `too_little_clan_cash_is_refused`, `a_second_purchase_extends`.
- [x] **How the leader buys (PN 17.0.0):** in the clan shop. Its window exists in our build and shows what the server lists, so Clan Premium is an entry of `store {type: "shop"}`, and `store {name: "ITEM", action: "buy", id: "13", quantity: "1"}` buys it. The number 13 is ours (guessed); the name says that the price is Rise Cash, as the window shows no currency. One at a time. **Blueprints** are sold there too, 1,000 Rise Cash each, into the Warehouse (entry 4); a purchase names the pieces that lay there before, so it is never applied twice. **Speed-ups** are the entries 5 to 12 (K242 (2)): `social/clan/speed_up.rs`, `clan_building.sped_up_seconds` (game/0512), limit 50 percent (guessed).
- [ ] **Effect:** +20 % experience, +5 % gold, +5 battle points for every member while it runs, through `ClanBonuses`. The client shows them where it shows every clan bonus: `Client_UpdateClanBonusses` has exactly these fields. The animated name needs a client that knows it (R10): not sent. The end is reached on the injected clock and once at boot; members are told by a server line. Tests `premium_bonus_reaches_every_member`, `premium_ends_on_time_across_a_restart`.
- [ ] **One free faction change of the clan:** `premium_nation_change_used` holds it. What the official change moves (all members at once, the ally, the condition of being offline) is in no source: refused and logged until it is found, listed for online research.
- [ ] **Clan Bank:** clan grade 3 and a running Clan Premium for every deposit; without them the refusal is a server line. All deposit; leader and assistants withdraw. Not in: what `may_not_be_traded` refuses (bound K195 (1), protected K193 (1), test shop K59, rented) and timed items (guessed), so nothing can expire in the bank. When the premium ends, items stay; withdrawing remains possible, depositing not (guessed). An item keeps its serial and lies in container 103 with `clan_id`; both directions are a `ClanRecord`. Slots: 160, 5 pages of 32 (PN 17.0.0, picture 71). Tests `the_bank_needs_grade_and_premium`, `a_bound_item_cannot_be_deposited`, `a_protected_item_cannot_be_deposited`, `a_timed_item_cannot_be_deposited`, `a_member_cannot_withdraw`, `two_withdrawals_give_one_item`, `a_disband_racing_a_withdrawal_gives_one_item`, `unknown_outcome_of_a_deposit_leaves_one_item`, `unknown_outcome_of_a_withdrawal_leaves_one_item`, `an_ended_premium_keeps_the_items`.
- [ ] The table change for container 103 and the bank's messages wait for the client build of 17.0.0 (R9). **Coins (new, PN 17.0.0):** a column of their own is approved (K240 (1)), `game.clan.bank_gold` (`clan.md` section 7); built after the comparison with the official schema.
- [ ] **Clan symbol (PN 17.0.0), open, Phase 8:** 100,000,000 coins from the treasury, clan level 5, an uploaded PNG, JPG or BMP that the client brings to 24x24, only the leader. An upload needs its own checks: type and size read from the picture itself, decoded and written anew, a limit per clan, a report and a removal by an administrator. Until then `symbol` stays the number of an emblem.
- [x] **As built (unbuilt, 2026-12-22).** `social/clan/{premium,item_bank}.rs`, `ro-db` `repo/clan/item_bank.rs`, migration game/0510 (approved, K240 (1): `game.inventory_slot.clan_id`, place 103). The premium is bought through the clan shop; the bank is a command of the owner that no client request reaches yet (R9). The deposit writes the duration the server's memory knows before the item moves, so a partly used pack comes out as used as it went in. A clan with items in its bank cannot be disbanded (guessed).
- [ ] **17.0.0, in this order, each once its keys are read (`re-clan.md`, "17.0.0"):**
  1. *The bank itself, built without its requests (2026-12-22, unbuilt):* one member at a time (`social/clan/bank_lock.rs`, in memory, 2 minutes, guessed, not renewed by use); the lock ends with a close, the entry into the lobby or a lost connection, a kick, a leave, a disband and the time. `BankOpen` answers with the bank or with the name of who has it. A slot can be chosen, parts of stacks go in and out, a stack can be moved or exchanged (every member, guessed). Coins: `BankCoins`, `game.clan.bank_gold` (game/0511): every member puts in while grade and premium hold, leader and assistants take out, no donation, no disband with coins. Tests in `ro-game/tests/social/bank.rs` and `ro-db/tests/clan_repo.rs`.
  2. *The "Storage" tab:* the moves over the zone (`OnClientClanBanka…`), pushes and log over the clan socket, with the commands of step 1 behind them; waits for section 5, questions 1 to 4, of `docs/data/official-schema-check.md`. Each push carries a number, as the client passes over one it has seen. The log comes from `clan_log` with the filters all, deposited, withdrawn.
  3. *Premium in the HUD:* the premium's fields in the own clan's object and a push when it is bought or ends.
  4. *Symbol (Phase 8):* a version per clan, asked for in lists; the upload with the checks named above. A list is limited, and a picture is sent only to a client with an older version.
  5. *Free race change:* no message is known; nothing to build.
- [ ] Commit `feat(clan): premium`, later `feat(clan): item bank`.

**The bank wired (2026-12-23, not compiled):** the eleven calls of client 17.0.0 (the records Phase 4 wrote in `modular_player_character_c.toml`, numbered only in the layer of 2026-12-17, so they work only with the new client). `social/clan/bank_desk.rs` is the window of one client: it turns slots into the serials the client was shown, maps refusals to `EClanBankaPortalResult`, close reasons to `EClanBankaCloseReason`, and names the official log number. A plain member may not move stacks inside the bank any more (`MoveItemDenied`). A session ends with Clan Premium too, and opening again does not renew it. Guessed: the length of a session (2 minutes), `bType`, what the client does on a success result.

### Task 13: cape and alliance

**Files:** Create `crates/ro-game/src/social/clan/{cape,alliance}.rs`; test `crates/ro-game/tests/clan_cape.rs`.

- [ ] Cape: buy with the right `ClanRight::Look` from the clan's balance, paid in gold and donated battle points (PN 8.0.0) at the price and pay type in `content.clan_cape`, imported from the client's own table (P6-R2) and checked on the server. A pay type the clan has no balance for is refused and listed. The look follows the clan grade; one transaction for balance and `cape_id`. Observers get `Client_ClanCapeSkinUpdate` and later joiners the id in `clan_membership_set.player_cape_skin_id`. The `NPC_C` copy of the record is in this phase by K207 (4): implemented and tested as the player's copy, sent only if an NPC wears a clan's cape. An id outside the table is refused.
- [ ] Alliance: `clan_alliance_id` in the membership record, one clan as parent and **one** ally as child (the client's `alliance_parent` and `alliance_child` words; one ally by PN 12.0.0). Same nation, both leaders agree, quit or remove by a leader (`alliance {action: 'quit' or 'remove', clan_id}`); `alliance_left_at` then blocks both clans for 7 days (PN 12.0.1). During castle war it is refused: a check that answers "no war" until Phase 7. No war effect here: the war zones are Phase 7.
- [ ] Tests `cape_is_paid_once`, `cape_reaches_a_late_joiner`, `disband_with_an_ally_is_refused`, `a_second_ally_is_refused`, `a_week_without_a_new_ally`, `an_alliance_never_forms_a_cycle`. Commit `feat(clan): cape and alliance`.
- [x] **As built (unbuilt, 2026-12-22).** `ro-content` `clan_cape.rs`; `social/clan/{cape,alliance,lists}.rs`; `ro-social` `clan/windows.rs`; tests `ro-game/tests/social/alliance.rs`, `ro-social/tests/clan_service.rs`.
  - Cape: only those with a price are listed; numbers above 100 are nation 1's, as the client shows them. A cape worn before is paid again (guessed).
  - Alliance: the clan that asks leads (guessed). The question waits 30 seconds in memory (guessed: that of an invitation) and is looked up by the clan that asked; `accept_hash` carries that clan's number and gives no right. The war check is Phase 7's.
  - With it the rest of Task 11's windows: lists of clans, one clan, applications, terms, invitation over the socket, the diary (texts ours), and the pushes `join-clan`, `quit-clan`, `update_clan`. `requirements` of `update-clan` is read and not stored: no column, and its meaning is open.

---

## Friends

### Task 14: friends and status

**Corrected 2026-12-22 (written, unbuilt):** the friends run over the **clan socket**, not over the RPCs this task first named: event `friends` with `list`, `invite {name}`, `accept {hash}` and `delete {id}` (`docs/phase-6/re-friends.md`, last sections).

**Files:** `crates/ro-game/src/social/friend/{mod,task,requests}.rs`, `social/{roster,companions}.rs`, and the files both tasks share (Task 8); test `ro-game/tests/friends.rs`.

- [x] An invitation reaches the other player as `message {event: friend, name, hash}`; it is accepted only with its `hash`, for 60 s (guessed). There is no message to decline: it ends with its time. Both rows commit together; removal takes both.
- [x] List limit 100 (guessed). Names offline, unknown or renamed have one answer. The other nation is open (U9, a setting).
- [x] Online state from `subscribe_presence`. When it or the list changes, the client gets `message {event: friends, sub_type: friendlist_changed}`, at most every 5 seconds, and asks again. A friend's zone is **not** shown: the window has no place for it. `Server_SetStatus(IsAway)` sets the replicated `IsAway` flag and nothing else.
- [x] The four c2s friend RPCs (`Server_FriendAddRequest`, `Server_InsertFriendVerification`, `Server_RefreshFriendListRequest`, `Server_RemoveFriend`) are named by no asset: refused by name as a violation (K219 (7)). The four s2c ones are not sent: the socket carries it (pending the user's word, as K218).
- [x] `Server_isOnline` is not about friends: it opens a whisper window. It moved to Task 5.
- [x] Block: the list (50 names and its kinds, C3) belongs to the **client**, which hides the lines itself. The server enforces only the trade block it is told (Phase 4).
- [ ] Stage B: generate, build, red and green, commit `feat(social): friends`.

---

## Market

### Task 15: market core — escrow, orders, box

**Files:**
- Create: `crates/ro-game/src/social/market/{mod,listing,order,claim,rules}.rs`, `crates/ro-game/src/instance/market.rs`, `crates/ro-game/src/persist/queue/market.rs`, `crates/ro-db/src/repo/market/{commit,check}.rs`
- Test: `crates/ro-game/tests/market.rs`, `tests/anti_dupe/market.rs`, `tests/anti_dupe/sim/market.rs`, `crates/ro-db/tests/market_repo.rs`

**Interfaces — Produces:**

```rust
pub enum MarketStep { ListSale { item: ItemSerial, amount: i32, unit_price: i64 }, ListBuy { item_id: ItemId, amount: i32, unit_price: i64 },
    Buy { listing: ListingId, amount: i32, to: Destination }, Fill { listing: ListingId, item: ItemSerial, amount: i32 },
    Cancel { listing: ListingId }, Collect { claim: ClaimId } }
pub enum Destination { Bag, Box }                     // Buy at a stall: Bag; in the marketplace: Box
pub struct MarketRecord { pub actor: Option<ItemTxnRecord>, pub listing: Option<ListingDelta>, pub claims: Vec<ClaimInsert>, pub collected: Option<ClaimId> }
pub enum MarketRequest { Reserve(MarketStep), Settle(Reservation, Result<(), ItemTxnFailure>) }   // through MarketPort; answers: SocialInput::{Reserved, Refused}
```

**The rule of the design:** a market transaction changes the bag and gold of **one** character, the one who acts. The other side only ever gets a row in its box. An offline seller therefore needs no lock, no memory update and no second instance.

| Step | Acting player's Exchange | Same transaction |
|---|---|---|
| List a sale | item leaves the bag | the item (or a split-off part) moves to container 100, listing inserted |
| List a buy order | gold down by price × amount | listing inserted with `escrow_gold` |
| Buy in the marketplace | gold down by price × amount | `amount_left` down under a condition; bought item to the buyer's box; gold minus tax to the seller's box |
| Buy at a hired merchant | gold down, **item into the bag** (`ClinetPazarSatinAlNativeSuccesItem` writes gold and item back) | `amount_left` down under a condition; gold minus tax to the seller's box |
| Fill a buy order | item leaves the bag | `amount_left` and `escrow_gold` down; item to the buyer's box; gold minus tax to the filler's box |
| Cancel, expire (a cancelled buy order returns its deposit) | none | listing deleted; rest of the item or gold to the owner's box. No acting player: the `MarketActor` commits it itself |
| Collect | item or gold enters the bag | claim deleted |

- [ ] **Flow:** the instance asks for a reservation, the actor checks and locks the amount, the instance builds the transaction and queues the job, the answer comes back as an input and the actor settles. The database repeats the check: `amount_left >= n AND unit_price = p` in the update; no row changed means refused.
- [ ] A reservation ends by the rules of Task 4; the listing and the character's claims are read again. The amounts of a cancel, an expiry or a closing stall are taken from the row in SQL, never from memory. Tests `a_dropped_reply_does_not_lock_the_listing`, `an_expiry_returns_what_the_row_holds`.
- [ ] **What may be listed:** the trade rule `may_not_be_traded` (bound, protected K193, test shop K59, rented), the item's own sale flag, not equipped, durability kept. Pending decrements of used items go into every market transaction (market part of G-P3-144).
- [ ] Prices: above 0; `price × amount` checked, at most 2,100,000,000 in total per stall or order set (C9); the same item may not have two prices (C10). Tax: setting, 3 % out of the **seller's** proceeds, for the hired merchant and the marketplace, and out of the filler's in a buy order (PN 9.5.0). The buyer pays the listed price and nothing more: the confirm prompt C7 only shows a rate, and no client body adds it (P6-R7). Rounded up (guessed), logged as `MarketTax`. Proceeds of 0 (a sale of 1 gold) write no claim. Test `a_sale_of_one_gold_leaves_no_empty_claim`. The same rate goes out in `GameShopTax` and in each `GameAHTax` entry, so the windows show what is taken. Reductions by premium or clan bonus exist in the client without a known value: none until a source names one. Test `the_buyer_pays_only_the_listed_price`. Test `sale_of_38850000_pays_37684500`.
- [ ] Box: 256 slots (guessed). Every reservation books the slots it can need in the worst case: a sale 1; a buy order `ceil(amount / stack size)`; a purchase in the marketplace the same. Free slots = 256 − claims − booked. Only the `MarketActor` gives out slot numbers of container 101. Settling or ending returns what was not used. Gold claims, the clan refund among them, have no slot. One entry is collected whole or not at all; an entry that does not fit (room, weight, gold cap) stays and the others can be taken. Tests `a_buy_order_of_unstackable_items_books_a_slot_each`, `a_purchase_into_a_full_box_is_refused_before_the_gold_moves`, `a_claim_above_the_gold_cap_stays_whole`.
- [ ] A stack sold in parts: the buyer's part is a new serial, the rest keeps its own. Runes, durability, flags and expiry travel with the item.
- [ ] Expired items: the sweep of `item/expiry.rs` reaches only what an online player holds. So the `MarketActor` ends items in containers 100 and 101 itself, on the injected clock and once at boot, through that module's `removal`: one transaction deletes the slot, the item and its listing or claim, conditional on the serial and the place, and writes `DeleteOperationExpirationItemTimeOut` for the owner. An item whose time has passed cannot be bought or collected, even before the sweep. Tests `an_expired_listing_cannot_be_bought`, `an_item_of_an_offline_seller_expires_with_its_listing`, `an_expired_claim_is_removed_once`.
- [ ] The economy log has a balanced pair of rows for every step; tax is the only gold that leaves.

**Own test list (escrow, crash, unknown outcome):**
- [ ] `two_buyers_race_for_the_last_piece`; `buyer_and_cancel_race`; `price_changed_after_the_window_opened_is_refused`
- [ ] `crash_before_commit_leaves_both_sides_unchanged`; `crash_after_commit_shows_the_purchase_after_restart` (the memory state is dropped and rebuilt from the database)
- [ ] `unknown_purchase_outcome_freezes_the_listing_until_reread`, once with the commit present and once absent; `unknown_list_outcome_never_leaves_the_item_in_bag_and_escrow`; `unknown_collect_outcome_pays_once`
- [ ] `final_save_after_unknown_outcome_does_not_restore_the_item`; `transfer_waits_for_the_market_job`
- [ ] `seller_offline_gets_the_gold_in_the_box`; `seller_cannot_buy_the_own_listing`; `full_bag_keeps_the_claim`; `gold_cap_keeps_the_claim`
- [ ] `sum_of_items_and_gold_is_constant_minus_tax` as a property test over random steps
- [ ] `market_never_duplicates_under_faults`: `AntiDupeSim` with all six steps, trades and saves mixed, 100,000 steps, faults at every commit
- [ ] Mutation checks: remove the amount condition, the settle on failure and the box capacity check; each must turn a named test red.
- [ ] Commit `feat(market): escrow core`.

### Task 16: player stall

Two parts, each with its own worktree, review and merge. **T16a:** asking and opening, attended stall, viewing, buying, observers. **T16b:** hired merchant, buy stall, box window.

**Files:** Create `crates/ro-game/src/stall/{mod,open,view,buy,wire}.rs` (T16a), `stall/{offline,buy_stall,collect}.rs` (T16b), `crates/ro-game/src/zone/stall.rs`; modify `instance/dynamic.rs`; test `crates/ro-game/tests/stall.rs`, `tests/anti_dupe/stall.rs`.

**Interfaces:** Consumes Task 15 and `MerchantProxyLiteCRep`. Produces `Stall { owner, kind: EPazarOpType, items, viewers }`.

- [ ] **Asking and opening:** `AskServerIfPazarCreationAllowed` → allowed, or `ClientPazarCreationNotAllowed`. Checks: alive, not trading, not mounted, not in a PvP or event map, no other stall or character within 3 m (C11; PN 4.3.0). The live client sends `ServerPazarKurNativeV2`; `ServerPazarKurNative` has the same fields and takes the same path (P6-R7); refusal is `PazarKurmaFailed`.
- [ ] **Attended stall:** the owner stands still. The items stay in the bag, locked. A purchase is the two-sided Exchange of the trade (`TradeRecord`, `push_trade`) with buyer and seller in the same instance, so no escrow. No tax: the setup window says "Tax (0%)" for it, and C8 ties the tax to the hired merchant. Logout, death, a teleport or a disconnect closes the stall and frees the items.
- [ ] **Hired merchant (offline):** the items go to escrow through Task 15 and `game.market_stall` keeps the place. A `MerchantProxyLite_C` stands there with `UpdatePazarPreview`; it is spawned again after a restart on its channel. If that channel is not open, it stands on channel 1. Test `offline_stall_returns_to_its_channel`. The owner may log out. It stands 24 hours with Craft, Battle, Farm or XP and 8 hours with Elite or no premium (PN 14.0.0); Royal 24 (guessed). `closes_at` is fixed at the opening, and the end returns the rest to the box, also when it passed while the server was down. Test `merchant_closes_at_its_time_across_a_restart`. `ServerOflinePazarClose` returns the rest to the box.
> **Replaced 2026-12-22 (Task 17, client bytecode):** there is no buy stall. `ServerBuyPazarKurNative` makes buy orders of the marketplace; the next item is not built (`docs/phase-6/re-market.md`, last section).
- [ ] **Buy stall:** gold in escrow, opened with `ServerBuyPazarKurNative` and filled through Task 15's `Fill`; the record a filling player sends is still open (R7), so filling is refused until then. Elite premium cannot use it (official shop text).
- [ ] **Viewing:** `GetPazarPlayerServer`, `GetPazarOflineServer` → `SetPazarPlayerClinet` and `PazaraBakiyor`; `ServerGetPazarItem` → `ClinetPazarItemRecv`; `CloseMerhantBakan` ends viewing, `CloseMerhantKuran` tears the stall down in the order of the server body: viewers `PazarItemlerBittiSatinAlan`, items back, `PazarItemlerBitti`, `PazatKurmaInvYenileme`.
- [ ] **Buying:** `ServerPazarSatinAlNative` → `ClinetPazarSatinAlNativeSuccesItem` or `ClinetPazarSatinAlNativeFailed` (code from `EAuctionHouseErrorCode`; that the stall uses the same list is guessed). Range 10 m to the stall, as the trade uses. Price, item and amount come from the stall on the server; the client's copy must match or the purchase is refused. The item goes into the bag, at an attended stall and at a hired merchant. Test `a_purchase_at_a_merchant_lands_in_the_bag`.
- [ ] Observers: `MultiCastPazarPreview`, `actor_merchant_state_update` (TCP 0x84, `MerchantState`), also for players who arrive later. `PazarItemCekilldi` when a line is sold out or withdrawn.
- [ ] Box window: `ServerGetofflineinventory` → `ClientNativeOfflineShopInventorty`, `ServerGetOfflineInventorySlotItem` collects, `ClientNativeNewOfflineShopItem` announces a new entry.
- [ ] **Tests:** `attended_sale_moves_item_and_gold_together`; `two_buyers_at_one_attended_stall`; `locked_stall_item_cannot_be_dropped_traded_or_used`; `owner_disconnect_during_a_sale_settles_once`; `offline_stall_survives_a_restart`; `shutdown_closes_attended_stalls_without_loss`; `buyer_out_of_range_is_refused`; `forged_price_is_refused`; `late_observer_sees_the_stall`; the simulation of Task 15 with stall steps.
- [ ] Commit `feat(market): attended stall` (T16a) and `feat(market): hired merchant and buy stall` (T16b).

### Task 17: marketplace (auction house)

**Files:** Split `crates/ro-social/src/auction.rs` into `auction/{mod,wire,query}.rs`; create `crates/ro-server/src/wiring/market.rs`, `crates/ro-game/src/zone/market.rs`; test `crates/ro-social/tests/auction.rs`, `crates/ro-game/tests/marketplace.rs`.

**Interfaces:** Consumes `MarketHandle`, `SocketIdentity`. Produces `trait MarketService` in `ro-social` with `open`, `close`, `page`.

- [ ] The marketplace lists the hired merchants' items and the buy orders from Task 15's store; there is no second store.
- [ ] Socket: `pazarItems {character_id, session_key, hash}` binds the socket to a verified session (`hash`: 32 characters, formula unknown; its form is checked, a mismatch is not judged, and the session key decides); `pazarMessage {MessageType 0/1, PazarType 1/2, RightClickedPlayerId, ZoneId}` → `{data: [{PlayerID, ZoneID, MerchantInfo}]}`, one entry per seller (both shapes from recorded sessions). `MerchantInfo` is a JSON string inside the JSON. A reply is built once per change and shared, not once per viewer. Its inner list `pazarItemler` holds price and item with its rune slots. Test `hidden_data_is_not_in_the_reply` (no account, no session, no address).
- [ ] Sell and buy orders, `AuctionHouse_Give_Items`, `AuctionHouse_Remove_Items`, `AuctionHouse_Buy_Items`, `AuctionHouse_Remove_BuyPazar_Items`; refusals carry `EAuctionHouseErrorCode` (P6-R7): 6 not found, 9 already sold, 10 too few, 11 wrong price, 12–17 and 29 order limit by premium, 18–20 zero price, items or gold, 26 not enough money. `ClientRefreshAuctionHouse` and `MultiCastAHPazar` after a change.
- [ ] My Orders: `ServerGetAuctionMyOrders(CheckForAutoRemove)` → `ClientReceiveAuctionMyOrders(MyOrders, AuctionHouseType)`. An entry holds the item, price, type and an order state `bFlag`, and no reason; what the window does with each value of `bFlag` is question R7; until it is answered the list is not sent and the box is reached through the stall's box window (Task 16b). With `CheckForAutoRemove` true the call first moves ended orders to the box. After a purchase `NotifyAuctionHouseUser` refreshes the orders and writes log type 16 (server body).
- [ ] **Open orders** per premium kind, as settings. Sell: none 8 (the general limit of PN 4.3.0, guessed for today), Elite 8, Royal 12 (client data), Farm, XP and Battle 16, Craft 20 (K189, confirmed by F 31075), Complete 15 (official shop). Buy: Farm, XP, Battle and Craft 16, Elite none (F 31075); not named and guessed: no premium none, Royal 12, Complete 15. The client data's 0 for Elite and none is older. Selling **to** a buy order needs no premium. The refusal uses the matching `Prem_Max_Items` code. When a premium ends, existing orders stay and new ones are refused. Closes G-P4-51.
- [ ] **Where and who:** `Buy` and `Fill` in the marketplace only while the player stands in Dorion, not on channel 10; reading the list and My Orders works anywhere (guessed). Buying directly at a stall is not bound by it. Listing a sale from level 40. A search needs 3 letters. Tests `purchase_outside_dorion_is_refused`, `purchase_on_channel_10_is_refused`, `search_with_two_letters_is_refused`. Dorion opens as many channels as the operator sets; the rule is about the number 10 and does nothing while fewer are open. Test `channel_9_may_buy`.
- [ ] Order time: 48 hours with Craft or Complete, otherwise 24, fixed when the order is made. The market actor ends it on the injected clock and returns the rest to the box.
- [ ] Tests `limit_by_premium_kind`, `elite_cannot_make_a_buy_order`, `premium_end_keeps_orders`, `expired_order_returns_to_the_box`, `order_of_an_offline_seller_sells`, `an_unbound_socket_gets_no_list`, `ten_thousand_listings_reply_in_pages_or_within_budget`. Commit `feat(market): marketplace`.

- **As built (unbuilt, 2026-12-22).** `ro-game`: `social/market/{listing,orders,merchant}.rs` (orders made at once, their figure, the lists), `stall/marketplace.rs` (terms, own orders), `instance/market_desk/marketplace.rs`. `ro-social`: `auction/{mod,wire}.rs` with `trait MarketService { sellers, not_ordered }`. `ro-server`: `marketplace.rs`. New table `game.market_order_place` (game/0521, approved, K246). Differences:
  - The lists also show stalls whose player stands behind them, as the client's text says.
  - One answer holds at most 200 lines, the newest first; there are no pages, because the window has none. A request before the session is verified waits for it.
  - Only one kind of orders is open at a time, as in the client's window, so `HasOrders` refuses before the limit does.
  - The limits and hours are constants of `stall/marketplace.rs` until the mechanics keys change (keys in the report).
  - `buy-market-blacklist` is answered and enforced (`market_not_ordered_file`).

---

## Points, travel, moderation

### Task 18: action points and the travel window

**Files:** Modify `crates/ro-game/src/player/`, `teleport/`; create `crates/ro-game/src/player/point_reset.rs`; test `crates/ro-game/tests/point_reset.rs`, `travel_window.rs`.

- [ ] This phase resets **action points only**, once a **month** (PN 11.0.3, 10.0.2, 12.0.1; official, by a maintenance in the first days of the month). Our moment is the setting `season_reset_day_of_month` = 1, at the time of `daily_reset_minute_utc` (22:00 Turkish time, K219 (5); the day and hour of the monthly reset are still Phase 7's question U13). This task creates and owns the setting; Phase 7 T25 reads it for the season, and the user's answer to Phase 7 U13 sets its value. `action_points_reset_day` holds the game day (Phase 5's `game_day`) of the last reset; a character whose day lies before the current period starts at 0, at the change for players online and at the load for the others. `Client_ResetPointCallback(ActionPoint)` to players online. The month is that of the date a game day carries (its start, Turkish calendar).
- [ ] **How it reaches the database.** `PointDelta` (Task 12) carries the action points earned and the game day they belong to. The save and every transaction that touches action points use one SQL rule: stored day in an older period than the delta's: the value becomes the delta and the day is written; same period: the delta is added; the stored day already in a newer period: the delta is dropped. No separate reset job is needed, and a late save cannot bring last month back. Test `a_late_save_does_not_bring_back_last_months_points`.
- [ ] Daily and season battle points, their columns, their reset and the callback's kinds 0 and 1 belong to Phase 7 T25, which also closes G-P3-102 and G-P6-04. Tests `reset_happens_once_across_a_restart`, `offline_player_is_reset_at_login`, `a_new_day_inside_the_month_resets_nothing`.
- [ ] Every change of action points sends `SendClientActionPointsChange` (built by Phase 4 T28) with the new total. A price or donation writes `economy_log` kind 4; points from kills write no log row and go with the save (K171), including the awakening of Phase 4 Task 27, whose record is still open (G-P4-70, G-P4-96).
- [ ] Action points from kills (G-P3-103): a **player** kill gives 8, divided by the members in range (PN 11.0.3, 12.0.0), rounded down; the range is 50 m (guessed). The same-victim limit of Phase 3 applies. Group bosses are Phase 7. **K324:** an ordinary monster gives none, whatever its `action_point` row says; the listed bosses give the official values (solo dungeon 10 to 20, group dungeon 80 to 160 by difficulty, Thalgor 250 to every player within 50 m; `progression::action_points`), a dungeon marking its boss (`Npc::listed_boss`, Phase 7); the split among members in range is the same (guessed). Tests `a_player_kill_gives_eight`, `a_party_shares_the_action_points_of_a_listed_boss`, `thalgor_gives_every_player_in_range_its_points`, `the_party_divides_the_points`.
- [x] **Travel window, corrected 2026-12-22 from the client's Blueprints (`re-clan.md`, last section):** `teleport-event {action: "servers"}` asks for the zones of a PvP server that several game servers share, not for our channels. We have none, so the answer is an empty list and the gate shows its own places. `Server_GetServerList` is called by no window and is refused by name; `Client_GetServerList` is not sent. The channels of a zone are Phase 2's channel window. A shared PvP server would be a task of its own (Phase 7). Test `the_gate_is_offered_no_shared_pvp_server`. Closes G-P6-10.
- [x] **As built (unbuilt, 2026-12-22).** `player/points.rs` (the month), `instance/action_points.rs` (kills, the pass once a second), `ro_db::PointDelta::brings_month`, `CharacterRow::action_points_reset_day`; tests `ro-game/tests/save/points.rs`, `quest_kill.rs`, `death/pvp.rs`, `ro-db/tests/progression_save.rs`.
  - A month that ends is saved at once, so that a purchase never takes from last month's points. A purchase or an awakening that takes action points sends what is not saved yet before it.
  - A player kill gives them only where the zone rewards kills (guessed). For a monster the one its box belongs to earns them, with its party (guessed).
  - The day and the hour are constants of `PointCalendar` (the 1st, 22:00 Turkish time) until the mechanics keys change: `season_reset_day_of_month`, `daily_reset_minute_utc`. The range is the gold's 50 m.
- [ ] Commit `feat(player): action points and travel window`.

### Task 19: moderation

**Files:** Create `crates/ro-game/src/player/punishment.rs`; modify `gm/`, `ro-social/src/chat/route.rs`; test `crates/ro-game/tests/punishment.rs`.

**Interfaces — Produces:** `Punishments::active(kind: EPunishmentTypes, now) -> bool`, loaded with the player.

- [ ] `game.character_punishment` exists; a row belongs to a character **or** to an account, and the reader loads both. Test `an_account_ban_holds_for_every_character`. This task owns its reader and the login check; Phase 8 T19 extends that reader. Apply it by its kind (P6-R6): 1 login; 2 all chat, 3 whispers only, 4 all but whispers; 6 trade and merchant, 7 trade, 8 merchant; 21 party. `PunishmentStartAt` and `PunishmentEndAt` are Unix seconds, and no end means without end. GM commands give and lift one through the admin path, with an audit line. A mute also stops the party, clan and alliance lines.
- [ ] `ReportPMChat(TargetUserName, LogTitle, LogBody)` → `game.chat_report`: length limits, 5 per hour per player (guessed), body never in the server log.
- [ ] `Client_UpdatePunishment`, `JailEscape` and `Client_TeleportBlockStatusRep` stay with Phase 8 T19. For it (P6-R6): the jail is zone 5500, `JailEscape` asks to leave it, kind 9 forbids teleports, and what sends a player to jail is not in the client. `PunishmentParameters` is sent empty (guessed). `VerifyRank` (0–3) is given by an administrator only and stays 0. G-P1-24 closes with a capture of a punished character.
- [ ] Tests `mute_ends_on_time`, `trade_ban_covers_stall_and_market`, `a_player_cannot_punish`, `report_flood_is_limited`. Commit `feat(gm): punishments and reports`.

**As built (2026-12-23, not compiled):**

- One entry point: `ro-server` `moderation::Moderation::change(gm, order)`. It verifies the caller from the row of its account in the transaction of the change (`ro-db` `PgModeration::change`, `change_in` for a caller with its own transaction), writes the audit line and calls `WorldHandle::punishments_changed(account)`. A GM (authority 0 or 250) cannot be punished.
- Read at the login, at the selection, at every zone entry and after a change; asked in memory with the time of the request. The order of a gift reads the rows (it writes to the database anyway).
- Login ban: `/login`, `/select-character`, the zone entry; an online player is disconnected with its final save, also when the ban starts later. An account ban ends the login session.
- Mutes: the chat task (every line), an item shown in the chat, the clan notice, the clan description, founding a clan and renaming it (its name is free text), the title in the party finder. Trade ban: request, answer, confirmation, an open window, gifts. Merchant ban: stall, hired merchant, marketplace, My Orders. Party ban: invite, accept, finder entry, question to a leader.
- The client's own line is `Client_UpdatePunishment` on the own pawn. `ReportPMChat` is served without an answer.
- Not covered: punishments of an address or a computer (`is_ip_address_affected`, `is_hardware_affected`: Phase 8, T-hardware), and the jail with its teleports (Phase 8 T19).

---

## Wave 6 — exit

### Task 20: end-to-end tests and the live test

**Files:** Create `crates/ro-server/tests/e2e_social.rs`, `docs/phase-6/live-test.md`.

- [ ] Three simulated clients through login, zone and sockets: party of three with a kill; clan created, joined, bank used, disbanded; friend added; item sold to an offline owner and collected; restart in the middle with the stores checked after it.
  - Part written in Phase 8 (P6-C6, `wip(unbuilt)` on `phase-8/e2e-social`, binary `ro-server::e2e_social`, category `db`): three clients, each from its own loopback address, through World's session and selection, the zone TCP login and the clan, chat and auction sockets: a whisper, the zone and the global chat; a party of three (records on each zone connection, World's view, a party line); a clan founded, joined by invitation, listed and its members shown, its price taken from the founder; a buy order in another player's marketplace window; a friend added. Without a UDP client: the party id comes from World's party updates and the buy order is written into the database before the boot. Still open here: the kill, the clan bank and the disband, the sale to an offline owner, the restart (questions row P6-C6-b).
- [ ] Load: 200 listings and 300 players in one instance stay inside the tick budget (spec §10).
  - Not in `e2e_social`: the load part is Phase 8 Task 30 (ro-bench, after the Phase 8 gate).
- [ ] Back up the database, import, start the new build and hand the list below to the user.

**In-game test list for the user** (two clients; the second can be a friend's or a second account):

1. *Party:* invite the second player, accept. Kill a monster together. Both should get experience, and the gold should be shared.
2. *Party loot:* pick up an item. The other player should see who got it. Roll the dice from the party menu.
3. *Party in two zones:* one player walks through a gate. The frame should stay, and party chat should still work.
4. *Party skills:* cast a party buff; use the skill that calls a member.
5. *Finder:* open the party search, publish yourself, find yourself from the other client, send a request.
6. *Clan:* create a clan (1,000,000 gold leaves your bag). Invite the second player, accept, look at the member list. Give and take the assistant role.
7. *Clan chat and notice:* write in clan chat from two different zones. Change the notice.
8. *Clan money and cape:* donate gold and points, check the totals (there is no way to take them back, as in the official game). Buy a cape and look at the clan member from the other client.
9. *Leave and kick:* kick the second player, who donated before. Half of the donation comes back: gold in My Orders, points at once. The clan name above the head should go at once.
10. *Friends:* add, accept, log one out and in again: the online mark should change. Remove.
11. *Block:* block the second player and let them whisper you: your window should not show it. Close trades in the settings and let them ask for one: it is refused.
12. *Stall:* open your own stall and sell to the second player. Then hire a merchant, log out, and let the second player buy.
13. *My Orders:* log in again, open My Orders and take the money (3 % less; the window may still say 2 %). Withdraw an unsold item.
14. *Marketplace:* add a sell order and a buy order, buy from the other client, collect both sides. Try one order more than your limit.
15. *Restart:* the server is restarted while a merchant stands. The merchant, the orders and the box should be the same after it.
16. *Travel window:* open it at the gate and change the zone.
17. *Buildings:* donate copper plates, copper sticks, oak planks and stone blocks, build Main Hall 1 (6 seconds), look at the member limit: 31.
18. *Clan Premium:* donate Rise Cash, buy it as the leader, look at the clan bonuses: 20 % experience, 5 % gold.
19. *Two players, one address:* both write in the clan chat; each line carries the right name.

### Task 21: final review and acceptance

- [ ] An independent review of the whole phase diff: anti-dupe (Tasks 6, 12, 12b, 12c, 15, 16), identity of the sockets (5, 11, 17), projections (4). Findings are fixed before acceptance.
- [ ] **Acceptance:** every row of the coverage table is implemented and tested in the matrix (K112), or carried by a user decision; CI `all` and `full` are green; the live list is passed by the user; the simulation ran with zero findings; the guessed register of the phase is approved; G-P6-08 is closed by the token, or the user has decided on the remaining case (Task 5, outcome B); no row of the skill matrix waits for a party or a clan.

### Task 22: closing scan and gate report (K215)

- [ ] Rebuild the graph and the implementation matrix. Compare catalog, matrix, gap lists and this plan by script.
- [ ] Enter everything missing into the plan of Phase 7, or of the phase that owns it, with row ids and the reason. Known candidates: the clan boss, the clan symbol of PN 17.0.0 (100,000,000 gold, grade 5; newer than the client build), the Clan Bank and the clan shop if their messages or goods were not found, the party experience capture, war effects of the alliance, unanswered peer questions.
- [ ] Update `future-phase-row-coverage.md`, the gap lists and the table documents. Correct the roadmap and spec §11.3 and §11.4, which still name mail.
- [ ] Write the gate report: done, missing, still to find, **what was carried and where**, and a short summary of the next phase. Stop there; Phase 7 starts only on the user's word.

---

## Carried by the Phase 4 closing scan (2026-12-23, K215)

Task 1 works through this list; where each line comes from: [`docs/phase-4/closing-scan.md`](../../phase-4/closing-scan.md).

| Id | What is carried | Task here |
|---|---|---|
| P4-C10 | **The party skills of Phase 4's skill review** (Task 38b): about 80 Mage and Priest rows whose buff or heal never reaches a member (group heals, Stone Skin to Aegis, Vitality to Chosen, Awe, Miracle, Invisible Curtain, Teleport, Recall, Swap), 50 more that also have a part of their own, 16 of Warrior and Rogue (Adrenaline, Sharp Eye for the party, Blink, Blood Sacrifice, Mark the Weakling). The rows with their findings stand in `data/skill-matrix/reviews/{mage-1,mage-2,priest-1,priest-2,warrior,rogue}.toml` | T7b: they are its list |
| P4-C11 | Phase 4 refuses a party skill at another player before any charge (`magic::gates::relationship`); before, it landed on the caster | T7b lifts it |
| P4-C12 | Friend Teleport and Summoning Scroll (items): the party, and the zone limit "PVE", which is not checked | T7b |
| P4-C13 | `BuffType` 55 (battle points) is **built** (Phase 4 T37): the step `buff_55_raises_battle_points` of T7b only checks it | T7b |
| P4-C14 | An awakening takes Action Points without telling the client (G-P4-96) | T18, listed there already |
| P4-C36 | Clan points in the member window: `ClinetGetGuildMemberInfo.Points` carries the clan's ranking points and `ClanPointFund` the pool donated with /guildDonatePoint, both `guessed` until a recording (K292). A GM's nation change of a clan member removes it from the clan; a clan leader must hand over the leadership first, else the change is refused (K306 (4)) | T10 |

---

## Questions for the RE peer

Gaps of TCP, HTTP and the sockets are answered by reading the client and the recorded sockets, not by a new recording (user's rule).

| No | Question | Blocks |
|---|---|---|
| R1 | **Asked, waiting.** Where does the token `md5(UserId + CharId + SecretKey)` travel: a handshake key or event of the chat socket, or the HTTP `Authorization` header only? | T5 binding, outcome A or B |
| R2 | Which JSON keys does each clan window read from `message`, per `MessageType`: ClanCreate, ClanDonate, Buildings, ClanRequestList, Status, Overview, Info, Name, Rankings? With type and meaning. The recorded logs hold 89 `message` events | T11, T12b answers |
| R3 | `ClanFlag`: is the tier shown anywhere, so that the binding is proven? | G-P6-03 |
| R4 | The names of the gold rates `+0x2AC` and of the clan object's `+0x3A4`; the net record that carries `OnClient_ResultPartyRoll`; does the gold split of `NpcItemGet` leave out merchants and the members that the generator excludes? | T6 (these only) |
| R5 | **Answered 2026-12-22** from the cooked Blueprints: both run over the clan socket (`party-seek`, `friends`), every key is known (`re-party.md`, `re-friends.md`, last sections) | – |
| R6 | `PunishmentParameters`: what reads it? | T19 (sent empty) |
| R7 | The record a player sends to fill a buy stall; what My Orders does with each value of `bFlag`; the formula of `pazarItems.hash` | T16b, T17 |
| R9 | **The Clan Bank needs the client build of 17.0.0:** its "Storage" tab and messages for items and coins. In our build `get-warehouse` is the Warehouse of the building materials only (`re-clan.md`). Also open: what a stopped construction gives back, how far speed-ups may shorten a construction (`max_speed_up`, percent) | T12b, T12c |
| R10 | **Answered (2026-12-22):** bought in the clan shop (PN 17.0.0), whose list the server fills also in our build | – |
| R11 | `ClanManage`: is the list of rights fixed per rank, or can the leader tick them? Which are ticked for an assistant? | T10 |

R8 is closed: the party experience path is not in the client.

**For online research:** the clan faction change of Clan Premium; how far speed-ups may shorten a construction (50 percent is guessed); how long a building's bonus lasts.

**UDP capture wanted** (official server, the user's time): a party of two killing the same monster, with levels noted, for the experience split. The gold and loot split needs no capture.

## Questions for the user

Answered: U1 (K220 (3)), U11 (Aarvad, K227 (3)), the refund of a poor clan (K227 (1)). Withdrawn: U4, U5 and U6 (answered by official texts, table of public rules) and U8 (asked once, as Phase 7 U13; action points follow it).

| No | Question | Options | Recommendation |
|---|---|---|---|
| U2 | Bonus on the party's experience pool, until a capture shows the rule. Old player reports say only that experience per kill falls when others join (31k to 21k, 2,200 to 1,100): the second is a plain half, the first does not rule a bonus out | a) none, split by level; b) +30 % per extra member (HDKO). It is a setting | **a** |
| U3 | Level needed to create a clan (30 members and 1,000,000 gold are settled) | a) 30; b) your value | **a** |
| U7 | Put party and clan members into the same channel when it has room | a) party first, then clan; b) party only; c) neither | **a** |
| U9 | Friends and market across the two nations (party and ally: same nation; the clan too) | a) friends and market open; b) all same nation | **a** |
| U10 | Clan disbanded with money in the bank. The client has no way to take gold or points out, so "empty it first" is not possible | a) it is lost with the clan; b) the gold goes to the leader's My Orders box, the points are lost; c) every member gets 50 % of their donations back, as after a kick | **answered K273 (4):** none of them; a clan whose treasury holds gold is not disbanded, the leader spends it first (the points are lost with the clan) |
| U12 | The game has two clan stores: the **Warehouse** (building materials, cannot be taken back) and the **Clan Bank** (items, leader and assistants take them out). The official text of 16 December puts "grade 3 and Clan Premium" on the Clan Bank. On the Warehouse it would lock every clan out: grade 3 needs Main Hall 5, and each hall level needs materials from the Warehouse | a) the condition holds for the Clan Bank, the Warehouse is open to every clan; b) for both, and buildings take materials directly from the bag until grade 3 | **a**, the official text |
| U13 | Withdrawn 2026-12-22: the leader buys Clan Premium in the clan shop (R10) | – | – |
| T | Approval of the tables: the list in plain words under "Tables proposed" (17 tables, 1 column), and separately the changed slot check of `inventory_slot` | yes / change | **yes** |

## Guessed values this plan introduces

Party experience pool bonus, range and level split; a refused share is lost; tax rounded up; no box below 5 % for all; roll range 1–100 from the client's own call; clan invitation 30 s and friend request 60 s; friend list 100; finder page 20 and request 30 s; orders without premium and buy orders of Royal and Complete; merchant hours of Royal; box capacity 256; the split of a monster's action points; `ClanFlag` as the clan tier; error codes at a stall; the shared 10-hour limit of the helper; the assistant's rights beyond the official ones; the 5 % rule for loot only; which items the Warehouse takes; Clan Premium: extension, bank slots 50, no timed items, what stays when it ends; reports 5 per hour; clan creation level; range for action points. Each goes into the phase's guessed register with its source.

## Coverage

`MPC` = ModularPlayerCharacter_C, `PC` = MMOPlayerController_C, `PS` = MMOPlayerState_C, `SSC` = SocialSystemComponent_C, `MPL` = MerchantProxyLite_C, `tcp` = TCP sub-opcode, `sio` = Socket.IO event. **131 rows**, each in one task: today's count, to be repeated by script in Task 1 after the Phase 4 branches merge.

Consumed from Phase 5 T7 and only checked in Task 1, not counted here (13): `party_invite`, `party_invite_accept`, `party_invite_decline`, `party_leave`, `party_disband`, `party_kick_member`, `party_change_leader`, `party_membership_set`, `ClinetSendPartFrame`, `ClinetSendInsertPartFrame`, `ClinetRemovePartFrame`, `ClinetStatePartyInvite`, `ClinetPartyInviteUI`. Consumed from Phase 4 T28: `SendClientActionPointsChange`.

| Task | Rows |
|---|---|
| T5 | `tcp.chat_party_message` `PS.ClinetClanMessagePM` (both not sent on purpose: the chat socket carries them) `MPC.ChatWhoResponse` `SSC.Server_JoinChannelID` `SSC.Server_isOnline` |
| T6 | `MPC.LootNotificationMultiCast` `MPC.PartyLootNotification` `SSC.Server_ExecutePartyCommand` `SSC.Server_PartyLeaderGetRoll` |
| T7 | `MPC.ClientPartyListTarget` `MPC.Client_UpdateAcceptedListTarget` `MPC.ServerPartyListTarget` `PC.autoParty` `PS.Client_SyncAllPartySkillDepot` `PS.Client_SyncPartySkillDepot` `PS.ClinetSendGameMasterParty` `PS.ClinetSendUserStatusUpdate` `PS.ClinetroomTargetMaster` `SSC.Server_GmSummonParty` `tcp.party_member_equip_duration` `tcp.party_member_remove_skill` `tcp.party_member_weapon_durations` `tcp.party_set_target` `tcp.party_target_set` `tcp.character_helper_set_target` |
| T8 | `PS.ClinetSendSeekingPartyStatusUpdate` `PS.ServerChangeSeekParty` `SSC.Client_SeekPartyCanYouAddMeRequest` `SSC.Server_RefreshSeekingPartyByFilter` `SSC.Server_RemoveSeekingParty` `SSC.Server_SeekPartyCanYouAddMeRequest` `tcp.party_seeking_set`; `PS.ClinetSendSeekingPartyStatusUpdate` not sent on purpose: the socket carries it |
| T9 | `MPC.Server_GetPartyDPSMetrics` `MPC.Server_ResetPartyDPSMetrics` `PC.Server_UpdateDPSMeterRequest` `PS.Client_SyncDPSMeter` |
| T10 | `MPC.Client_AtanPlayerNotify` `MPC.Client_ClanInvite` `MPC.Server_ClanInviteAccepted` `MPC.Server_ClanInviteRejected` `MPC.Server_ClanMemberRemoved` `MPC.Server_InviteClanMember` `PS.ClinetClanInvite` `PS.ServerStatePartyInviteClan` `SSC.ClinetGuiInviteUI` `tcp.clan_create` `tcp.clan_disband` `tcp.clan_leave` `tcp.clan_change_leader` `tcp.clan_invite` `tcp.clan_invite_accept` `tcp.clan_invite_decline` `tcp.clan_kick_member` `tcp.clan_membership_set` `tcp.clan_set_assistant` |
| T11 | `SSC.Client_ClanNameChangeInfo` `SSC.Client_ClanNameChangeResult` `SSC.Client_UpdateClanNotice` `SSC.Client_UpdateClanNoticeError` `SSC.ClinetGetGuildMemberInfo` `SSC.ServerGetGuildMemberInfo` `SSC.Server_ClanNameChangeRequest` `SSC.Server_UpdateClanNotice` `sio.get_members` `sio.get_server` `sio.handshake_login` `sio.members_reply` `sio.server_info` |
| T12 | `MPC.Client_ClanGradeUpdate` `MPC.Client_UpdateClanBonusses` `MPC.ClinetPlayerClanDoneteNP` `MPC.SetFiveClanCrystalClass` `tcp.clan_donate_np` `sio.buffs` `sio.buffs_reply` |
| T13 | `MPC.Client_ClanCapeSkinUpdate` `NPC_C.Client_ClanCapeSkinUpdate` |
| T14 | `SSC.Client_FriendAddRequest` `SSC.Client_FriendAddRequestCall` `SSC.Client_FriendRequestSendStatus` `SSC.Client_UpdateFriendList` `SSC.Server_FriendAddRequest` `SSC.Server_InsertFriendVerification` `SSC.Server_RefreshFriendListRequest` `SSC.Server_RemoveFriend` `SSC.Server_SetStatus`; the four `Client_` rows not sent on purpose: the socket carries it |
| T16 | `MPC.AskServerIfPazarCreationAllowed` `MPC.ClientNativeNewOfflineShopItem` `MPC.ClientNativeOfflineShopInventorty` `MPC.ClientPazarCreationNotAllowed` `MPC.ClinetPazarItemRecv` `MPC.ClinetPazarSatinAlNativeFailed` `MPC.ClinetPazarSatinAlNativeSuccesItem` `MPC.CloseMerhantBakan` `MPC.CloseMerhantKuran` `MPC.GetPazarOflineServer` `MPC.GetPazarPlayerServer` `MPC.MultiCastPazarPreview` `MPC.PazarItemCekilldi` `MPC.PazarItemlerBitti` `MPC.PazarItemlerBittiSatinAlan` `MPC.PazarKurmaFailed` `MPC.PazaraBakiyor` `MPC.PazatKurmaInvYenileme` `MPC.ServerBuyPazarKurNative` `MPC.ServerGetOfflineInventorySlotItem` `MPC.ServerGetPazarItem` `MPC.ServerGetofflineinventory` `MPC.ServerPazarKurNative` `MPC.ServerPazarKurNativeV2` `MPC.ServerPazarSatinAlNative` `MPC.SetPazarPlayerClinet` `MPL.UpdatePazarPreview` `SSC.ServerOflinePazarClose` `tcp.actor_merchant_state_update` |
| T17 | `MPC.AuctionHouse_Buy_Items` `MPC.AuctionHouse_Give_Items` `MPC.AuctionHouse_Remove_BuyPazar_Items` `MPC.AuctionHouse_Remove_Items` `MPC.ClientReceiveAuctionMyOrders` `MPC.ClientRefreshAuctionHouse` `MPC.MultiCastAHPazar` `MPC.NotifyAuctionHouseUser` `MPC.ServerGetAuctionMyOrders` `sio.pazar_items` `sio.pazar_message` `sio.pazar_message_reply` |
| T18 | `MPC.Client_ResetPointCallback` `SSC.Server_GetServerList` `SSC.Client_GetServerList` |
| T19 | `SSC.ReportPMChat` |

**Gap rows**

| Task | Gap rows |
|---|---|
| T2 | G-P6-01, G-P6-02, G-P6-05 |
| T3 | G-P6-06 |
| T5 | G-P2-30, G-P4-172, G-P6-08, G-P6-09 |
| T6 | G-P3-121, G-P3-126, G-P4-26 |
| T7 | G-P4-133 |
| T7b | G-P3-32, G-P3-112 (type 55) |
| T10 | G-P4-152 (clan half) |
| T11 | G-P6-03, G-P6-07 |
| T12 | G-P4-111 (clan part) |
| T15 | G-P3-144 (market part) |
| T17 | G-P4-51 |
| T18 | G-P3-103, G-P4-70 (record), G-P4-96, G-P6-10. G-P3-102 and G-P6-04 are Phase 7 T25; only their action point part is done here |
| T19 | G-P1-24 |
