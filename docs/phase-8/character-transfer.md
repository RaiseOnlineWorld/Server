# Giving a character to another account

K245 (1), Phase 8. The Export Character Scroll (810412000, shop products 263 and 500) as our own transfer, without a blockchain. **State: built (K312); tested by `ro-db::repo_character` `export::*` and `ro-login::panel` `transfer::*`; never run against the live client.** Code: `crates/ro-db/src/repo/character_export.rs`, `crates/ro-login/src/panel/transfer.rs`, `crates/ro-server/src/account_panel.rs`. Table: [character_export.md](../data/tables/character_export.md).

## How it goes

1. The character that leaves carries the scroll in its inventory or a bag. Its player logs out.
2. **On the account page** (`/panel/transfer`) the owner chooses the character, types the account password and ticks the box. The page shows a code of 20 letters, once.
3. The owner gives the code to the other person by any means. The server sends it to nobody.
4. The other person enters it on the same page of the own account. The character is there at once, and the scroll is used up.

Until then the character cannot be played. Its owner can take it back at any time; after 24 hours the code is worth nothing and only taking back is left.

**In the game** the scroll's right click opens the client's export window ("Right click on it to see the interface of exporting."), which sends `CreateNftCharter` with the player's id, a wallet address from the player's NFT data and a protection password typed into it (P9-002). Those belong to the official blockchain, which this server does not offer (K206). The server uses none of them: it answers as before (wallet not registered) and writes a line that names the account page.

## What goes along

| Goes | Stays with the old account |
|---|---|
| name, level, skills, quests, worn items, inventory, gold, Action Points | bank, premium, Rise Cash, orders of the shop, passwords |

## What holds a character back

In the game; in a clan or the leader of one; a hired merchant, goods, a buy order or something in the My Orders box on the market; rewards or gifts waiting; a locked or rented item; more than one soulbound item; any punishment of the character or its account, or Exile Island; a king (crowned, or elected and the reign not over) or a candidate of an open election; a GM's account on either side. The titles of the king's court stay with the character and do not hold it back.

The checks of clan, market, rewards and king read the tables of Phases 6 and 7 under their real names; until those branches are joined the tables are not there and the checks are passed over ([character_export.md](../data/tables/character_export.md) section 5).

The other account needs a free place and a character of the same nation.

**No wait between two transfers** of one character by default (K404 (5), game migration 0921: the official export guide and the client show none); an operator may set days (K251). The page says from when on it can be transferred again. It is looked at when the code is made and again when it is used. The setting is `character_transfer_wait_days` in `game.server_settings` (0 to 3650, 0 = no wait); `setting character_transfer_wait_days <days>` of the admin API changes it while the server runs. A value that is no number of days stops every transfer.

## Safety

| Against | Measure |
|---|---|
| a guessed code | 100 random bits from the system's generator; five wrong ones make an account wait an hour |
| a stolen database | only the SHA-256 of a code is stored |
| an open browser | the account password is asked again |
| a character in two places | from the first step on no list and no login finds it; the account's sessions are ended after the commit; World is asked again before the second step |
| two people with one code, or the owner who takes it back at that moment | the second one waits for the first and then finds a used code: exactly one succeeds |
| the last place on the account | taken by the new character or by the one that comes, never by both |
| an owner who is banned or sent to Exile Island after the code was made | everything is looked at again when the code is used |
| a punishment written in the same second the code is used | the writer holds the account's row first and only then looks for the character; the transfer holds the same row from before its checks to its commit. A punishment first stops the transfer; a transfer first makes the jail's order refused ("not on that account any more"), and the GM orders again. Phase 6's punishments must do the same at their join |
| half a transfer | owner, place, scroll and history change in one transaction |
| a dispute | both accounts have a line with the character in their history; the row of the transfer stays |

The code is in no log, also not a mistyped one, in no address and in no history. Browsers are told not to keep the page that shows it.
