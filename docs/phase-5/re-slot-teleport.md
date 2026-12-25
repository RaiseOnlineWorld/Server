# The quest window's teleport on the official server

From the recording of 2026-12-22 (client build 2026-12-17, Dorion): `Server_TeleportQuestSlot` 11 times, by one
character. Nine were carried out, two came within the cooldown. All payloads were read to the last bit. Slots:
`content.spawn_point` of build 2026-12-04; ground: `L_Dorion.rozh` (cells of 200 cm).

## The request

`QuestData` (a NetGUID), `QuestIndex` never sent (0: the first task), `MonsterId` the monster of the kill task. All
eleven were kill quests that cost one Monster Tracker Scroll (910352000).

## Carried out (9 of 9 alike)

| Time after the request | Transport | Record |
|---|---|---|
| 0.11 to 0.21 s | TCP | s2c 0x05 for the player, selector **1**; one, not repeated |
| 0.12 to 0.23 s | UDP | `UpdateInventoryNativeRobItemClinet`: the stack in slot 24 has one less |
| 0 to 0.10 s after the first 0x05 | TCP | with a pet out, in 6 of 9: s2c 0x05 with 100 in the first byte, the pet's own id, the player's new place |

No gold record, no text, nothing at the end of the cooldown.

## Where the player lands

| MonsterId | Way in cm | Off the slot in cm | Height over the slot | Height over the grid | Faces, before and after |
|---|---|---|---|---|---|
| 52006 | 47,945 | 3.10 | -6.12 | 103.1 | 125, 330 |
| 52008 | 13,616 | 2.77 | 105.54 | 99.0 | 245, 118 |
| 52022 | 8,295 | 3.49 | 99.78 | 106.6 | 297, 66 |
| 52009 | 6,696 | 3.70 | 99.99 | 99.5 | 13, 57 |
| 52010 | 7,361 | 4.08 | 99.99 | 99.4 | 212, 234 |
| 52011 | 101,881 | 4.76 | 100.18 | 98.5 | 20, 27 |
| 52012 | 1,114 | 4.81 | 99.46 | 107.3 | 44, 248 |
| 52013 | 7,723 | 4.60 | 99.99 | 99.6 | 124, 122 |
| 52015 | 30,946 | 3.71 | -59.57 | 96.4 | 27, 149 |

- **The slot is the nearest one** to the player's last reported place among all slots the task names, 9 of 9.
- **The 5.0 of `UpdateRandomPosition` are centimetres**, not metres.
- **On the ground:** 100 cm above the surface. Two slots stand about 1 m and 1.6 m above the ground, and the player
  lands on the ground below them, not at the slot's height.
- **The player faces a random whole degree.** The four-part rotation is written from -179 to 180 degrees.

## Within the cooldown (2 of 2)

21.9 s and 25.1 s after a carried out one: s2c 0x27/0x15 after 0.10 s, type 16, system message type 2, no PvP reset,
window group 0, with the text our server has: "You have teleported to different area recently. Please wait for
8 sec." and "... 4 sec.". So the seconds are cut, not rounded, and the cooldown is **30 s** (29.9 to 30.05).
Nothing is taken. The next request, 36.0 s after, was carried out.

## s2c 0x38 is not an answer to this request

All 23 `town_teleport_reject` follow a c2s 0x05/0x01 (town return) by 0.02 to 0.09 s: 7 with reason 2 (1.39 to 2.82
seconds left) and 16 with reason 1. **The value of reason 1 was 0.494 and 0.482:** below 1, so it is a share of the
HP, not the HP points.

## Seen beside it, not part of this task

- A town return (selector 3) also turns the player to a random whole degree.
- The pet stays out through a teleport, a town return included: it gets its own 0x05 at the player's new place.

## Not recorded

A bring quest, a second task, a price in coins, no scroll, no slot in the level, a dead or busy player.
