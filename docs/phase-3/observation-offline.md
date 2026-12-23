# Phase 3 — offline evidence from the existing official captures (Task 4, observation O-0)

Phase 3 plan Task 4 (`docs/superpowers/plans/2026-12-11-phase-3-combat.md`), rules K33, K125, K132 Q4, R-PROTO-9, R-SEC-1, R-TEST-5. Written 2026-12-11. Monster kills come first (Q4), then the record families, the monsters, buffs, channel closes, other K33 findings, and the table "settled offline / needs session A, B or C". Values only. No bytes, keys, names, ids or addresses.

**Security (K125, R-SEC-1).** The zone TCP was decrypted locally in memory. The key is the fixed one plus each stream's own 0x78 nonce; no session-key file was opened. Nothing decrypted is committed. Real names are replaced by placeholders: the two attacking characters are **P57** and **P82**, other players are not named, and the pet names of the 0x03/0x05 lists are left out. Character, user and session ids and server addresses are left out too. Streams are named by tag and zone port. Monster actor ids (runtime ids of spawned monsters) are kept, because the frame manifest needs them.

## 0. Sources and method

| Tag | Capture | Zone TCP streams decoded (zone, TCP port, character) | UDP sessions walked (`ro-pcap walk-zone`) |
|---|---|---|---|
| D4 | `poc/pcap/zone-20261204-141121-multi_00001_20261204141122.pcap` | D4-D: Dorion 1, 27000, P57 (other weapon, see §7.1) | 1 (Dorion 1) |
| D4 | `poc/logs/pcap/zone-full-20261204-194822-ALLIFACES_00001_20261204194824.pcap` | D4-L: Lunaskar Kingdom 1, 22000, P57 (c2s nearly empty) | 1 (Lunaskar Kingdom 1) |
| D6A | `captures/full-proxy-20261206-190608_00001_20261206190615.pcapng` | D6A-V: Death Valley 1, 26000, P82; D6A-L: Lunaskar Kingdom 1, 22000, P82 | 2 |
| D6B | `captures/proxy-20261206-195717_00001_20261206195720.pcapng` | D6B-L1: Lunaskar Kingdom 1, 22000, P57; D6B-D1: Dorion 1, 27000, P57; D6B-L2: Lunaskar Kingdom 1, 22000, P82; D6B-D2: Dorion 1, 27000, P82 | 4 (three of them go on over a second capture interface; `walk-zone` joins the pieces, §2) |
| S1 | `captures/session1-game.pcapng` | S1-D: Dorion 1, 27000, P57 | 2 |
| S2 | `captures/session2-game.pcapng` (Phase 2 Task 13 session) | S2-D1: Dorion 1, 27000; S2-D2: Dorion 2, 27001; S2-L: Lunaskar Kingdom 1, 22000; all P57 | 3 |
| S3 | `captures/proxy-20261210-220526_00001_20261210220537.pcapng` (2026-12-10 22:05) | S3-L: Lunaskar Kingdom 1, 22000, P57; S3-D: Dorion 1, 27000, P82 | 2 |
| — | `captures/proxy-20261210-214036_*` | no zone traffic (as found in Phase 2) | — |
| — | `captures/session3-game.pcapng` | 2.9 KB, no zone stream | — |
| — | `captures/full-proxy-20261206-185626_*` | 392 bytes, empty | — |
| — | `captures/social-records-20261206` | Socket.IO chat, clan and auction records; no zone records; not walked | — |

Frame numbers are pcap frame numbers of the capture named by the tag. A TCP record's frame is the frame that completes it.

**TCP, first version (2026-12-11).** The method was a local copy of the prototype's decoder (git-ignored). It kept the pcap frame number and time, dropped TCP retransmissions, and inflated the s2c 0x04 zlib envelopes into their inner record. Fields were read with the catalog layouts (`catalog/tcp/opcodes/*.toml`, the generated readers in `crates/ro-protocol/src/generated/tcp/`).

**TCP, corrected 2026-12-12 (Phase 3 Task 15a).** The counts and frames of §1.3, §1.6, §2 and §3 are now those of `ro-pcap walk-tcp` (the same key and nonce, in memory; a text of a record is printed as its length only). They are committed as `tests/golden/2026-12-04/phase3/existing/tcp-inventory.toml` (counts and frame numbers only), and the `full` test `tcp_walk_counts_match_the_offline_inventory` walks the captures and compares every number. The local copy of the first version lost records in several ways; two of them are:
- **It dropped a TCP segment whose sequence number it had seen before, also when the segment was longer than the first time** (old bytes sent again with new ones behind them). The records in the new part were lost: 24 records of the families of §2, in D4-L (8), D6A-L (1), D6B-D1 (1) and D6B-D2 (14).
- **Its spawn list reader stopped at a list's first full player record** (selector 0), so the entries behind it were not counted (§2, §3).

The first two were found by rebuilding the copy's rules from its source and running them next to a correct reassembly: together they lose exactly the records by which the first version's table was short, and no other record of the families of §2.

**A record that the walker read wrongly at first.** The client's first record, 0x79 `login_push`, is sent before the nonce frame, as a plain frame. The walker of the first correction ran it through the session cipher, so it appeared under a wrong opcode. The walker now starts the cipher after the nonce frame, as the catalog fact `tcp.cipher.start` says, and counts that record as c2s 0x79 in every stream; the tables of this document are of that walker. The first version had left such one-byte records out on purpose.

**Spot check, independent of the walker.** A separate local script (not committed) takes the TCP segments from `tshark` without its reassembly, reassembles them by sequence number, and frames, decrypts and inflates them with the facts of `catalog/tcp/facts.toml`. For the 17 zone connections of the seven captures (the 14 streams and three more) it agrees with the walker in 1218 of 1218 values: the record totals, the first and last frames, every count line of the walker with its frame range, the s2c 0x18 flags, the sum of the entry counts in the spawn lists' headers against the walker's entries, and the unit type of every entry of the lists that hold no full player record, list by list (119 of the 448 lists of the 14 streams, 178 of their 1328 entries). Where the cipher starts it takes from the capture, not from the walker: the capture frame that completes the server's nonce frame; a client frame completed before it is read as it is. It checks that rule against the bytes of each connection: exactly one client frame precedes the nonce frame, it is the single plain byte 0x79, and the first client record after the nonce frame and the first server record decrypt to opcode 0x01. Its first run did not have the rule (it decrypted the client's first frame, as the walker did), so it agreed with the walker on that record (previous paragraph). The kill timings of §1.3 were taken from `tshark` frame times. The unit type of an entry of a list with a full player record is the walker's reading alone; all 448 spawn lists decode whole with the catalog layout.

Not redone: §7 rests on the first version's records. Two s2c 0x08/0x01 records were not among them (D6A-L 34406, D6B-D2 59534), so the tick counts of §7.3 can be short by one each.

**UDP.** `ro-pcap walk-zone` gives per session the RPC counts of the decoded classes, the actor opens per archetype, the channel closes by reason and the `BP_NPC_Base_C` opens, reopens and closes. The binary is the debug build in the queue target `.superpowers/target-queue-2` (2026-12-11); nothing was built. In the first version the walker printed no RPC parameter values except those of the Phase 2 zone-change RPCs, so loot, gold, shop and experience values were not readable (§9). Since Task 15a it prints the parameters of the loot, gold, shop, bank, experience and death RPCs with their frames, names the archetype of every actor channel, and walks a session whole when its datagrams are spread over capture interfaces; the UDP numbers of §2 and §6 are from that walker (2026-12-12).

**Client tables used for names and rows:** `data/builds/2026-12-04/live_ram_{MAGIC_TABLE,MAGIC_TYPE1,MAGIC_TYPE3,MAGIC_TYPE4,ITEMBASE,ITEMEXT_*}.jsonl` and `data/builds/2026-12-04/data/database/monster-info.jsonl` (npc ids).

## 1. Monster kills (K132 Q4)

### 1.1 Attackers (login burst: s2c 0x03/0x01 full self record and 0x13/0x02)

Both characters are Priest-line characters: `EPlayerClass` 112 (`Paladin`), nation 1. Base stats are from 0x13/0x02 as (base, item bonus); the skill bonus is 0 for all of them.

