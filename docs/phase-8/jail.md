# Exile Island, the jail

K245 (2), Phase 8 Task 19. **State: written, never built or run.** Code: `crates/ro-game/src/jail.rs`, `crates/ro-game/src/instance/jail.rs`, `crates/ro-server/src/jail.rs`, `crates/ro-db/src/repo/jail.rs`.

## For a GM

Type into the chat:

| Command | What it does |
|---|---|
| `/zc 5500 <player> 10` (or 30, or 60) | sends the player to the island for that long. On the island already: the old time is replaced |
| `/zc 5500 <player> 0` | ends the time; from the island the player comes to Lunaskar |
| `/zc 5500` | the GM goes there |

- The client knows no command for the jail and sends only names of its own table, so we use `/zc` with more behind it.
- The player must be in the game at the moment of the order. If it cannot be moved right then, the server moves it as soon as it can.
- A GM cannot be sent there. Nobody but a full GM can send anybody ([gm-functions.md](gm-functions.md)); the server never does it by itself.
- Each order stands in the history of the player's account with the GM's name.
- A character that was given to another account in the same moment (Export Character Scroll) is not sentenced over the old account: the order is refused with "the character is not on that account any more", and the GM gives it again.

**Before it works:** a channel of zone 5500 must be open ([game-servers.md](../tools/game-servers.md)). If it is closed, the order is refused and no time is written. **Never take its rows away while somebody is there or on the way:** nothing moves a prisoner elsewhere, so that player cannot log in ("The character's zone is not available.") until a channel of the island is open again; the time does not run meanwhile. The start of the server says so in an error line with the number of those held.

When is the island closed? A channel that crashed opens again by itself (K274 (3)); the load rule never closes the first channel of a zone (Phase 8 Task 25); the server never makes up a channel the game-server rows do not have (K116). So only the rows close it. A login goes to any open channel of the island, also when it is not the one the player was on.

## For the player

| | |
|---|---|
| Arrival | in the sea at the level's start point of the own nation, about 6 km from the gate |
| The time | begins with the arrival and runs only while the player is on the island. Logging out stops it |
| Way out | the gate, once the time is over, with a Redemption Scroll (389041000, shop product 321, 6,000 Rise Cash; its text: "Needed to leave Exile Island.") in the inventory (K245 (2), K312). It leads to Lunaskar |
| Death | revives where the player lies: the level has no town point |
| Town return, gates, warps, teleport scrolls | refused while the sentence is open: s2c 0x38 "[Err-14]" (as under `TP Block`) and the punishment's line. A GM's move still takes the player anywhere |
| New login, lost connection | back on the island, at the same place |
| Bank | taking out only |
| Trade, party, chat | as anywhere: the level's own rules allow trade inside a nation. A party that calls its members (Phase 6) does not call one from the island: the summon and the recall ask for kind 9 too |

## What is official and what is ours

| Rule | Basis |
|---|---|
| 10, 30, 60 minutes; swimming; the scroll and the gate; bank out only; staff decide | official notice 20149 |
| Place of the gate and of the start points | level of 17.0.0, `BP_JailEscape_2`, `PlayerTown5`, `PlayerTown6` |
| The time counts on the island only | guessed: the official minutes are minutes of swimming |
| The scroll is not used up | client-confirmed (RE, phase-4-item 4b7a49ad3): the client never takes it, `JailEscape(EscapeObje)` carries only the gate object and `BP_JailEscape_C` is a cosmetic portal; agrees with notice 20149 ("while it is carried"). Keeping it is the server's choice, and it keeps it |
| Out only once the time is served | client-confirmed (RE, phase-4-item 4b7a49ad3): the client has no path out before the term ends |
| A right click on the scroll does nothing | client-confirmed (RE, phase-4-item 4b7a49ad3): it opens no window and sends no request (no use effect) |
| The scroll's name and kind | `ITEMEXT_22` of builds 2026-12-04 and 2026-12-17 is authoritative ("Redemption Scroll", `Kind` 97, `Slot` 17); the `ITEMBASE` name of 389041000, "Lightning Resistance Potion", is stale |
| Lunaskar as the way out | guessed: a player's report (forum 21093) |
| How near the gate: 15 m | the client: beyond 1,500 units it says "The gate is too far" (`BP_JailEscape_C`, [re-build17-crafting-and-class-exports.md](../phase-4/re-build17-crafting-and-class-exports.md)) |
| Per character, not per account | guessed |
| The times of `Client_UpdatePunishment` (`PunishmentStartAt`, `PunishmentEndAt`): Unix seconds in the server's zone (UTC+3 written as UTC, `ro_game::server_zone`), as every end of a timed thing; never 0, which the client shows as "no end" | the client prints the end through `MMOGetUTCFromUnixTimeStamp` with no conversion (RE P9-275, [re-d4-p9-275-utc-not-local.md](../phase-9/re-d4-p9-275-utc-not-local.md)), so this form shows Turkish wall time; that punishments are written in it is decided by K328 (2026-12-25, "UTC+3", as the item ends); no punished player was recorded (P9-275) |

