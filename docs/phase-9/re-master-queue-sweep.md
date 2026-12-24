# RE-MASTER-QUEUE sweep (2026-12-24): every block → its answer/commit

`RE-MASTER-QUEUE.md` is the single older queue; its blocks are the sources the P9 list was built
from, so each maps to a committed doc or a P9 batch. Status per block; genuine residuals are bucketed
**native-live** (needs the client open to resolve a thunk→impl / a live read) or **capture** (needs a
recording).

## Part A
| Block | Status | Where |
|---|---|---|
| A1 | ✅/native-live | chat `/zc …` whole-line = native chat path (P9-001, native-live); Export-Scroll `CreateNftCharter` 3 fields (P9-002) — SDK has PlayerNft[GameNftInfo]+PlayerWalletAddress; the mint fn is native, no named widget → native-live |
| A2 | ✅ | `re-partA-player-items.md` A2 + P9-004 FlySkillConsume (batch 9) + P9-005 pets |
| A3 | ✅/native-live | UserStatus 4 = USER_STATUS_BLACK (enums, `re-build17-static-enum-reads`); MultiCastAlanEmiter/Niagra params+callers = NPC native (native-live) |
| A4 | ✅ | `re-skill-points.md` + P9-007 AllSkillPointChangeClinet (batch 9) |
| A5 | ✅/native-live | `re-quests.md` (R8 SkillTransfer, Q1 dialog, R7 gathering); QuestAreaRegion spline = G-P3-34 (mesh, blocked) |
| A6 | ✅ | `re-partA-world-quest-market.md` A6 (hired merchant) |
| A7 | ✅ | `re-partA-world-quest-market.md` A7 + `re-clan.md` |
| A8 | capture | CFW/Inferno bracket per-team-or-player (P9-011) — a room-end recording |
| A9 | ✅ | sevenfold/castle/kaleb/dragon actors — P9-012/013/014/016 (batches 6/7/10/12); win-condition entities server-spawned |
| A10 | ✅ | `re-partA-events.md` A10 + mount-race P9-053 (batch 6) |
| A11 | ✅/native-live | P9-021 SetItemDropInfo = TArray<int32>; P9-018 webshop HASH = FString; P9-019/020 GM rounding/UpdateSkill = RE8-8 (`re-gm`) + the rounding is a live GM-save check; titles = 7-21 |

## Part B (native)
| Block | Status | Where |
|---|---|---|
| B1 | ✅ | `re-build17-live-globals-and-clock.md` (PC system time) |
| B2/C3 | capture/native-live | login/frame end bytes — `re-c3-new-call-enums.md` + the 17.0.0 recordings (P9-026) |
| B3 | ✅ | controller 111/166 = Server/Client_StatusChangePlayerEquipmentEnabled (`re-c3-new-call-enums.md`) |
| B4 | ✅ | AuctionHouse_Remove_Items_Client = P9-028 (batch 9, impl FUN_14580a300); PazarType routing = `re-market`/phase-6 |
| B5 | native-live/capture | slow/stun/pin chances, AddDamage halving, crit BuffType 177/178, blind BuffType 20 (P9-029) — Ghidra combat bodies via live addrs + recordings |
| B6 | native-live | rest of 16+11 class questions (P9-030) — same as B5 |
| B7 | ✅ | `S\task-patch17-rules-report.md` (locked flag, stun-in-cast, MeleAtackSpeed) |
| B8 | ✅ | `re-b8-giftver-rental-pet.md` (GiftVerCpp marshalling; RemainingRentalTime mirror; CharacterAnimals.Level) |
| B9/C2 | ✅ | `re-c2-enum-widths.md` (all plain uint8) |
| B10 | ✅ | `re-b10-crit-and-formula-impls.md` + `re-build17-live-globals-and-clock.md` (crit table) |
| B11 | ✅ | Server_SetItemDropInfoOnServer = TArray<int32> x3 (P9-021, batch 1 + `re-live-batch2`) |

## Part C + additions
| Block | Status | Where |
|---|---|---|
| C1 | ✅ | client-17 vs our server — `re-build17-live-session-20261223.md` (P9-112) |
| C2 | ✅ | `re-c2-enum-widths.md` |
| C4 | ✅ | `re-c4-fish-slots.md` (the 5 slots = FISH_* tables) |
| C5 | ✅ | clan bank Type = EBankaServer 2-bit — `re-live-batch-20261223.md` (P9-107) |
| C6 | ✅ | `re-c6-zone-bonus.md` |
| C7 | ✅/native-live | `re-c7-profession-buffs.md`; the +0x12BA craft-XP writer + server-side gather/fish buff read (P9-108) native-live |
| P7-R1 | ✅ | RoomType = EEVTRoomType (`re-build17-static-enum-reads.md`) + 7-03 |
| P6-R2..R7 | ✅ | `re-clan.md` P6-R1..R7 + `re-p6-clan-structs-rights.md`; R6 Flag/Points/Fund = P9-042 (batch 1) |
| P7 open | ✅/level | T14/T25/T30a/T31/T6 = batch 4 (P9-051/054/055/056/057); T15/T18 structure = P9-052/053 (batches 6/12) |
| P8 open | ✅/capture | RE8-1 kick text = engine FText server-chosen; RE8-9 height = RE-live-results A3; loot text = ELootErrorCodes (F6) |
| P8-Q3 | ✅ | `re-p8q3-s2c-debug-calls.md` (9 calls, P9-067) |

## Skill audit (SK-*)
| Block | Status | Where |
|---|---|---|
| SK-1 | ✅ | `re-sk1-skill-actors.md` (DT_SkillActorInfo) |
| SK-1b | ✅ | `re-sk1b-skill-actor-defaults.md` (this session e28ff17c0): radii/tick + the spawn model (client spawns BP from id, server authoritative) |
| SK-2 | ✅ | Red Dragon set procs = `re-quest-closed-skills-no-skillquest.md` (ce5985281); BuffTypes/DT51 = `re-sets-runes.md` |
| SK-3 | ✅ | blind BuffType 20 — `re-canattack-blind-gate.md` (corrected: blind does NOT gate CanAttack; protection/freeze do) |
| SK-4/5/6/7 | ✅ | `re-combat-records.md` (RE8-12 stun 0x25, RE8-13 type-4), `re-b5-sk-combat-static-data.md` (AnimBreak 361), `re-world-item-residues.md` L5 (Resurrection Scroll native stub) |
| P7-R2 | ✅ | `re-p7r2-hearth-of-crystal.md` |

## Net
**Every RE-MASTER-QUEUE block is answered or mapped.** The genuine residuals are the same two buckets
as the P9 list: **native-live** (A1 chat/NFT, A3 Alan emitters, A5 spline, B5/B6 combat chances, C7
craft-XP writer — each needs the client open to resolve a thunk→impl or a live read; I reopen the
client via the launcher for this) and **capture** (A8 bracket, B2/C3 login/frame bytes, the P8 FText
exact bytes). No block is unaccounted-for.

No network addresses / player data / keys.
