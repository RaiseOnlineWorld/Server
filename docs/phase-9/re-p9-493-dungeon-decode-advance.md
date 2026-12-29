# RE: P9-493 — Land of Despair (2026-12-26) dungeon decode, advance

Offline decode of the 2026-12-26 backup capture (zone-TCP, port 23000 = the dungeon channel for
zone 15000; solved zone cipher) + the UDP-RPC tally. Derived numbers only — no capture bytes/keys.
Advances section (b) of `[[re-official-session-20261226-decode]]`.

## Dungeon zone-TCP record profile (zone 15000, stream on port 23000)

s2c 19592 frames. The record set that flows during the Land of Despair dungeon:
- actor spawns: **0x03/0x06 ×297, 0x03/0x05 ×256** (compact+full monster spawns, incl. the boss)
- HP: **0x14/0xb8 ×193, 0x14/0xb7 ×92** (NPC/monster HP updates)
- skills/damage: **0x23/0x90 ×85, 0x19/0x00 ×310**
- buff batches: **0x11/0x04 ×85** (buff-update/-end batches — the death buff-end batch is one of these)
- state/anim: 0x34/0x00 ×194, 0x20/0x00 ×483, 0x15/0x02 ×400, 0x18/0x01 ×125
- local messages: 0x27/0x15 ×476
- c2s: 0x19/0x01 ×634 (skill casts), 0x05/0x01 ×4 (town-return), 0x03/0x0a ×1 (actor_self_setup_complete)

## In-dungeon death → no exp-change (settles one open item)

UDP-RPC tally of this capture: **`ChangeExpClinet` ×1 total** and **`ClinetDeatNotice` ×5**, and
**`SendClientActionPointsChange` 0** (`[[re-w2-p9-159-actionpoints-levelup]]`). So across the
session's deaths, **no exp-change RPC accompanies a death** — the single exp change is a kill
reward, not a death. This confirms the section-(b) open item "confirmation that no exp-change RPC
was sent" at the in-dungeon death: **none was.** The death's buff clearing rides the s2c
**0x11/0x04** buff batch (the 0x11 batch opcode is present ×85 across the run).

## Still open (needs the frame-level ro-pcap walk, ~frames 13196-83657)

The exact *progress-to-100%* record opcode, the precise *dragon-boss spawn* frame (a standout
high-MaxHp NPC_C among the 0x03/0x14 at the 100% point), and the *two dungeon key item numbers*
(the slot→item map from the inventory snapshot, since the delta RPC carries only slot+Amount) still
need a timestamp-anchored walk-tcp/walk-zone of the dungeon window — the opcode profile above says
which records to walk (0x03 for the boss spawn, 0x11/0x04 at the death timestamp, the inventory
0x31/UpdateInventoryNativeRobItemClinet for the key slots). Deferred to the next ro-pcap pass /
Phase 11.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
