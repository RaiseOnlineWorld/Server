# Guessed values of BATCH22-N (2026-12-31)

The GM panel's reward buttons and the typed `/ch` (P11-024). Each value below is `guessed` (R-PROTO-10): no
recording or client code gives the official server's behaviour, only the request's shape.

## `Server_GmGiveRewardEx` (`crates/ro-game/src/gm/reward.rs`)

The kinds are verified: `iRewardType` 1 experience, 2 gold, 3 battle points (the panel's RP), 4 action points
(the panel's ACP), one fixed value per button of `WBP_RAP_UserPage` (RE 7b6631e44,
`docs/phase-9/re-p9-190-522-c8-gm-hide.md`; facts `udp.gm.reward_type.*`). What the server does with them:

| Value | Ours | Why |
|---|---|---|
| The amount is at least 1 for every kind | an amount of 0 or below is refused ("amount") | the panel's buttons give; taking gold away stays with the admin API's `gold` |
| Another `iRewardType` | refused ("reward type") | the panel sends only 1 to 4 |
| Gold | the admin API's `gold`: one Exchange of the item core, `EGoldLossType::GMProcess`, counterpart `Gm`, the carry cap refuses rather than clamps | one path for a GM's gold (K129, K133) |
| Experience | credited through the level-up loop with `EExpChangeProcessTye::GMProcess`, whatever the target's client turned off (`Server_SetDisableXPGain`) and whatever punishment of experience it has | a GM's grant is no gain the player earned |
| Battle points | the total and the monthly ones alike, then `SendClinetLoyaltyChange`; saved as a difference by the next write | as a quest's battle points |
| Action points | must fit the client's `int32` (`SendClientActionPointsChange.NewiActionPoints`); then `SendClientActionPointsChange` | the record's type |
| Target | must play; an offline character is refused before anything changes | as every GM change of a character |

## `/ch <name>` (`crates/ro-game/src/gm/server_command.rs`)

`/ch <name>` brings the named player to the GM, as the panel's `Server_GmTeleport` with `isSummon` true. The
RE (be6a1728c, 7b6631e44) reads the GM actions "Teleport" and "Summon" side by side over that one call and pairs
`/ch` with "Summon"; the native parser that binds the typed name is not read, so the binding is guessed. A GM
can confirm it on our server with two characters (`docs/phase-11/re-p11-024-gmteleport-issummon-direction.md`
on phase-4-item, "Confirm").

## The `item-recovery` list's `type` (P11-091, `crates/ro-social/src/recovery.rs`)

RE d0cdcb49c gives the keys and types the window reads (`itemId` number, `amount` string, `buy_price` number,
`type` string, `buy_index` number, `buy_id` string, `is_claimed` number); our reply carries exactly those. Only
the values of `type` are not read anywhere: ours is the kept item's stored source as a decimal string (`"1"`
sold to an NPC, `"2"` a lost item with a recovery row, `"3"` thrown away). `is_claimed` is 1 or 0.

## The Death Valley centre of the ROW Assistant (P11-020, K421 (2); `crates/ro-game/src/helper/rules.rs`)

| Value | Ours | Why |
|---|---|---|
| The centre | within `udp.helper.centre_radius_cm` = 10,000 cm (100 m) of a point that spawns the Nation Crystal 65001 (`udp.helper.centre_npc`), each boss location or the point itself | K421 (2) decides the shape (a radius around the crystal); its size is guessed, no client asset names the bounds |
| The distance | on the ground plane, the edge included, the height not looked at | the monument stands on the valley floor |
| Where | Death Valley only (zone 6000), not Arden Valley's crystal | PN 9.5.0 names Death Valley |
| The answer | refused like the channel refusal (s2c 0x83 start false) with "ROWA cannot be started in the Death Valley centre." | the client has no text of its own for it (RE) |
