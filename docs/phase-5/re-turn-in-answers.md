# What the official server answers to an accept and a turn-in

From the recording of the official server of 2026-12-22 (client build 2026-12-17): 11 quests of one character with
an active XP premium, every call read to its last bit. This is what our code follows; what the recording does not
show stays `guessed` and is listed at the end.

## Accept

| Order | Record | Content |
|---|---|---|
| 1 | `ClientReceiveLoot` | the item of a delivery, `Picket` false |
| 2 | `ClinetNewAcceptQuest` | the new entry; `AccepDate` in ticks of the server's local time (UTC+3), `QuestGroup` 2, no progress |

## Progress

One `SendClinetUpdateQuestTask(Index, entry)` per counted kill, the last one included. Nothing else says that a
quest is ready. The items of a bring quest send nothing.

## Turn-in

| Order | Record | Content |
|---|---|---|
| 1 | `UpdateInventoryNativeRobItemClinet` | the items brought: what the stack has left |
| 2 | `ClientReceiveLoot` | one per reward, in the order of the reward rows, `Picket` true |
| 3 | `ClinetCoplateAcceptQuest(Index)` | the place the quest had in the accepted list |
| 4 | `ChangeGoldClinetSend` | type 2 |
| 5 | experience | `UpdateExpClinet` and `ChangeExpClinet`, or the records of a level-up |

- **No list follows.** The client moves the entry to its finished quests and works out the dates itself.
- `RewardIndex` was -1 in all eleven. Eight were turned in from afar (`IsRemote`), three at the NPC.
- **A full bag refuses the whole turn-in**; the text of `re-turn-in-refusal.md` is the only answer.
- **A quest that is finished already gets no answer.**
- The experience with a premium is the quest's own second value (`experience_with_premium`), without the premium's
  percent. Gold and items get no bonus of the premium either.
- `expiration_time` below 10,000,000 is in minutes (10,080 = 7 days). The new item's `ExpirationTime` is the server's
  local time read as Unix seconds, so three hours more than the instant.
- The flag of a rented reward is the row's, 0 here: it is not bound.

## The slot teleport

Each costs one Monster Tracker Scroll, told by `UpdateInventoryNativeRobItemClinet` alone; the rest is in
`re-slot-teleport.md`.

## Not recorded, still `guessed`

The place of the battle points in the order (we send them after the gold), a turn-in without a premium, a
repeatable quest, a quest given up, a shared kill of a party, a choice of reward, a turn-in too far from the NPC or
with too few items.
