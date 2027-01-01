# The content editor

Phase 8, Tasks 22a and 22b (K52, K132 Q9). A page in the browser where a full GM changes items, sets, skills, triggers, monsters, shop rows and drops while the server runs. Code: `crates/ro-login/src/panel/editor/` (pages), `crates/ro-server/src/content_editor.rs` (one edit), `crates/ro-content/src/overrides/` (rules).

## Open it

1. The configuration has the section `[editor]`. In `config/development.toml` it is on; in `config/production.toml` it is commented out.
2. On the live server, from your own computer: `ssh -L 9132:127.0.0.1:9132 <server>`, and leave it open.
3. `http://localhost:9132` in the browser. Log in with a GM's account of the game (authority 0).

`origin` is the address as the browser writes it. If the tunnel ends at another port of your computer, change it.

## Use it

| Page | What it does |
|---|---|
| Tables | The tables and columns that can be changed. Enter the key of a row and open it |
| Row | Every column with its value, the imported one if it was edited, and its last edit. Change values, give a reason |
| What it does | Old and new value of each change, what players will and will not notice, and whether the rules hold. **Nothing is written yet** |
| History | Every edit with who, when, what and why. **Take back** undoes one; the form below undoes everything since a time, of everybody or of one GM, in all tables or in one |
| Tickets | The players' support tickets (K308 (6)): the list by state, one ticket with its messages, **Answer** and **Close**; each is a line in the account's history. [support-tickets.md](support-tickets.md) |
| 2FA | A player who lost the phone of the authenticator app (K414 (3)): the player's account name and a reason switch the 2FA of the item lock off. The rank is asked again in the write's own transaction; the player's history gets "Two-factor authentication switched off" (kind 25) with the GM and the reason; the player's sessions of the game end. Refused for an unknown account and for one without 2FA. Ask for proof that the account is the player's first. [web-panel.md](web-panel.md) section 10 |

An undo is shown first as well, and stands in the history like an edit.

**Drop rows (P9-289).** The two drop tables, `monster_drop_slot` and `monster_drop_group_item`, are the operator's own (K51): on the page Tables each has a form **Add a row** (the key, what it gives, its chance or weight and runes; a member also its `duration` and `expiration_time`), and the page of a row has **Remove this row**. Both are shown first like an edit.

- A new slot gives either an item (above 1,000,000) or a group (up to 1,000,000), and has a number from 1 to 12. The monster's drop table, the group and the item must exist; a new group or a new drop table is not made here. A new member's ten conditions stay "none"; nothing of a new row is a measurement.
- A removal is written only as its page showed the row: changed meanwhile, it is refused.
- The history keeps the whole row (column `*`). **Take back** puts back exactly the row that was removed, its conditions and measurement included, and removes an added one. A row changed after it was added is taken back from the newest edit on; **everything since a time** takes a row back together with the edits of its values.

- **Skills and triggers:** every client is sent the new row, at once and at each entry, so it shows and uses what the server counts with.
- **Items, sets, drops, monsters, shops:** players go on seeing the client's own table. The server counts with the new value. A lasting change belongs into a client patch.
- **The next import** keeps an edit. The page of the row then shows the new imported value beside it.
- **Another GM was faster:** the edit is refused; open the row again.

## What holds it

- It listens on the machine itself only; another address stops the start. No certificate is needed that way.
- Full GMs only. The database is asked again on every page, and the rank is locked while an edit is written. A changed password or a lost rank ends the session. The networks of `RO_GM_NETWORKS` say nothing here: every visitor comes from the machine's own address.
- As the account panel: `Host` and `Origin` are checked, every form carries its session's token, the pages run no script, every text from outside is escaped. A wrong password counts together with those of the game.
- **One edit is one transaction.** The whole content is loaded over it before the commit. If a rule breaks, nothing is written and the page names the rule. The channels get the new content only after the commit.

## Where an edit or a reload arrives

An edit, and the admin command `reload_content`, put the new content into the one `ContentHandle` of the server (`crates/ro-server/src/content_reload.rs`). Each part takes it by itself, without a lock and without waiting:

| Part | Takes it | What changes there |
|---|---|---|
| Every instance | before its next tick (`crates/ro-game/src/instance/content.rs`) | fights, shops, what is worn; skill and trigger rows are sent to the clients |
| The login API | with its next request | |
| The owner of the clans (Phase 6) | before its next message (`Owner::take_content`, `crates/ro-game/src/social/actor.rs`) | a cape's price and grade, a building's prices, times, needs and effects. Members in the game whose clan bonuses changed are sent their clan again |
| The owner of the market | before its next message | the stack limits of the items, and so the room in a box |
| The clan windows (`ClanLook`, `crates/ro-server/src/clan_yard.rs`) | with each request | the capes for sale, the buildings, the member limit |
| The marketplace's window (`MarketWindow`) | with its next request | every seller is built again: the names of the items |
| The Item Recovery window, the jail | with each request | |
| The web shop (P9-527) | with each request (`ShopState::following`, `ShopBridge::following`) | its products: name, price, sale, limits. An order keeps what it was paid for; a cart line is priced again when it is paid, and a changed total is refused |

What was judged before stays as it was judged: a construction keeps the price it was started for, a cape bought keeps what was paid. The level's actors, the spawn points, the quest scripts' index of quests and items, and the zone names of the party board are read once at the start and stay until a restart.

Tests: `ro-game::social` `alliance::a_cape_after_a_reload_costs_what_the_new_content_says`, `building::an_upgrade_after_a_reload_costs_what_the_new_content_says`; `ro-server` `clan_yard::tests::the_clan_windows_show_the_content_of_the_last_reload`, `marketplace::tests::a_reload_of_the_content_builds_the_sellers_again`; `ro-login` `webshop::a_reloaded_product_reaches_the_shop_at_its_next_request`; for the instances `ro-game::combat` `content_change`.

## In the game's own GM window

The item, set, drop, skill and trigger pages of the window work as well (K240 (4); `crates/ro-server/src/gm_window.rs`, `crates/ro-content/src/overrides/window/`). They make the same edit as the browser: one transaction, the rules, a line of the history.

| Page | "Load" | "Update" |
|---|---|---|
| Item, set | shows the row in force | what differs from the loaded row is changed. Load first |
| Monster drop | shows the twelve slots in force | the changed chances and rune codes of the loaded slots are changed, all of them or none; what a slot gives is not changed here (use the browser). A changed chance loses its measurement. Load first |
| Skill (main page, types 1 to 5, 7 to 9, 18), trigger | the client shows its own table, which the server keeps up to date | what differs from the row in force is changed |
| Skill type 6 (transformation), class damage switch | – | answered with a line: the server uses no such value |

- **The reason** is always "from the game window": the window has no field for it.
- **Take back** in the browser, page History.
- The answer is a line in the chat. The window itself gets none; to see the row again, press "Load".
- A number that nobody may change (an item's kind, a skill's target) refuses the whole edit. Names and texts are left as they are, and the line says so.
- Who may: [gm-functions.md](gm-functions.md).

## A drop chance and its date (K239)

A GM's edit of a drop chance is a decision, not a measurement. **The date becomes empty when the chance changes**, because it belongs to the old value: left alone it would claim that the new value was measured on that day. The same goes for the sample beside it (kills, boxes, finds; K266). An edit of the rune type or of the amount leaves them as they are. An undo brings the chance back and leaves the date empty; the next measurement writes it again.

- A slot's `drop_rate` empties `verified_on`, `measured_kills`, `measured_boxes` and `measured_finds`; a group member's `weight` empties its `verified_on` (`EditTable::measured_with`). `write_own_row` (`overrides/store.rs`) does it in the statement that writes the value, so in the edit's transaction.
- `grants.sql` gives the server role these columns. The history keeps the chance, not the emptied date.

## Still open

- `game.content_edit.reason` (migration game/0452) is approved (K240 (2)): every edit asks for a reason.
- The class damage switch (`Server_ChangeDamageOverrideByClassToClass`): the client sends only on or off; what it switches is the official server's own rule, which no source names (RE P9-022). Not served (R-PROTO-1).
- The transformation (`magic_type_6`): the server loads its name only and runs no transformation (Rise has no skill of type 6, K158), so an edit would change nothing. Not served.
- The values of a single target (`Get`/`SetTargetAttackRateDeffence`, `Get`/`SetTargetResistances`) and the added attack (`Server_UpdateForceAttackDamageGMEvent`) are served since 2026-12-26 (`crates/ro-game/src/gm/target.rs`): RE P9-024's seven 32-bit reads of `SetTargetResistances` are the object and the six values of the record. The meanings stay guessed from the names ([guessed-values.md](guessed-values.md), "GM edits"); a capture or a live read of the panel settles them.
- What a drop slot gives is changed by removing it and adding another.
- The window shows numbers as the client formats them. Should it round a time such as 1.25 s, sending the page back would change it: look at this once in the live sitting.