| | P57 | P82 |
|---|---|---|
| Level, race | 57, 12 | 82, 13 |
| Frames: self record 0x03/0x01, 0x13/0x02 before the first kill | D6B 5309, 5867; S3 2017, 10835 | D6B 32526, 33045; S3 257870, 400604 |
| Attack / defence | 511 / 136 (D6B-L1), 511 / 184 (S3-L) | 1332 / 341 |
| Max HP / max MP | 766 / 1914 (HP 666 at the S3 login) | 4154 / 3336 (6154 under `Chosen`) |
| STR, STA, DEX, INT, CHA | (228, 16), (60, 0), (55, 5), (75, 4), (50, 0) | (255, 45), (152, 56), (55, 0), (75, 8), (50, 0) |
| Gear score; ability pairs (`ESetUserAbilityPacketBonusType`) | 180; ItemMaxHp 100, ItemMaxMp 100, ItemPhyAc 79 (D6B) or 127 (S3) | 1989; MaxWeightBonus 250, ItemMaxHp 290, ItemMaxMp 302, ItemPhyAc 207 |
| Weapon (equipment slot 6) | 974190236 `Paladin Club` (Damage 88, Delay 149, PoisonDamage 42, MaxHpB 100, MaxMpB 100, Duration 12000) | 146110047 `Earthshaker (+7)` (Damage 156, Delay 149, PoisonDamage 70, Duration 11500) |
| Weapon durability after the first kill's hit | 11996 (D6B), 11994 (S3) | 10542 (D6B), 10539 (S3) |

### 1.2 The kills

Twelve kills in four streams: **11 with the basic attack R** (10 by P57, 1 by P82) and **1 with a skill** (P82, `Superior Impact`). All targets were monsters: 11 Chicken and 1 Manki. Every kill took **one hit**.

| # | Stream | Attacker | Attack | Target (actor; spawn record frame) | Hit values in order | Experience | Gold | Loot |
|---|---|---|---|---|---|---|---|---|
| K1 | D6B-L1 | P57 | R | Chicken L4 HP 20 (505; 5586) | −20 → HP 0 | none seen | not readable | not readable |
| K2 | D6B-L1 | P57 | R | Chicken (504; 5586) | −20 → 0 | none seen | not readable | not readable |
| K3 | D6B-L2 | P82 | R | Chicken (512; 35927) | −20 → 0 | none seen | not readable | not readable |
| K4 | S3-L | P57 | R | Chicken (905; 5386) | −20 → 0 | none seen | not readable | not readable |
| K5 | S3-L | P57 | R | Chicken (904; 4842) | −20 → 0 | none seen | not readable | not readable |
| K6 | S3-L | P57 | R | Chicken (503; 2240) | −20 → 0 | none seen | not readable | not readable |
| K7 | S3-L | P57 | R | Chicken (502; 5660) | −20 → 0 | none seen | not readable | not readable |
| K8 | S3-L | P57 | R | Chicken (498; 59493) | −20 → 0 | none seen | not readable | not readable |
| K9 | S3-L | P57 | R | Chicken (499; 59493) | −20 → 0 | none seen | not readable | not readable |
| K10 | S3-L | P57 | R | Chicken (500; 59493) | −20 → 0 | none seen | not readable | not readable |
| K11 | S3-L | P57 | R | Chicken (776; 67920) | −20 → 0 | none seen | not readable | not readable |
| K12 | S3-D | P82 | skill 30156912 `Superior Impact` (MAGIC_TYPE1 Type 1, hit 290, AddDamage 50, Msp 280) | Manki L10 HP 210 (396; 363958) | −210 → 0 | none seen | not readable | not readable |

Npc ids by name in `monster-info.jsonl`: Chicken = 55006 (unique name). Manki = 52009 (39 Dorion placements); 10001 has the same name but no placement. The TCP records carry no npc id. Whether the UDP spawn information of `BP_NPC_Base_C` carries one is for the peer (R3-05).

