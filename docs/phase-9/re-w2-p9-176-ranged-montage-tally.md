# RE: W2-RE7 / P9-176 — s2c 0x26 ai_play_montage tally (ranged monsters)

Offline capture decode of the official 2026-12-22 session (zone-TCP stream, port 27000, solved
zone cipher). Derived numbers only — no capture bytes/keys.

## Tally

s2c `0x26 ai_play_montage` in the session: **543 frames**, across **52 distinct monster actors**.
Every frame is uniform:

| field | value (all 543) |
|---|---|
| has_skill_location | 0 (the 16-byte direct-montage form) |
| actor_realm | 1 (monster) |
| montage_type | 5 (`OnClinetAIPlayMontage.Type` 5 → montage list component+0x378) |
| montage_index | 0 (206×), 1 (184×), 2 (153×) |

(16-byte layout: op, has_skill_location u8, actor_id u64, actor_realm u8, montage_type u8,
montage_index i32 — matches catalog `tcp.ai_play_montage.*` and G-P3-70.)

## Ranged vs melee

**The 0x26 record does not encode whether the monster is ranged.** All 543 are montage_type=5
with index 0/1/2 — the same form the melee basic-swing montages use (G-P3-70, the 2026-12-12
session's 352 frames were identical). Ranged-ness is **not on the wire**: the montage_index just
selects an entry in that monster's own type-5 montage list (component+0x378), whose animations are
whatever that monster uses (a ranged monster's list indices 0/1/2 are its ranged-attack anims).

So **ranged monsters emit the identical 0x26 ai_play_montage record** — one per attack, same
type/index scheme — there is no separate ranged montage opcode and no ranged flag. The server
therefore sends 0x26 the same way for ranged and melee monster attacks; the client plays
list[index] from the monster's montage set.

The precise count of the 543 that come from *ranged* monsters = the subset of the 52 actors that
are ranged, which requires mapping each 0x26 `actor_id` through the 0x03 actor_spawn to its monster
number and classifying via NpcTable — the 0x26 record alone can't give it (ranged-ness isn't in
it). That per-actor monster-id correlation (0x03 spawn body decode) is the RE peer's 0x03 decode /
a further step; the mechanism question is settled: ranged = same 0x26.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