## How the sentence is stored

A row of `game.character_punishment` on the character, kind 9 (`TeleportPunishment`), `parameters` = `exile_island` while the sentence is open and `exile_island_over` once the player was let out. It is open until then, not until its time is over. Another teleport punishment without that word is no sentence.

- **One store with every other punishment** (G-P8-70, 2026-12-26). The row is written by Phase 6's single entry point (`ro_db::moderation::change_with`, the form of `change_in` that carries `parameters`); a release is checked by its `verify_in`. Both read the GM's rank and status from the account's row, locked in the transaction, and refuse a character that left the account meanwhile (P9-292 (a)). The jail adds the end of the old sentence, the mark in `parameters` and the line of the account's history. After every change of a sentence (the order, the arrival, a return to the island, the gate) the desk tells World (`WorldHandle::punishments_changed`), so the player in the game holds the row at once (test `world_holds_the_sentence_from_the_order_on`).
- **The time begins with the arrival.** Before that the row only says how long it will be.
- At each later entry `starts_at` and `ends_at` move by the time since the last logout. After a crash of the server that logout can be older than the last entry: then the time begins again at most, it never becomes longer than it was given.

## Nobody gets away on the way

Between the order and the island a player can die, be on another way or pull the plug. The desk keeps a list of those who have not arrived and looks every 5 seconds: it moves whoever can be moved, and stores whoever is out of the game on the island, so that the next login is there. After a restart of the server the list is made again from the open sentences.

## Open

- **Kind 9 as a gate** (rest of G-P8-70; written, unbuilt, branch `phase-8/punish-gates`, 2026-12-26): every teleport of the player's own wish asks the punishment in memory (`Instance::forbids_action(id, PunishedAction::Teleport)`): the town return and the gates at compute, the zone transfer start and the town return again at apply, a warp, dash, portal or scroll of the caster (cast gate 3), a member's summon or swap (gate 10c) and each placement of a landing. A GM's `Place` and `Transfer`, and so the desk's own moves, pass. The zone hold (`Instance::is_held_in_jail`) stays as a second lock. `/PartyTeleport` leaves a member on the island where it is. Still open: whether a channel change on the island counts as a teleport (questions.md P8-PUNISH-2).
- **`Client_TeleportBlockStatusRep`**: its meaning is resolved (catalog `verified`, P9-152: the client's `m_bBlockTeleportSkillsUsage`), and since K365 (4) (written, unbuilt, branch `phase-8/k364`, 2026-12-26) the instance pushes `(true)` once a punishment of kind 9 or 24 holds a joined player and `(false)` once none does, the island's sentence included (`Instance::tell_teleport_punishments`, with the once-a-second look at the punishments; `GmClientCall::Jailed` writes only `Client_UpdatePunishment` now). While a punishment holds, `TP Block`'s landing and end push nothing, so the end of the buff does not unlock a prisoner's client (test `death::town::a_teleport_punishment_is_pushed_at_its_start_and_at_its_end`). The moments are ours (guessed): no capture holds a call (G-P3-96).

- **The gate in the content:** the export of 2026-12-04 has no row of it, so its place is a constant (`GATE_CM`) until the level of 17.0.0 is imported (`content.map_replicated_actor`, class `BP_JailEscape_C`). The server opens no actor channel for it, because the catalog has no net data of the class; whether the click works all the same has to be seen once.
- The gate in the client does not look for the scroll; it only opens the window. Whether the window does is not read. Our server looks in any case.