UDP around the kills (walker counts per session; `walk-zone` prints the parameter values since Task 15a, they are not copied here):
- **S3-L:** `Default__DropBox_C` 8 opens; c2s `TryToLootBox` 4; s2c `OpenLootContainer` 4, `ChangeGoldClinetSend` 1; no `ClientReceiveLoot` or `UpdateInventoryNativeRobItemClinet`.
- **D6B-L1:** `DropBox_C` 2 opens; c2s `TryToLootBox` 3; no `OpenLootContainer`; s2c `ChangeGoldClinetSend` 1. (The first version saw no box and no gold change: both kills happened while the session's datagrams went over the second capture interface.)
- **D6B-L2:** `DropBox_C` 1; `TryToLootBox` 1; `OpenLootContainer` 1; `ChangeGoldClinetSend` 1.
- **S3-D:** `DropBox_C` 3; `TryToLootBox` 2; `OpenLootContainer` 2; `ClientReceiveLoot` 1; `ChangeGoldClinetSend` 1.

`ChangeGoldClinetSend` also appears once in sessions without any loot (D6A-V, D6A-L, D6B-D2, S2-D2), so a gold change cannot be tied to a kill by counting.

### 1.3 What a kill looks like on the zone TCP

**Basic attack R** (K1–K11; the frames are in §1.6):
1. c2s **0x06** of 11 bytes: (0x06, 0x01, registry 1, u64 target actor), carrying the kill's own monster. It comes before **every one of the 11 kills**, and once more in S2-L (frame 15776; no hit followed). The layout is not in the catalog, so the walker and the fixtures keep it as an open record.
2. s2c **0x34/0x00** `item_durability_update_self`: slot 6, slot type 2 (equipment), the weapon's durability −1.
3. c2s **0x18/0x01**.
4. s2c **0x15/0x02** and s2c **0x06**, in the same frame.
5. The s2c 0x18 echo (flag 1) with the attacker's actor id.

**The hit resolves from the c2s 0x06 (R3-06).** Milliseconds after the c2s 0x06, from the capture times of the frames of §1.6:

| | K1 | K2 | K3 | K4 | K5 | K6 | K7 | K8 | K9 | K10 | K11 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| s2c 0x34/0x00 | 21 | 73 | 18 | 58 | 17 | 16 | 40 | 18 | 16 | 20 | 60 |
| c2s 0x18/0x01 | 49 | 57 | 32 | 41 | 32 | 32 | 32 | 32 | 33 | 32 | 43 |
| s2c 0x15/0x02 with 0x06 | 64 | 73 | 48 | 58 | 49 | 49 | 40 | 49 | 49 | 54 | 60 |

In 7 of 11 kills (K1, K3, K5, K6, K8, K9, K10) the wear answer 0x34 arrives 16–21 ms after the c2s 0x06. That is one round trip (the smallest ping round trip of these streams is 17 ms), and 12–28 ms **before** the client sends its 0x18/0x01. So the server resolves the hit from the c2s 0x06 alone, and the c2s 0x18/0x01 is not what triggers it. In the other four kills (K2, K4, K7, K11) the 0x34 comes 40–73 ms after the 0x06, in the frame of the hit records. No decoded c2s UDP RPC carries an attack either: the c2s counts of S3-L hold only quest, loot, NPC, option and connection RPCs. What one-hit kills cannot show is whether a further swing on a target that survives needs a new c2s 0x06 (session A `#a2`; `docs/phase-3/blockers.md` R3-06).

**s2c 0x15/0x02 `name_message_hp_2`** (G-P3-09), 12 of 12 kills:
- `scope` 1, `attached_value` = −(the target's HP before the hit) (−20, −210), `name` = the target's display name (`Chicken`, `Manki`).
- `event_flag` 0, `actor_registry` 0, `actor_id` = the monster, `hp` 0.

The two other 0x15/0x02 frames (D6A-L 31960, D6B-D2 49423) follow P82's own cast of 30156993 `Chosen` (MAGIC_TYPE4 MaxHp +2000). There `scope` is 0, `attached_value` +2000, `name` = the caster's own character name (placeholder), `actor_registry` 1, and `hp` 6154 = the new maximum.

**s2c 0x06 `player_attack_event`** (first capture of this record):
- `attack_kind` 1 (melee) in 11 of 11, `attacker_actor_id` = the attacker, `target_registry` 1, `target_actor_id` = the monster.
- `is_random` 1 in 5 of 11 (K1, K2, K4, K7, K9) and 0 in 6. `is_unlock_value` 1 in 11 of 11.
- This confirms the attacker-first order that G-P3-09 rested on the decompiled event body.

**Skill** (K12, all in frame 401199 unless noted):
- c2s **0x19** of 40 bytes (frame 401192): caster type 1, **cast mode 1**, skill id, u64 target actor 396, registry 1, then 24 zero bytes. The catalog knows only cast mode 2 (ground target, x/y/z), so this targeted form is a catalog gap for Task 16.
- s2c **0x19** `skill_damage_hit`: `hit_type` 1, `skill_or_damage_value` = the skill id, `has_secondary_target` 1, secondary target = the Manki (registry 1).
- s2c **0x14** on the Manki, `effect_flag` 36.
- s2c **0x34** (weapon 10539, §7.2).
- s2c **0x15/0x02** (−210, HP 0).
- s2c **0x20** success with the skill id.
- s2c 0x08/0x01 MP 3336 → 3056 (−280 = `Msp`).

### 1.4 Damage table (input to `parity.md`, Task 34)

Every hit is a one-hit kill, and the record carries the HP the target had, not the damage rolled. All 12 samples are therefore **censored from below**: the true damage was at least the value shown.

| Group (attacker profile, attack, target) | Samples | Value | Usable as |
|---|---|---|---|
| P57 (attack 511, `Paladin Club`), R, Chicken L4 HP 20 | 10 (K1, K2, K4–K11) | ≥ 20 each | lower bound: our minimum damage of this group must be ≥ 20 |
| P82 (attack 1332, `Earthshaker (+7)`), R, Chicken | 1 (K3) | ≥ 20 | lower bound |
| P82, `Superior Impact` 30156912, Manki L10 HP 210 | 1 (K12) | ≥ 210 | lower bound |

No uncensored hit value exists in the existing captures. That includes damage dealt to monsters, damage taken from monsters and damage between players: an onlooker's TCP carries none of the Death Valley PvP hits. N1, N2 and N3 of the capture plan therefore start at 0 samples.

### 1.5 Experience table

| Group | Kills | Experience messages |
|---|---|---|
| P57 (level 57) on Chicken (level 4) | 10 | 0 |
| P82 (level 82) on Chicken (level 4) | 1 | 0 |
| P82 (level 82) on Manki (level 10) | 1 | 0 |

No `ChangeExpClinet` or `UpdateExpClinet` arrives in any of the 15 walked UDP sessions, and no TCP record besides those of §1.3 follows a kill. The client sends `Server_SetDisableXPGain` once per login in 13 of the 15 sessions (not in D6B-D1 and S1's second session). Its parameter `nValue` is **false in all 13** (walker, Task 15a). If the parameter is the option's state, experience gain was not switched off, and the option is not what made the zero; a level-difference rule stays the candidate. The first version could not read the value and left both causes open. K1 starts at 0 usable samples. Before session A, the XP option must be checked on screen (§10).

### 1.6 Fixtures and frame manifest

The twelve kills are fixtures since Phase 3 Task 15a: `ro-pcap convert-combat` cut them with the frame manifests `manifest-d6b.toml` (K1–K3) and `manifest-s3.toml` (K4–K12) into `combat-d6b.jsonl` (21 records) and `combat-s3.jsonl` (64 records) under `tests/golden/2026-12-04/phase3/existing/`. K1–K11 are seven records each: the monster's spawn entry, the c2s 0x06, the 0x34/0x00, the c2s 0x18/0x01, the 0x15/0x02, the s2c 0x06 and the s2c 0x18 echo. K12 is eight. The table below is the manifests' content. All frames are s2c unless marked c2s.

| Kill | Capture | Login burst | Spawn record 0x03/0x05 | c2s 0x06 | 0x34/0x00 | c2s 0x18/0x01 or 0x19 | 0x15/0x02 + 0x06 (+0x19, 0x14, 0x20 for K12) |
|---|---|---|---|---|---|---|---|
| K1 | D6B | 5309, 5867 | 5586 | 8772 | 8774 | 8777 | 8779 |
| K2 | D6B | 5309, 5867 | 5586 | 9628 | 9641 | 9633 | 9641 |
| K3 | D6B | 32526, 33045 | 35927 | 36244 | 36249 | 36252 | 36257 |
| K4 | S3 | 2017, 10835 | 5386 | 11883 | 11891 | 11889 | 11891 |
| K5 | S3 | 2017, 10835 | 4842 | 12721 | 12724 | 12727 | 12732 |
| K6 | S3 | 2017, 10835 | 2240 | 13339 | 13341 | 13345 | 13348 |
| K7 | S3 | 2017, 13626 | 5660 | 13796 | 13806 | 13804 | 13806 |
| K8 | S3 | 2017, 61223 | 59493 | 68427 | 68431 | 68436 | 68439 |
| K9 | S3 | 2017, 61223 | 59493 | 69233 | 69236 | 69239 | 69242 |
| K10 | S3 | 2017, 61223 | 59493 | 72200 | 72203 | 72205 | 72208 |
| K11 | S3 | 2017, 76316 | 67920 | 84617 | 84628 | 84625 | 84628 |
| K12 | S3 | 257870, 400604 | 363958 | — | 401199 | 401192 (0x19) | 401199 |

The first version of this table lacked most of the c2s 0x06 frames, though the records were on the wire: its decoder lost them (§0, correction).

In the fixtures the attacker's actor id, character id and name are replaced in place (the 0x15 `name` of a self-target is a character name); monster names and ids are kept; there is no address.

## 2. Record families per stream (counts and frame ranges; facts only)

Counts per record, then (first–last frame), from `ro-pcap walk-tcp` (the committed `tcp-inventory.toml`, §0). A record is named as the walker counts it: by opcode and, where the catalog has sub-opcodes, sub-opcode. The s2c 0x18 records are listed by their `combat_flag` field. "0x03/0x05 entries" counts every entry of every s2c `actor_spawn_full_list` by its unit type (`UnitType`). The first version counted a list only up to its first full player record, so its entry numbers were lower; its record counts were short where §0 says.

| Stream | Combat TCP | Item TCP | HP/MP and stats TCP | 0x03/0x05 entries by unit type |
|---|---|---|---|---|
| D4-D | c2s 0x18/0x01 3 (3261–6092); c2s 0x19 7 (4077–4631); s2c 0x09 3 (3144–6739); s2c 0x11 1 (5371); s2c 0x14 3 (3766–4411); s2c 0x18 flag 1 7 (3264–7155); s2c 0x19 4 (3533–4401); s2c 0x20 6 (4090–4633); s2c 0x23 1 (4090) | c2s 0x29/0x00 4 (5096–5767); c2s 0x29/0x01 2 (5598–5899); s2c 0x12 17 (1490–5910); s2c 0x29/0x01 2 (5609–5910); s2c 0x29/0x02 14 (2217–7214); s2c 0x29/0x03 4 (5107–5776); s2c 0x31/0x01 1 (1552) | s2c 0x08/0x00 3 (1490–5609); s2c 0x08/0x01 12 (1483–7037); s2c 0x08/0x03 1 (5371); s2c 0x13/0x02 14 (1490–5910) | NPCs 10 (2214–2244); players 72 (2182–6756) |
| D4-L | s2c 0x09 7 (2768–6404); s2c 0x18 flag 1 50 (5277–8286); s2c 0x19 2 (7937–8232); s2c 0x23 7 (4922–8232) | s2c 0x12 8 (1793); s2c 0x29/0x02 12 (5039–5795); s2c 0x31/0x01 1 (1822) | s2c 0x08/0x00 1 (1793); s2c 0x08/0x01 9 (1789–4378); s2c 0x13/0x02 1 (1793) | — |
| D6A-V | c2s 0x18/0x01 6 (20519–22427); c2s 0x18/0x02 1 (23368); c2s 0x19 2 (19332–23142); s2c 0x09 6 (15893–22078); s2c 0x11 1 (20653); s2c 0x14 82 (15577–24214); s2c 0x16 10 (20860–24214); s2c 0x18 flag 0 1 (20618); s2c 0x18 flag 1 124 (15137–24224); s2c 0x18 flag 2 5 (16852–23387); s2c 0x18 flag 3 10 (17585–23119); s2c 0x19 67 (15137–24188); s2c 0x20 2 (19345–23171); s2c 0x23 91 (15137–24156) | s2c 0x12 19 (14874–24247); s2c 0x29/0x02 14 (15330–20632); s2c 0x31/0x01 1 (15063) | s2c 0x08/0x00 1 (14874); s2c 0x08/0x01 18 (14860–24224); s2c 0x08/0x03 2 (20653–22787); s2c 0x08/0x04 1 (22787); s2c 0x13/0x02 9 (14874–23171) | NPCs 6 (15546–15743); monsters 39 (15546–16899); players 143 (15416–23853) |
| D6A-L | c2s 0x18/0x01 2 (29373–29872); c2s 0x19 3 (31571–31946); s2c 0x09 1 (26516); s2c 0x11 1 (33151); s2c 0x15/0x02 1 (31960); s2c 0x18 flag 1 2 (29389–29886); s2c 0x19 2 (31581–31722); s2c 0x20 2 (31608–31960); s2c 0x23 2 (31608–31960) | s2c 0x12 18 (24677); s2c 0x29/0x02 4 (25042–25207); s2c 0x31/0x01 1 (24721) | s2c 0x08/0x00 3 (24677–31960); s2c 0x08/0x01 26 (24672–41319); s2c 0x08/0x03 1 (33151); s2c 0x13/0x02 9 (24677–33151) | NPCs 9 (24961–34142); monsters 20 (24961–39677); pets 2 (24975–24993); players 15 (24961–32587) |
| D6B-L1 | c2s 0x06 2 (8772–9628); c2s 0x18/0x00 2 (6272–9313); c2s 0x18/0x01 6 (6269–9633); s2c 0x06 2 (8779–9641); s2c 0x09 2 (7932–7934); s2c 0x15/0x02 2 (8779–9641); s2c 0x18 flag 0 2 (6275–9314); s2c 0x18 flag 1 6 (6271–9648) | s2c 0x12 9 (5282–10180); s2c 0x29/0x02 4 (5648–5867); s2c 0x31/0x01 1 (5331); s2c 0x34/0x00 2 (8774–9641) | s2c 0x08/0x00 1 (5282); s2c 0x08/0x01 7 (5275–10315); s2c 0x13/0x02 6 (5282–5867) | NPCs 4 (5586–6585); monsters 10 (5586–9444); players 2 (5586–5610) |
| D6B-D1 | s2c 0x09 2 (13322–14141); s2c 0x18 flag 1 5 (12423–15587); s2c 0x18 flag 2 1 (12977); s2c 0x19 1 (12625); s2c 0x23 4 (12625–14321) | s2c 0x12 8 (11421); s2c 0x29/0x02 8 (11829–14926); s2c 0x31/0x01 1 (11479) | s2c 0x08/0x00 1 (11421); s2c 0x08/0x01 5 (11414–15153); s2c 0x13/0x02 6 (11421–11982) | NPCs 6 (11861–12306); players 99 (11655–15595) |
| D6B-L2 | c2s 0x06 1 (36244); c2s 0x18/0x00 1 (36052); c2s 0x18/0x01 2 (36050–36252); s2c 0x06 1 (36257); s2c 0x09 1 (34720); s2c 0x15/0x02 1 (36257); s2c 0x18 flag 0 1 (36060); s2c 0x18 flag 1 4 (36054–36355) | s2c 0x12 19 (32484–37206); s2c 0x29/0x02 4 (32842–33045); s2c 0x31/0x01 1 (32540); s2c 0x34/0x00 1 (36249) | s2c 0x08/0x00 1 (32484); s2c 0x08/0x01 7 (32475–37238); s2c 0x13/0x02 6 (32484–33045) | NPCs 9 (32775–35927); monsters 20 (32775–35927); pets 2 (35905–36196); players 6 (35905–36145) |
| D6B-D2 | c2s 0x16 1 (49411); c2s 0x18/0x01 1 (43586); c2s 0x19 9 (47975–55195); s2c 0x09 68 (39938–66321); s2c 0x11 4 (49984–56241); s2c 0x14 3 (49148–65252); s2c 0x15/0x02 1 (49423); s2c 0x16 1 (49413); s2c 0x18 flag 1 121 (38212–66207); s2c 0x18 flag 2 3 (39199–59777); s2c 0x18 flag 3 2 (59397–59882); s2c 0x19 70 (38495–66330); s2c 0x20 7 (47983–55200); s2c 0x23 113 (38495–66330) | s2c 0x12 19 (38122–64559); s2c 0x29/0x02 172 (38386–66040); s2c 0x31/0x01 1 (38172) | s2c 0x08/0x00 3 (38122–49423); s2c 0x08/0x01 53 (38068–65447); s2c 0x08/0x03 4 (49984–56241); s2c 0x13/0x02 15 (38122–56241) | NPCs 9 (38643–55684); players 238 (38427–66241) |
| S1-D | c2s 0x19 17 (1324–2950); s2c 0x09 3 (974–3462); s2c 0x11 2 (2017–2913); s2c 0x18 flag 1 37 (258–3411); s2c 0x18 flag 2 1 (2139); s2c 0x19 14 (772–3043); s2c 0x20 17 (1328–2955); s2c 0x23 11 (775–3043) | s2c 0x12 9 (140–3396); s2c 0x29/0x02 9 (921–3500); s2c 0x31/0x01 1 (178) | s2c 0x08/0x00 1 (140); s2c 0x08/0x01 12 (136–3103); s2c 0x08/0x03 2 (2017–2913); s2c 0x13/0x02 11 (140–2955) | NPCs 7 (901–1693); players 105 (879–3352) |
| S2-D1 | c2s 0x18/0x01 4 (3654–4475); c2s 0x19 1 (3386); s2c 0x09 10 (401–5106); s2c 0x11 1 (4135); s2c 0x18 flag 1 23 (549–4556); s2c 0x18 flag 2 3 (3317–5040); s2c 0x18 flag 3 23 (2085–3630); s2c 0x19 19 (235–4872); s2c 0x20 1 (3392); s2c 0x23 31 (235–5210) | s2c 0x12 9 (162–5308); s2c 0x29/0x02 29 (453–5373); s2c 0x31/0x01 1 (200) | s2c 0x08/0x00 1 (162); s2c 0x08/0x01 11 (157–3697); s2c 0x08/0x03 1 (4135); s2c 0x13/0x02 8 (162–4135) | NPCs 7 (584–861); pets 3 (584–4614); players 107 (384–5121) |
| S2-D2 | s2c 0x09 2 (6639–6740); s2c 0x18 flag 1 1 (7495); s2c 0x19 1 (7817); s2c 0x23 1 (7817) | s2c 0x12 9 (5687–7981); s2c 0x29/0x02 4 (5987–6121); s2c 0x31/0x01 1 (5735) | s2c 0x08/0x00 1 (5687); s2c 0x08/0x01 5 (5683–7830); s2c 0x13/0x02 6 (5687–6121) | NPCs 9 (5950–5960); players 11 (5950–6915) |
| S2-L | c2s 0x06 1 (15776); c2s 0x18/0x00 2 (15581–15677); c2s 0x18/0x01 15 (15575–34629); c2s 0x19 6 (16005–30799); s2c 0x09 5 (9644–26373); s2c 0x11 6 (17240–32036); s2c 0x18 flag 0 2 (15587–15688); s2c 0x18 flag 1 18 (15582–34631); s2c 0x19 6 (16011–30813); s2c 0x20 6 (16011–30813); s2c 0x23 16 (16011–30813) | c2s 0x29/0x00 2 (34751–35010); c2s 0x29/0x01 4 (34883–35299); s2c 0x12 18 (8111–35309); s2c 0x29/0x01 4 (34892–35309); s2c 0x29/0x02 22 (8349–35309); s2c 0x29/0x03 2 (34757–35022); s2c 0x31/0x01 1 (8135) | s2c 0x08/0x00 3 (8111–34892); s2c 0x08/0x01 27 (8107–36815); s2c 0x08/0x03 6 (17240–32036); s2c 0x13/0x02 24 (8111–35309) | NPCs 14 (8288–20248); monsters 47 (8288–34844); pets 1 (19519); players 21 (8288–25722) |
| S3-L | c2s 0x06 8 (11883–84617); c2s 0x18/0x00 10 (11698–86549); c2s 0x18/0x01 29 (4167–91186); c2s 0x19 16 (2773–101037); s2c 0x06 8 (11891–84628); s2c 0x09 3 (3848–20645); s2c 0x11 7 (7107–121505); s2c 0x15/0x02 8 (11891–84628); s2c 0x18 flag 0 10 (11707–86560); s2c 0x18 flag 1 30 (4176–215504); s2c 0x19 8 (5719–101041); s2c 0x20 16 (2788–101045); s2c 0x23 8 (5729–101045); s2c 0x38/0x01 1 (193109) | s2c 0x12 10 (1997); s2c 0x29/0x02 8 (2272–12627); s2c 0x31/0x01 1 (2037); s2c 0x34/0x00 8 (11891–84628) | s2c 0x08/0x00 1 (1997); s2c 0x08/0x01 22 (1990–101070); s2c 0x08/0x03 7 (7107–121505); s2c 0x13/0x02 20 (1997–121353) | NPCs 16 (2226–72275); monsters 52 (2226–233986); players 8 (2226–209801) |
| S3-D | c2s 0x18/0x00 1 (400589); c2s 0x18/0x01 16 (264782–410969); c2s 0x18/0x03 1 (400596); c2s 0x19 16 (302594–409800); s2c 0x09 14 (267548–341021); s2c 0x11 8 (304825–410685); s2c 0x14 2 (264038–401199); s2c 0x15/0x02 1 (401199); s2c 0x18 flag 0 1 (400597); s2c 0x18 flag 1 109 (258479–410970); s2c 0x18 flag 3 4 (336393–400603); s2c 0x19 32 (264038–409801); s2c 0x20 16 (302604–409806); s2c 0x23 35 (266423–409806) | s2c 0x12 19 (255375–384692); s2c 0x29/0x02 51 (258611–384955); s2c 0x31/0x01 1 (258395); s2c 0x34/0x00 2 (384692–401199) | s2c 0x08/0x00 1 (255375); s2c 0x08/0x01 36 (255369–411178); s2c 0x08/0x03 8 (304825–410685); s2c 0x13/0x02 26 (255375–410685) | NPCs 8 (268190–358526); monsters 20 (359137–410720); pets 6 (268190–359754); players 165 (259370–410419) |

Not in any stream: s2c 0x07, 0x21, 0x24, 0x25, 0x26, 0x30, 0x40, 0x81, 0x84 and c2s 0x21, 0x30. The only 0x38 is S3-L 193109, the town-return re-use refusal already in Phase 2 (`docs/phase-2/blockers.md` R-04 #1).

**UDP per session** (`ro-pcap walk-zone`). "BP_NPC_Base_C" counts the walker's "NPC archetypes" line: first opens / reopens under the same NetGUID / dynamic opens.

| Session | BP_NPC_Base_C opens | BP_NPC_Base_C closes (frames) | `DropBox_C` opens | All actor-channel closes | Loot, gold, shop, bank RPCs (count) | Death RPCs |
|---|---|---|---|---|---|---|
| D4-D Dorion 1 | 0 / 0 / 0 | — | 0 | Relevancy 113 | s2c `UpdateInventoryNativeRobItemClinet` 1 | — |
| D4-L Lunaskar Kingdom 1 | 4 / 3 / 7 | Relevancy 4 (1796–2643) | 0 | Relevancy 10 | — | — |
| D6A-V Death Valley 1 | 0 / 0 / 0 | — | 0 | Destroyed 3, Relevancy 72 | s2c `ChangeGoldClinetSend` 1 | s2c `ClinetNativeDeatNotice` 14 |
| D6A-L Lunaskar Kingdom 1 | 14 / 6 / 20 | Relevancy 14 (24689–40232) | 0 | Destroyed 1, Relevancy 30 | s2c `ChangeGoldClinetSend` 1 | — |
| D6B-L1 Lunaskar Kingdom 1 | 6 / 4 / 10 | Relevancy 6 (5291–10184) | 2 | Relevancy 7 | c2s `TryToLootBox` 3; s2c `ChangeGoldClinetSend` 1 | — |
| D6B-D1 Dorion 1 | 0 / 0 / 0 | — | 0 | Destroyed 1, Relevancy 84 | — | — |
| D6B-L2 Lunaskar Kingdom 1 | 14 / 6 / 20 | Relevancy 15 (32488–36680) | 1 | Relevancy 15 | c2s `TryToLootBox` 1; s2c `OpenLootContainer` 1, `ChangeGoldClinetSend` 1 | — |
| D6B-D2 Dorion 1 | 0 / 0 / 0 | — | 0 | Destroyed 21, Relevancy 473 | c2s `AskServerIfPazarCreationAllowed` 1, `ServerPazarKurNativeV2` 1, `AuctionHouse_Buy_Items` 1; s2c `ChangeGoldClinetSend` 1 | — |
| S1-D Dorion 1 | 0 / 0 / 0 | — | 0 | Relevancy 321 | — | — |
| S2-D1 Dorion 1 | 0 / 0 / 0 | — | 0 | Destroyed 2, Relevancy 309 | — | — |
| S2-D2 Dorion 2 | 0 / 0 / 0 | — | 0 | Relevancy 95 | s2c `ChangeGoldClinetSend` 1 | — |
| S2-L Lunaskar Kingdom 1 | 18 / 29 / 47 | Relevancy 38 (8114–34281) | 4 | Destroyed 3, Relevancy 61 | c2s `SendServerShopBuying` 1, `SendServerShopSelling` 1, `BankaGoldIslemServer` 1, `AskServerIfPazarCreationAllowed` 1, `ServerPazarKurNativeV2` 1; s2c `ChangeGoldClinetSend` 4, `ClientReceiveLoot` 1, `UpdateInventoryNativeRobItemClinet` 1, `BankaGoldIslemClinet` 1 | — |
| S3-L Lunaskar Kingdom 1 | 21 / 31 / 52 | Relevancy 48 (2000–225335) | 8 | Destroyed 11, Relevancy 52 | c2s `TryToLootBox` 4; s2c `OpenLootContainer` 4, `ChangeGoldClinetSend` 1 | — |
| S3-D Dorion 1 | 16 / 4 / 20 | Relevancy 14 (363873–411821) | 3 | Destroyed 19, Relevancy 537 | c2s `TryToLootBox` 2, `AuctionHouse_Buy_Items` 1; s2c `OpenLootContainer` 2, `ClientReceiveLoot` 1, `ChangeGoldClinetSend` 1 | — |

S1's second session (Dorion 2, 541 s2c datagrams) opens nothing. Three of D6B's four sessions go on over a second capture interface (637, 681 and 2059 datagrams of D6B-L1, D6B-D1 and D6B-D2); the rows above are of the whole sessions, which is why D6B-L1 and D6B-D2 differ from the first version. No session carries `ChangeExpClinet`, `UpdateExpClinet`, `DeathNotify`, `ClinetDeatNotice`, `RespawnClient`, `LootError`, `BuyingError` or `SellingError`. One level change is on the wire: D6B-D2 frame 56309 carries `ChangePlayerLvlMultiCast` and `ChangePlayerLevelMulticast` (`NewValue` 58) once each; the stream's own character is level 82, so it is another player's.

## 3. Monsters seen

From the monster entries of s2c 0x03/0x05 (selector 1, `unit_type` 2 `UnitMonster`, short body): 208 entries in the 14 streams. 202 list the monster at full HP. Six list it with HP 0, a dead monster in view: five Chicken in D6B-L2 (frames 35905 and 35927) and one Manki in S3-D (360188).

| Monster | npc id (by name, `monster-info.jsonl`) | Level | Max HP | Max MP | Nation | `box_drop_type` | `ai_hp_turn` | Distinct actors (stream: count, first frame) |
|---|---|---|---|---|---|---|---|---|
| Chicken | 55006 | 4 | 20 | 120 | 3 (`NONE`) | 0 | 0 | S2-L 18 (8288), S3-L 21 (2226), D6A-L 13 (24961), D6B-L1 6 (5586), D6B-L2 14 (32775) |
| Beast | 40021 | 38 | 2226 | 2824 | 3 | 0 | 0 | D6A-L 1 (36329) |
| Manki | 52009 (10001 has the same name, no placement) | 10 | 210 | 642 | 3 | 0 | 0 | S3-D 15 (359137) |
| Monkster | 52010 | 13 | 280 | 1182 | 3 | 0 | 0 | S3-D 1 (410720) |
| Tower | none (not a `monster-info` row) | 70 | 1,000,000 | 2000 | 1 (`KARUS`) | 0 | 0 | D6A-V 26 (15546) |

This confirms the G-P3-01 seeds (Beast, Chicken, Tower) and adds Manki and Monkster. The other selector-1 entries:
- Placed NPCs (`unit_type` 1), 114 entries, no short body: max HP 100,000 or 50,000,000, MP 2000, nation 0 or 1.
- Pets (`unit_type` 3), 14 entries, with a short body: level 50, max HP 6.

Attack, defence, resistances, experience and gold of a monster are not on the wire.

## 4. Other damage and HP values seen

No damage value appears besides the 12 kill records of §1. The other HP values are:
- the two `Chosen` records of §1.3 (+2000, self);
- the own s2c 0x08/0x00 HP records at login and at equipment changes (§7.1).

None of the s2c 0x19 frames carries a damage value: in all 226 of them `skill_or_damage_value` is a client MAGIC table id. That includes the 67 in Death Valley, cast by other players. The 82 s2c 0x14 in D6A-V are other players' heal, cure and potion effects (`Miracle` 63, `Purifier` 7, `Sharp Eye` 5, mana potions 7) with `effect_flag` spread over 0–98; the meaning of `effect_flag` stays open. Neither attacker took a hit in any capture.

## 5. Buffs seen (s2c 0x23 `magic_type4_damage`) with their MAGIC_TYPE4 row

320 frames, 48 skill ids, all with `actor_realm` 0 and exactly 24 bytes. For **every** frame:
- `magic_type4_kind` = MAGIC_TYPE4 `BuffType`;
- `speed` = MAGIC_TYPE4 `Speed` (100, 150, 175, 200);
- `duration` ≤ MAGIC_TYPE4 `Duration` × 1000.

So `duration` is the **remaining time in milliseconds**. It equals `Duration` × 1000 on a fresh cast, which arrives in the frame of the caster's s2c 0x19 and 0x20. It is smaller when a buffed actor enters view or the player logs in. The byte the catalog calls `stun` is **1 in 320 of 320** frames, though no captured buff is a stun; its meaning stays open (register line).

**Buff end:** s2c **0x11** `bp_u8_u32_u8_update` carries `slot_flag` 4, the skill id and `kind` = the buff's `BuffType`. For 14 own `Sprint` casts (10 s) it arrived **10.05–10.63 s** after the cast's 0x23 (S2-L 6, S3-L 7, D6A-L 1). 31 of the 32 s2c 0x08/0x03 `party_member_status_update` records come in the same frame as such an 0x11. One s2c 0x08/0x04 `party_member_remove_skill` (D6A-V 22787, skill 30029288 `Herring`) was seen.

The prototype's `poc/data/skill-effects.json` (30 rows) is a subset of the appendix table, which adds 18 ids.

## 6. Closed `BP_NPC_Base_C` channels and their reasons

All **139** closes of a spawned-NPC channel across the 15 sessions carry reason **`Relevancy`** (per session in §2). Each is a plain close bunch with a 0-bit payload. **None carries `Destroyed`**, also in the four sessions with kills (D6B-L1 2 kills, D6B-L2 1, S3-L 8, S3-D 1). A killed monster's channel is therefore not closed with `Destroyed` at the kill. Either it stays open (the corpse, then the respawn on the same actor) or it closes later for relevancy. Which one, and what the death carries on UDP, the peer's `BP_NPC_Base_C` walk must show (R3-05, R3-08).

The **61** `Destroyed` closes of the sessions are other archetypes, which the walker names since Task 15a: `ModularPlayerCharacter_C` 45 (other players' characters), `DropBox_C` 11, `MerchantProxyLite_C` 5.
- S3-L: 11 (`DropBox_C` 8, of 8 opened there; players 3).
- S3-D: 19 (`DropBox_C` 3, of 3 opened; merchant proxies 2; players 14).
- D6B-D2: 21 (merchant proxies 2; players 19).
- D6A-V: 3, S2-L: 3, S2-D1: 2, D6A-L: 1 (players).
- D6B-D1: 1 (a merchant proxy).

So a loot box is closed with `Destroyed` in S3 (11 of 11) and with `Relevancy` in S2-L (4 of 4); the boxes of D6B-L1 (2) and D6B-L2 (1) were still open when the session ended.

The individual close frames are in the walker output (`ro-pcap walk-zone --capture <file>`, lines "dynamic actor Default__BP_NPC_Base_C … closed"). They are not copied here.

## 7. Other K33 findings

### 7.1 Item stat effects (s2c 0x13/0x02 around equipment changes)

| Stream, c2s frame | Change | Client row | 0x13/0x02 change |
|---|---|---|---|
| D4-D 5096 | unequip 281005006 `Priest Leather Boots (+6)` | Ac 13 | defence 184 → 171 |
| D4-D 5226 | unequip 281002006 `Priest Leather Pants (+6)` | Ac 35 | defence 171 → 136 |
| D4-D 5387 | unequip weapon 974190238 `Paladin Club` | Damage 116, MaxHpB 150, MaxMpB 150 | attack 649 → 85, max HP 816 → 666, max MP 1964 → 1814 |
| D4-D 5598 | equip weapon 974190236 `Paladin Club` | Damage 88, MaxHpB 100, MaxMpB 100, Duration 12000 | attack 85 → 511, max HP 766, max MP 1914; multicast durability 12000 |
| D4-D 5767, 5899 | unequip and equip 330150025 `Bronze Ring` | DexB 5 | DEX item bonus 5 → 0 → 5 |
| S2-L 34751 … 35299 | weapon 974190236 off and on, gloves off and on, then boots and pants on | Damage 88, MaxHpB 100, MaxMpB 100; Ac 13, 13, 35 | attack 511 → 85 → 511, max HP 766 → 666 → 766; defence 136 → 123 → 136 → 149 → 184 |

Fits, all exact at the observed points:
- **Armour:** defence = level + ItemPhyAc for P57 (57 + 79 = 136, 57 + 127 = 184). ItemPhyAc is the sum of the worn armour's `Ac` (cap 25 + vest 41 + gloves 13 = 79; + pants 35 + boots 13 = 127). The class-112 `COEFFICIENT.Ac` is 1.0, so this matches HDKO's `coef.ac × (level + armour Ac)` (`hdko/game/unit/Upc.cpp:5356`, 2369 form, inspiration only). P82: 341 = 1.18 × (82 + 207), consistent with an 18 % defence bonus of unknown source (2369 `m_sTotalAc += bDefenseBonus × m_sTotalAc / 100`).
- **Attack:** 4 of 4 configurations match the 2369 form in HDKO `Upc.cpp:5349-5355` exactly after truncation: `0.005 × D × (STR + 40) + c × D × level × STR + 3 + (base STR − 150 if base STR > 150)`. Here `STR` = base + item bonus, `D` = the weapon's `Damage` and `c` = `COEFFICIENT` class 112 `club` 0.00025. P57: D 88 → 511.9, D 116 → 649.05, unarmed with D = 1 → 85.9. P82: D 156 → 1332.6. Unarmed with D = 0 would give 81, not 85, so "unarmed counts as `Damage` 1" is fitted, not known.
- **Max HP:** `hp coefficient × level² × STA + 0.1 × level × STA + STA / 5 + 20` + ItemMaxHp. It matches 2 of 2 (P57 666 + 100, P82 3864 + 290) **only with integer division `STA / 5`**; HDKO's `/ 5.0` gives 4155 for P82.
- **Max MP:** the same form with INT does **not** fit (P57 gives 871, observed 1814 without the weapon), so the MP formula stays open.
- **Weight:** unequipping does not change the carried weight in 0x12 (the item moves to the bag).

### 7.2 Durability

**Basic attack R:** the weapon (slot 6) loses **exactly 1 per landed hit**, in 11 of 11 R kills and both characters. Each loss is pushed in the hit's frame as s2c 0x34/0x00. The value carries across sessions: P57 11997 (D4-L login) → 11995 after K1–K2 (D6B) → 11994 … 11987 over K4–K11 (S3). This is not KO's wear of 2–5 per attack (HDKO `docs/server/AttackValidation.md`, 2369 `ItemWoreOut(ATTACK)`).

**Skill:** P82's weapon stood at 10542 at the S3-D login. K12's push (`Superior Impact`) showed 10539, so it lost 3 at once. No other 0x34 came between, and whether unpushed wear happened before K12 is unknown.

**Other:** an equipped item arrives at its `Duration` (12000). S3-D 384692 shows one 0x34/0x00 on equipment slot 25, a gathering tool's slot (6295 → 6289 in one push; P82 was gathering there).

### 7.3 Regeneration (own s2c 0x08/0x00 HP and 0x08/0x01 MP records)

- **MP while standing:** +25 per tick for P57 (level 57, 36 ticks) and +42 for P82 (level 82, 78 ticks; counted from the first version's records, which lacked two of P82's 0x08/0x01 records, so 79 or 80 is possible, §0), the same in town, field and Death Valley. Both equal KO 2369's standing term `((level × (1 + level / 60.0) + 1) × 0.2) + 3` (25.43 → 25, 42.01 → 42; HDKO `docs/research/2026-08-03-phase1-combat-exp-hp.md` P1.5). Integer division `level / 60` would give 14 and fails.
- **Tick interval:** median 5.10 s (P57) and 5.08 s (P82), range 4.88–5.38 s. That fits a 5 s server timer (2369 `m_bHPIntervalNormal = 5`).
- **HP while standing:** **none.** P57 stood below full HP with no HP record while MP ticks continued, in three windows:
  - S3-L 666 / 766 for about 300 s, frame 1997 → stream end 234734;
  - S2-L 666 / 766 for 37 s after frame 34892;
  - D4-D 666 / 766 for 14 s after frame 5609.
  This matches 2369 (standing: no HP).
- **Sitting:** not in the captures.
- **MP costs:** seen exactly as `Msp`: `Sprint` −2, `Superior Impact` −280, `Chosen` −480, `Healing Spring` −90.
- **Potions:** `Great mana potion` (MAGIC_TYPE3 `FirstDamage` 2000) restored MP to the maximum (1707 → 1964, capped; D4-D 4411). `Great health potion` at full HP was refused 3 times with s2c 0x20 `is_success` 0, `failed_type` 0 (D4-D 4526, 4607, 4633).

### 7.4 Death, town return, spawn protection

- **Death:** no own death in any capture. D6A-V carries 14 `ClinetNativeDeatNotice` (other players' deaths in Death Valley; parameters not readable).
- **0x38:** the only one is reason 2 (S3-L 193109), the 3.0 s town-return re-use window of Phase 2. What separates reasons 2 and 3 is not in the captures.
- **Spawn protection (G-P3-13):** no attack happened while a character was blinking. In the 5 streams where the blink's end (0x09 tag 3, value 4 → 1) shows, it came 14.6–16.0 s after the login; in S3-L it came together with a town return. The first attack came later in all of them, so G-P3-13 stays open.

## 8. Settled offline, or needs session A, B or C (K33)

| K33 item | Settled offline | Open → session step |
|---|---|---|
| Damage dealt (R, skills) | Only lower bounds: R ≥ 20 (P57, P82 on Chicken), `Superior Impact` ≥ 210 (Manki). The record form of a kill (§1.3). The attack-power formula of the Priest line with a club (§7.1, 4 of 4) | Every hit value: **A** `#a2` (R, N1) and `#a3` (skill, N2) on a monster that survives several hits; no existing sample counts toward N1 or N2 |
| Damage taken from monsters | — | **A** `#a4` (N3) |
| Monster stats | Level, max HP, max MP, nation, `box_drop_type` of Chicken, Beast, Manki, Monkster, Tower (§3) | Attack, defence, resistances: **A** `#a4` (hits taken) and the M1/M3 kills |
| Experience | — (0 messages after 12 kills) | **A** `#a5` (K1 kills), with the XP-gain option checked first; no existing sample counts toward K1 |
| Item stat effects | Armour `Ac` → defence, weapon `MaxHpB`/`MaxMpB` → max HP/MP, `DexB` → DEX item bonus, all 1 : 1; attack and max HP formulas (§7.1); weapon durability −1 per R hit (§7.2) | Max MP formula, other weapon kinds' coefficients: **B** `#b4` (fewer repetitions); skill wear and the armour's wear when hit: **A** `#a3`, `#a4`, **B** `#b7` |
| Shop prices | — (one buy and one sell in S2-L, values not readable) | **B** `#b2`, `#b3`, or the peer's UDP read (R3-03) |
| Drop distributions | — (box and loot RPC counts only, §2) | **C** (K2 kills); the box life and loot window: **B** `#b9` |
| Regeneration | MP standing (formula, 2 levels), HP standing = none, tick 5 s (§7.3) | Sitting HP and MP: **A** `#a7`, shortened to the sitting minute and the stand-up |
| 0x38 reasons 2 and 3 | Reason 2 = the 3.0 s town-return re-use window (Phase 2) | **A** `#a6` |
| Buffs (MAGIC_TYPE4) | 0x23 field mapping for 48 skills; end notice 0x11 sub 4 (§5) | The movement effect of the speed buff and the heal: **A** `#a8`, shortened to the speed check |
| Death and revive | — | **A** `#a11` |
| Spawn protection vs attack (G-P3-13) | — | **A** `#a10` |

## 9. Gaps of the existing tools, and hand-offs

**Tool gaps.** None of them was fixed in Task 4: Phase 3 code waited for the Phase 2 acceptance (K132 Q11). **All five are closed by Phase 3 Task 15a** (`ro-pcap convert-combat`, `walk-tcp`, and the `walk-zone` extensions; `docs/tools/ci.md` names their tests). The table is kept as written.

| Id | Gap | Owner |
|---|---|---|
| T4-G1 | No `ro-pcap` combat converter: the kill fixtures of §1.6 (0x03/0x05 monster entry, 0x34, 0x15/0x02, 0x06, 0x19 cast mode 1, 0x14, 0x20, 0x23, 0x11) cannot be produced. The frame manifest of §1.6 is its input | Tasks 16 and 24 (a `convert-combat` subcommand, sanitizing the self-target name and the attacker's ids) |
| T4-G2 | `walk-zone` prints no RPC parameters for `TryToLootBox`, `OpenLootContainer`, `ClientReceiveLoot`, `UpdateInventoryNativeRobItemClinet`, `ChangeGoldClinetSend`, `SendServerShopBuying` / `Selling`, `BankaGoldIslem*`, `Server_SetDisableXPGain`, `ClinetNativeDeatNotice`, nor their frames. So gold, loot, shop prices and the XP option of §1 cannot be read | Peer (R3-03, R3-04) or a walker extension in Task 17 |
| T4-G3 | `walk-zone` does not decode `BP_NPC_Base_C` and `DropBox_C` bunches (both "open names of unknown classes") nor name the archetype of a `Destroyed` close | Peer (R3-05, R3-04: the UDP walk of `session2-game`, Task 4 step 2), then Task 17 |
| T4-G4 | `walk-zone` resolves no class in D6B's fourth session (D6B-D2, 429 opens of an unknown class) | Task 17 |
| T4-G5 | No TCP walker in `ro-pcap`: this document used the prototype's decoder logic locally | Tasks 16 and 24 together with T4-G1 |

**Hand-offs to `docs/phase-3/blockers.md`.** That file is not edited here, because the peer is writing R3-04 and R3-05 in it in the same checkout; the controller copies these lines. The peer's UDP walk of `session2-game` (R3-04, R3-05) had not landed when this was written; once it lands, it supersedes §6's open points.
- **R3-05:** a monster is announced on TCP as an s2c 0x03/0x05 entry with selector 1 and `unit_type` 2. Its short body carries the name, level, `box_drop_type`, `ai_hp_turn`, max HP, HP and clan −1 (§3). The client requests it with c2s 0x03/0x05.
- **R3-05, R3-08:** no killed monster's channel closed with `Destroyed` (§6).
- **R3-06:** *(corrected 2026-12-12)* the R hit resolves from the c2s 0x06 (registry 1, u64 actor; 11 bytes), which precedes all 11 R kills; in 7 of them the 0x34 comes one round trip after it and before the c2s 0x18/0x01 (§1.3). No c2s UDP RPC carries an attack. c2s 0x06 and c2s 0x19 cast mode 1 (40 bytes, targeted) are uncatalogued layouts.
- **R3-06, G-P3-09:** the 0x15/0x02 and 0x06 field values of §1.3. G-P3-11: every c2s 0x18/0x0N is echoed by s2c 0x18/0x0N with the own actor id; the counts are in §2.
- **R3-07:** 0x23 `kind` = `BuffType`, `speed` = `Speed`, `duration` = remaining ms; the `stun` byte is always 1; buff end = 0x11 sub 4 (§5).
- **R3-09:** no experience message after 12 kills; `Server_SetDisableXPGain` is sent at the login of 13 of the 15 sessions (§1.5).
- **R3-10:** regenerated MP reaches the owner as s2c 0x08/0x01 every ~5 s; standing HP does not regenerate (§7.3).

## 10. Consequences for Task 5 (capture plan)

- **M1 must survive several hits.** P57's attack 511 kills a Chicken (20 HP) in one hit, and a one-hit kill shows only the HP the target had. M1 needs a maximum HP of many hits, near P57's level (57), not Chicken or Manki. The Beast (level 38, 2226 HP) is the only such monster in the existing captures; M1's own level and HP come from its 0x03/0x05 entry in the session.
- **N1, N2, N3 and K1 count 0 existing samples:** the 12 kills are censored for damage and carry no experience.
- **Check the XP-gain option on screen before `#a5`** (the client sends `Server_SetDisableXPGain` at the login of 13 of the 15 sessions, with `nValue` false in all 13; what the value means is not established, §1.5).
- **`#a7` can drop the 60 s of standing** (MP standing and "no HP standing" are settled). Keep the sitting minute and the stand-up.
- **`#a8`:** the 0x23 fields are settled; keep the speed effect and the heal.
- **Session B `#b4`:** the armour, HP and attack formulas are settled for the club. One equip and unequip per item suffices; keep it for the max MP formula and any non-club weapon.
- **Two Priest-line characters appear** (P57, P82; both `EPlayerClass` 112). The plan's observation character (Q4) is the user's Priest; Task 5 should name which one. P57 is the one of every 2026-12-10 Lunaskar session.

## Appendix: buffs table (every s2c 0x23 skill id seen)

| Skill id | Name (client MAGIC table) | MAGIC_TYPE4 BuffType / Speed / Duration s | 0x23 frames | Captures | First frame | Kind = BuffType, speed = Speed, duration ≤ Duration × 1000 | Frames with duration = Duration × 1000 |
|---|---|---|---|---|---|---|---|
| 30028173 | Basic Defense Scroll | 14 / 100 / 1800 | 11 | D4-L, D6A, D6B, S2 | D4-L 4922 | yes | 0 |
| 30028174 | Basic Attack Scroll | 13 / 100 / 1800 | 11 | D4-L, D6A, D6B, S2 | D4-L 4922 | yes | 0 |
| 30028182 | Heroism Scroll | 7 / 100 / 3600 | 11 | D6A, D6B, S2 | D6A 17555 | yes | 0 |
| 30028183 | 325 DEF | 2 / 100 / 3600 | 2 | D6B | D6B 64580 | yes | 0 |
| 30028184 | 2750 Max HP Increase | 1 / 100 / 3600 | 4 | D6A, D6B | D6A 16382 | yes | 0 |
| 30028186 | 300 DEF | 2 / 100 / 3600 | 23 | D4-L, D6A, D6B, S2, S3 | D4-L 4922 | yes | 1 |
| 30028187 | 2500 Max HP Increase | 1 / 100 / 3600 | 23 | D4-L, D6A, D6B, S2, S3 | D4-L 4922 | yes | 1 |
| 30028189 | Attack Scroll | 4 / 100 / 3600 | 12 | D6A, D6B, S2 | D6A 17663 | yes | 0 |
| 30028190 | 1500 HP | 1 / 100 / 3600 | 4 | D6A, D6B | D6A 18072 | yes | 0 |
| 30028257 | 250 DEF | 2 / 100 / 3600 | 4 | D6A, D6B | D6A 16382 | yes | 0 |
| 30028284 | Dash Scroll | 6 / 150 / 3600 | 20 | D4-L, D6A, D6B, S2, S3 | D4-L 4922 | yes | 1 |
| 30028480 | Eternal Heritage | 4 / 100 / 1800 | 1 | D6B | D6B 64769 | yes | 0 |
| 30028484 | Attack Scroll Plus | 4 / 100 / 3600 | 2 | D6A | D6A 17555 | yes | 0 |
| 30028746 | Random Defense Skill | 237 / 100 / 600 | 1 | D6B | D6B 47214 | yes | 1 |
| 30029200 | Stuffed Eggplant | 209 / 100 / 600 | 1 | S1 | S1 2025 | yes | 1 |
| 30029205 | Attack Potion | 33 / 100 / 600 | 1 | D6A | D6A 17555 | yes | 0 |
| 30029212 | Magic Attack Potion | 244 / 100 / 600 | 1 | S2 | S2 1784 | yes | 0 |
| 30029257 | Cod | 8 / 100 / 600 | 3 | D6A, D6B | D6A 21011 | yes | 0 |
| 30029259 | Bluefin Tuna | 7 / 100 / 600 | 5 | D6B, S2 | D6B 64236 | yes | 0 |
| 30029260 | Carp | 165 / 100 / 600 | 6 | D6A, D6B, S2 | D6A 17555 | yes | 0 |
| 30029261 | Skipjack | 214 / 100 / 600 | 5 | D6A, D6B | D6A 17555 | yes | 0 |
| 30029264 | Clown Fish | 16 / 100 / 600 | 1 | D6A | D6A 19783 | yes | 0 |
| 30029285 | Zucchini with Sauce | 206 / 100 / 1200 | 1 | S3 | S3 302400 | yes | 0 |
| 30029288 | Herring | 6 / 150 / 600 | 2 | D6A | D6A 16382 | yes | 0 |
| 30029294 | Baked Lobster | 55 / 100 / 1200 | 2 | D6A | D6A 17663 | yes | 0 |
| 30029300 | Grilled Perch with Potatoes | 223 / 100 / 600 | 1 | S2 | S2 1784 | yes | 0 |
| 30030910 | Delicious Mushroom Soup | 203 / 100 / 3600 | 1 | D6A | D6A 17069 | yes | 0 |
| 30150349 | Sprint | 6 / 150 / 10 | 11 | D6B, S1, S2, S3 | D6B 57183 | yes | 11 |
| 30156107 | Aarvad's Myth | 4 / 100 / 240 | 1 | D6A | D6A 16029 | yes | 1 |
| 30156120 | Sprint | 6 / 150 / 10 | 45 | D4-D, D6A, D6B, S1, S2, S3 | D4-D 4090 | yes | 45 |
| 30156586 | Strength of the Beast | 7 / 100 / 700 | 1 | D6A | D6A 16188 | yes | 1 |
| 30156993 | Chosen | 1 / 100 / 900 | 2 | D6A, D6B | D6A 31960 | yes | 2 |
| 30157009 | Immortality | 1 / 100 / 900 | 1 | D6A | D6A 16029 | yes | 1 |
| 30157054 | High Protection | 2 / 100 / 900 | 1 | D6A | D6A 15823 | yes | 1 |
| 30160161 | Adrenaline | 4 / 100 / 300 | 1 | D6A | D6A 19515 | yes | 1 |
| 30160181 | Dash | 6 / 150 / 600 | 2 | D4-L, S2 | D4-L 8044 | yes | 2 |
| 30161002 | Rush I | 6 / 175 / 12 | 21 | D6A, D6B, S1, S2, S3 | D6A 15137 | yes | 21 |
| 30161076 | Rush II | 6 / 200 / 12 | 16 | D4-L, D6A, S2 | D4-L 8232 | yes | 16 |
| 30161107 | Rush II | 6 / 200 / 12 | 12 | D6A, D6B, S3 | D6A 19435 | yes | 12 |
| 30161373 | Elemental Shield | 8 / 100 / 35 | 1 | D6A | D6A 19309 | yes | 1 |
| 30162281 | Sprint | 6 / 150 / 10 | 2 | S2 | S2 3816 | yes | 2 |
| 30319753 | Sprint | 6 / 150 / 10 | 3 | D6B, S3 | D6B 63328 | yes | 3 |
| 30321912 | Sprint | 6 / 150 / 10 | 8 | S1, S3 | S1 2609 | yes | 8 |
| 30323821 | Sprint | 6 / 150 / 10 | 3 | D6B, S1 | D6B 47319 | yes | 3 |
| 30325853 | Sprint | 6 / 150 / 10 | 2 | S3 | S3 266423 | yes | 2 |
| 30326387 | Rush II | 6 / 200 / 12 | 14 | D6B, S2, S3 | D6B 42383 | yes | 14 |
| 30326666 | Rush I | 6 / 175 / 12 | 12 | D6B | D6B 40175 | yes | 12 |
| 30326740 | Rush II | 6 / 200 / 12 | 2 | D6B | D6B 58458 | yes | 2 |

317 frames and 48 skill ids in all. The `stun` byte is 1 in every frame.
