# Dorion NPC init values (`InitNpcClinet`) — seed rows in `content.npc_stat`, no table `content.npc_init_seed` (K35, K62, K106, Phase 1 Task 22)

**Sections 1 to 6 are the approved Dorion seeds (K106). Section 7 holds the seeds of every other level (K187).**

Approved 2026-12-09 (K106; the Q-numbers of this document are the design's own: its Q4 is K106 Q3, its Q5 and Q6 are K106 Q4): the values are seeded into `content.npc_stat` (Q4-A), `BoxDropType` is the new column `npc_stat.box_drop_type` (Q5-A), the HP of the 27 NPCs whose open was not captured is **10000, guessed** (user value, K106). The Phase 1 plan proposed a new table `content.npc_init_seed (npc_id, npc_type, box_drop_type, selling_group, level, …, source, status)`. The approved 14f design already has the home for exactly these values: `content.npc_stat` (server-owned, SDK `NpcTable`, one row per NPC, K62) with the per-value status table `content.npc_stat_value_status` (value status + evidence, R-PROTO-10). Its design names this seed as its first candidate ("31 Dorion NPCs (InitNpcClinet: name, npc_type, selling_group, level 70)", `npc_stat.md` Rows). A second table would copy NPC properties, which K62 forbids.

| Field | Value |
|---|---|
| Kind | server_owned seed into the existing `content.npc_stat` and `content.npc_stat_value_status` |
| Task group | 14j (Dorion seed, Phase 1 Task 22; consumed by Task 35 through `NpcTable::init_seed(npc_id)`) |
| Table status | observed (every seeded value; except the values in 2a) |
| Approval | approved 2026-12-09 (K106), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none: 31 `npc_stat` rows and their value-status rows are written by the migration `0014_dorion_seed.sql` (Task 20 holds 0013) |
| Rows | 47 distinct `InitNpcClinet` replies (one per placed `NPC_C`; 85 decoded occurrences include 38 resends) → 31 NPC ids → 31 `npc_stat` rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Reference capture | `zone-20261204-141121-multi_00001_20261204141122.pcap`, `MMOPlayerController_C.InitNpcClinet` (ch 3), frames 1917–1983, chSeq 855–946, as decoded by the prototype walker (`data/pcap-rpc-sequence.jsonl`; 0 parameter bits left in every call) | per NPC actor: `NpcName`, `NpcType` (u8), `SellingGrup`, `NpcLevel`, `NpcTitle` (i32), `BoxDropType` (u8). A parameter whose send bit is 0 was not written = its zero value (empty/0) | observed |
| Reference capture | `NPC_C` channel opens ch 121/145/148/310/311/338/341 (`data/pcap-actor-opens-walk.jsonl`) | `SpawnSSid` (npc id), `hp`, `MaxHp` of 7 actors (ids 7111, 7112, 7114, 8029) | observed |
| Reference capture | TCP 0x03 sub 0x05 actor entries 259, 263, 264, 274, 275, 296, 297 (= the `IRep` of those 7 actors; `data/tcp-world-actors.json`) | `maxHp`/`hp` 100000, `maxMana`/`mana` 2000 | observed |
| MonsterInfoDb | `content.npc_template` (`monster-info.jsonl`) | the NPC id of each `NpcName`: 31/31 names equal exactly one `npc_template.name`, except "[Storage Keeper] Gordo" = 8029 and 9029 (resolved to 8029 by the captured `SpawnSSid` and the 7 Dorion POIs of 8029) | verified |
| SDK struct | `NpcTable : TableRowBase` (`m_strName`, `m_tNpcType`, `m_byTitle`, `m_iSellingGroup`, `m_sLevel`, `m_iMaxHP`, `m_sMaxMP`) | target columns (already in `content.npc_stat`) | verified |
| Catalog | `catalog/udp/rpcs/mmo_player_controller_c.toml` `InitNpcClinet` (G-P1-04: `NpcType`, `BoxDropType` plain u8) | parameter types and the NpcTable member each comes from | verified |

### 1b. Inspiration (HDKO, K40)

none.

## 2. Seeded values

Values identical for every actor of the same id (checked: 47 calls, no conflict). Columns of `content.npc_stat`: `name`, `npc_type`, `selling_group`, `level`, `title`, `box_drop_type`, `maximum_health`, `maximum_mana`. A `-` in the HP column = not captured: 10000, guessed (2a). Capture reference = frame/chSeq of each `InitNpcClinet` reply (also written into `npc_stat_value_status.value_basis`).

| npc_id | name | npc_type | selling_group | level | title | box_drop_type | maximum_health (open ch) | actors in L_Dorion | capture frame/chSeq |
|---|---|---|---|---|---|---|---|---|---|
| 7101 | [Guard Captain] Roland | 0 | 0 | 70 | 0 | 0 | - | RolandGuardCaptain | 1982/927 |
| 7102 | [Champion] Sir Aric Downblade | 0 | 0 | 70 | 0 | 0 | - | SirAricDownbladeChampion | 1983/931 |
| 7103 | [Sentinel] Argus | 0 | 0 | 70 | 0 | 0 | - | ArgusSentinel | 1918/875 |
| 7104 | Thoren The Blacksmith | 0 | 0 | 70 | 0 | 0 | - | ThorenTheBlacksmith | 1983/942 |
| 7105 | [Scout] Garrick | 0 | 0 | 70 | 0 | 0 | - | GarrickScout | 1918/885 |
| 7106 | [Quest] Gruff | 0 | 0 | 70 | 0 | 0 | - | GruffQuest | 1919/909 |
| 7107 | [Quest] Leon | 0 | 0 | 70 | 0 | 0 | - | LeonQuest | 1982/913 |
| 7108 | Akasha the Peacemaker | 0 | 0 | 70 | 0 | 0 | - | AkashathePeacemaker | 1917/861 |
| 7109 | [Weapon Merchant] Adrian | 22 | 201 | 70 | 0 | 0 | - | MarcusArmorMerchant, MarcusArmorMerchant2 | 1982/915, 1982/917 |
| 7110 | [Armor Merchant] Marcus | 22 | 202 | 70 | 0 | 0 | - | AdrianWeaponMerchant, AdrianWeaponMerchant2 | 1917/855, 1917/857 |
| 7111 | [Potion Merchant] Althea | 21 | 253 | 70 | 0 | 0 | 100000 (148, 341) | AltheaPotionMerchant, AltheaPotionMerchant3, AltheaPotionMerchant4, AltheaPotionMerchant5, AltheaPotionMerchant6 | 1917/863, 1917/867, 1917/869, 1917/871, 1918/873 |
| 7112 | [Supply Merchant] Sylas | 22 | 255 | 70 | 0 | 0 | 100000 (121, 311) | SylasSupplyMerchant, SylasSupplyMerchant2, SylasSupplyMerchant3, SylasSupplyMerchant4, SylasSupplyMerchant5 | 1983/933, 1983/935, 1983/936, 1983/938, 1983/940 |
| 7113 | [Quest] Haldun | 0 | 0 | 70 | 0 | 0 | - | HaldunQuest | 1982/911 |
| 7114 | [Quest] Agatha | 0 | 0 | 70 | 0 | 0 | 100000 (338) | AgathaQuest | 1917/859 |
| 7201 | [Guard Captain] Grak | 0 | 0 | 70 | 0 | 0 | - | GrakGuardCaptain | 1919/901 |
| 7202 | [Champion] Chief Karg Bloodthirst | 0 | 0 | 70 | 0 | 0 | - | ChiefKargBloodthirstChampion | 1918/877 |
| 7203 | [Sentinel] Drakka | 0 | 0 | 70 | 0 | 0 | - | DrakkaSentinel | 1918/881 |
| 7204 | Throk the Miner | 0 | 0 | 70 | 0 | 0 | - | ThroktheMiner | 1983/944 |
| 7205 | [Scout] Gromm | 0 | 0 | 70 | 0 | 0 | - | GrommScout | 1919/905 |
| 7206 | [Quest] Urgoth | 0 | 0 | 70 | 0 | 0 | - | UrgothQuest | 1983/946 |
| 7207 | [Quest] Durok | 0 | 0 | 70 | 0 | 0 | - | DurokQuest | 1918/883 |
| 7208 | [Weapon Merchant] Groth | 22 | 201 | 70 | 0 | 0 | - | GrothWeaponMerchant | 1919/907 |
| 7209 | [Armor Merchant] Draga | 22 | 202 | 70 | 0 | 0 | - | DragaArmorMerchant | 1918/879 |
| 7210 | [Potion Merchant] Grishka | 21 | 253 | 70 | 0 | 0 | - | GrishkaPotionMerchant | 1919/903 |
| 7211 | [Supply Merchant] Ruknar | 22 | 255 | 70 | 0 | 0 | - | RuknarSupplyMerchant | 1982/929 |
| 8003 | [Scroll Merchant] Shael | 22 | 254 | 70 | 0 | 0 | - | AltheaPotionMerchant2 | 1917/865 |
| 8029 | [Storage Keeper] Gordo | 31 | 201 | 70 | 0 | 0 | 100000 (145, 310) | GildedStorageKeeper, GildedStorageKeeper2 … GildedStorageKeeper7 (7) | 1918/887, 1918/889, 1918/891, 1918/893, 1918/895, 1919/897, 1919/899 |
| 8047 | [Bank] Shiva | 31 | 201 | 70 | 0 | 0 | - | NPC17 | 1982/919 |
| 8132 | [Item Holder] Jaden | 16 | 255 | 70 | 0 | 0 | - | NPC49 | 1982/921 |
| 80109 | [Master] Rise | 0 | 0 | 70 | 0 | 0 | - | RISEMASTER | 1982/923 |
| 80123 | Fortune Teller | 0 | 0 | 70 | 0 | 0 | - | RISEMASTER2 | 1982/925 |

- `name` equals `npc_template.name` in 31/31 rows (the official server sends the MonsterInfoDb name).
- `maximum_mana` 2000 is observed (TCP 0x03) for the same four ids as `maximum_health`; it is not seeded for the other 27 ids (not needed by the `NPC_C` open). The loader reads it with the seed (`NpcInitSeed::maximum_mana`, a filled value needs its status row) for the NPC's s2c 0x03/0x05 entry (Task 38a), which sends 0 while it is NULL (guessed).
- The actor name does not tell the NPC (`AdrianWeaponMerchant` is Marcus 7110, `MarcusArmorMerchant` is Adrian 7109, `AltheaPotionMerchant2` is Shael 8003, `RISEMASTER2` is the Fortune Teller 80123): the link actor → NPC is `map_replicated_actor.npc_id`.
- Every other `npc_stat` column stays NULL (K33: observed later).

### 2a. Guessed values

| Value | Rows | Why guessed | Q |
|---|---|---|---|
| `maximum_health` = 10000 for the 27 ids whose `NPC_C` open was not captured | 27 | user value (K106); Task 35 sends hp/MaxHp in every `NPC_C` open (K91 item 7 and K106 open all 47); the 4 captured ids have 100000 | `docs/phase-1/guessed-values.md` |

### 2b. Capture values not stored

| Value | Reason |
|---|---|
| `IRep` (259…297), `Owner`/`Controller` (AIController NetGUID), `Instigator` | per-session runtime ids the server assigns, not content (Task 35) |
| `hp` (current) | runtime state; a town NPC opens with hp = maximum_health (Task 35 rule) |
| TCP 0x03 `nation` 0, `unitType` 1 | not content: the NPC's s2c 0x03/0x05 entry (Task 38a) writes `unitType` UnitNPC and the nation of the catalog fact `tcp.actor.npc_nation` (guessed beyond the captured NPCs, `docs/phase-1/guessed-values.md`) |

## 3. Keys, constraints, indexes

Unchanged `npc_stat` / `npc_stat_value_status` keys. One column is added by the migration: `content.npc_stat.box_drop_type smallint NULL` (comment `Rise: m_BoxDropType`, the column-comment convention; the source, `MMO_Native_Player.m_BoxDropType`, NPC_C RepLayout handle 54 and the `InitNpcClinet` parameter `BoxDropType`, is in the mapping note), mapping `docs/data/mapping/npc_stat.toml` and `npc_stat.md` updated.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Seed into `content.npc_stat`, no new table (K106) | K62: one NPC definition, never a copy of NPC properties; the 14f design already holds these columns and a per-value status (R-PROTO-10) | K62; `npc_stat.md` |
| 2 | A parameter not written on the wire is stored as its zero value, status observed | UE RPC parameters carry a send bit; 0 = the value equals the default (0 / empty); the walker leaves 0 bits | capture; G-P1-04 |
| 3 | One value per NPC id, not per actor | all actors of one id received identical values (47 calls) | capture |
| 4 | Evidence per value in `npc_stat_value_status.value_basis` (capture name, frame, chSeq; `recorded_at` = 2026-12-09 00:00 UTC, the day the values were recorded) | R-PROTO-10; no capture bytes copied (R-PROTO-9) | rules |
| 5 | Seed in the migration, operator edits afterwards | `npc_stat` is server-owned; the import never touches it | `_format.md` §1 |

## 5. Answered questions (K106, 2026-12-09; Q4 = K106 Q3, Q5 and Q6 = K106 Q4)

| # | Question | Answer |
|---|---|---|
| Q4 | Where do the `InitNpcClinet` values live? | the existing `content.npc_stat` + `content.npc_stat_value_status` (K62) |
| Q5 | Where does `BoxDropType` live? | new nullable column `npc_stat.box_drop_type` (observed 0) |
| Q6 | hp/MaxHp of the 27 NPC ids whose open was not captured | 10000, guessed (guessed-values row); all 47 Dorion NPCs are opened |

## 6. Verification (group_14j.rs, db, real snapshot)

- **Migration applies:** 31 `npc_stat` rows; every filled value has a `npc_stat_value_status` row with non-empty `value_basis` (a capture reference) — "every seed row has a source".
- **Ids:** every seeded `npc_id` is in `content.npc_template`; every `NPC_C` row of `map_replicated_actor` in L_Dorion has a seeded `npc_stat` row (47 → 31; `group_14j.rs`).
- **Sample rows** (`crates/ro-content/tests/load.rs`): 7111 (21, 253, 70, 100000 observed), 8029 (31, 201; 9029 not seeded), 7101 (0, 0, 70, 10000 guessed) equal the capture values hard-coded with their frame numbers.
- **Statuses:** `observed` everywhere (194 values) except the 27 `maximum_health` values (10000, `guessed`).
- **Vacuum guard:** counts of checked rows > 0.

## 7. The other levels (Phase 4 Task 24, content migration 0039)

Approved 2026-12-20 (K187), recorded in `_approvals.md`: the tables 7b, 7c, 7d and 7g as proposed, guessed values
included, and the completion for every level by the same rules (7e, 7f).

**Why.** The client shows a placed NPC only after the server answered its actor list request (s2c 0x03/0x05). The
server writes that entry from the seed, so an NPC without a seed is never shown. Only the Dorion NPCs had a seed.

| Level (zone) | Placed `NPC_C` | NPC ids | Seeded before (actors) | New rows | Observed values | Guessed values |
|---|---|---|---|---|---|---|
| L_LunaskarKingdom (2000) | 38 | 28 | 5 (8047) | 27 | 182 | 34 (HP and MP of 17 ids) |
| L_IsleOfConquest_Revize (6000) | 8 | 8 | 1 (8047) | 5 (8048 and 8049 are in the Lunaskar rows) | 32 | 8 (HP and MP of 4 ids) |
| L_ProteanKingdom (1000) | 40 | 30 | 4 (8029) | 29 | 0 | 232 (all) |
| L_HaddarLighlands (not served) | 8 | 8 | 1 (8047) | 5 (8048 and 8049 are in the Lunaskar rows) | 34 | 6 (HP and MP of 3 ids) |
| the other 24 levels (not served) | 253 | 74 | | 6 | 0 | 48 (all) |
| L_Dorion (7000) | 47 | 31 | 47 | 0; HP and MP of 5 rows replaced | 10 | - |
| Sum | 394 | 103 | | 72 | 258 | 328 |

### 7a. Sources

| Source | What it gives | Status |
|---|---|---|
| `phase3-official-20261212-173003`, first Lunaskar session, 38 `InitNpcClinet` replies, frames 5064-5066 | name, type, shop list, level, title, box drop type of all 38 Lunaskar actors. All 11 captured Lunaskar sessions (2026-12-06, 12-10, 12-12) give the same values, without one conflict (one of them has 37 replies, without Argas) | observed |
| `full-proxy-20261206-190608`, Death Valley session, 8 replies, frame 15186 | the same for all 8 Death Valley actors | observed |
| `phase3-official-20261212-173003`, two Haddar Lighlands sessions, 8 replies each, from frame 29726 | the same for all 8 Haddar Lighlands actors | observed |
| `NPC_C` opens in nine captures (the actor's `SpawnSSid`, `hp`, `MaxHp`) | HP of 10 Lunaskar ids, 60502, 8321, 80108, and the Dorion ids 7108, 7109, 7110, 8003 and 8047. `SpawnSSid` equals `map_replicated_actor.npc_id` on every open | observed |
| TCP 0x03/0x05 entries of the same actors (joined by `IRep`) | maximum MP: 2000 in every captured entry | observed |
| `content.npc_template` and the captured counterparts | the Protean rows and 7f: no official session was there | guessed |

The replies and opens are listed by `ro-pcap walk-zone --town-npcs --capture <file>`.

Rules of the guessed values:

- **Name** (Protean, 7f): `npc_template.name`. It equals the captured name in 65 of the 68 captured ids; the server sends
  `Zaos` for 81008 (template `[Quest] Zaos`), `[Quest] Gurak` for 81023 (template `Gurak`) and one space in the name of
  9031 (template two).
- **Type and shop list** (Protean, 7f): by the trade in the name, as every captured NPC: weapon 22/201, armor 22/202,
  supply 22/255, potion 21/253, no trade (quest NPCs, 62021) 0/0. The type equals the template's `sitem` in every row. 8030 and 8031 have the
  same names as the captured 9030 and 9031.
- **Level 70, title 0, box drop type 0**: every captured town NPC.
- **maximum_health** without a captured open: 100000, the value of 20 of the 22 captured town NPC ids; 50000000 for the
  potion and supply merchants of the kingdoms (8030, 8031, 9030, 9031), the value of the other two, 8049 and 8048.
- **maximum_mana** without a captured entry: 2000, the value of every captured one.

The other 22 Dorion ids without a captured open keep the guessed 10000 of K106 (the user's decision, K187), although all
9 Dorion ids captured so far have 100000.

### 7b. L_LunaskarKingdom

`(g)` = guessed. Evidence: actor and frame of the reply (number of sessions); actor and frame of the open.

| npc_id | name | npc_type | selling_group | level | title | box_drop_type | maximum_health | maximum_mana | evidence |
|---|---|---|---|---|---|---|---|---|---|
| 8045 | [Weapon Merchant] Bargo | 22 | 201 | 70 | 0 | 0 | 100000 | 2000 | LuferWeapon 5065 (11 sessions); LuferWeapon 4958 |
| 8046 | [Armor Merchant] Margus | 22 | 202 | 70 | 0 | 0 | 100000 | 2000 | LuferArmor 5065 (11 sessions); LuferArmor 4958 |
| 8048 | [Supply Merchant] Mortagar | 22 | 255 | 70 | 0 | 0 | 50000000 | 2000 | AsgaSundriest 5064 (14 sessions); DodoSundriest 6598 |
| 8049 | [Potion Merchant] Shera | 21 | 253 | 70 | 0 | 0 | 50000000 | 2000 | AsgaPotion 5064 (14 sessions); LuferPotion 4953 |
| 81001 | [Quest] Dura | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Dura 5064 (11 sessions) |
| 81002 | [Quest] Garag | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Garag 5064 (11 sessions) |
| 81003 | [Quest] Razguhl | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Razguhl 5066 (11 sessions) |
| 81004 | [Quest] Zurock | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Zurock 5066 (11 sessions); Zurock 4957 |
| 81005 | [Quest] Nix | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Nix 5066 (11 sessions); Nix 1957 of proxy-20261210-220526 |
| 81006 | [Quest] Neoka | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Neoka 5066 (11 sessions); Neoka 1963 of proxy-20261210-220526 |
| 81007 | [Quest] Theron | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Theron 5066 (11 sessions) |
| 81008 | Zaos | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Zaos 5066 (11 sessions) |
| 81009 | [Quest] Ryug | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Ryug 5066 (11 sessions) |
| 81010 | [Quest] Khal | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Khal 5065 (11 sessions) |
| 81011 | [Quest] Vartan | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Vartan 5066 (11 sessions) |
| 81012 | [Quest] Makhul | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Makhul 5065 (11 sessions) |
| 81013 | [Quest] Nakhaz | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Nakhaz 5065 (11 sessions) |
| 81014 | [Quest] Chaka | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Chaka 5064 (11 sessions) |
| 81015 | [Quest] Atah | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Atah 5064 (11 sessions); Atah 20213 |
| 81016 | [Quest] Ulreg | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Ulreg 5066 (11 sessions); Ulreg 21038 |
| 81017 | [Quest] Grasha | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Grasha 5064 (11 sessions); Grasha 48135 |
| 81018 | [Quest] Nambra | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Nambra 5065 (11 sessions) |
| 81019 | [Quest] Uzara | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Uzara 5066 (11 sessions) |
| 81020 | [Quest] Ramas | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Ramas 5066 (11 sessions) |
| 81021 | [Quest] Argas | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Argas 5064 (10 sessions) |
| 81023 | [Quest] Gurak | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Gurak 5065 (11 sessions) |
| 81024 | [Quest] Nugbu | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Nugbu 5066 (11 sessions) |

### 7c. L_IsleOfConquest_Revize

| npc_id | name | npc_type | selling_group | level | title | box_drop_type | maximum_health | maximum_mana | evidence |
|---|---|---|---|---|---|---|---|---|---|
| 9029 | [Storage Keeper] Gordo | 31 | 201 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | ProteanBanka2 15186 (1 session) |
| 9030 | [Supply Merchant] Tarron | 22 | 255 | 70 | 0 | 0 | 50000000 (g) | 2000 (g) | ProteanSundriest2 15186 (1 session) |
| 9031 | [Potion Merchant] Sybel | 21 | 253 | 70 | 0 | 0 | 50000000 (g) | 2000 (g) | ProteanPotion2 15186 (1 session) |
| 60501 | [Quest] Dua | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | QuestDua2 15186 (1 session) |
| 60502 | [Quest] Gurang | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | QuestGurang2 15186 (1 session); QuestGurang2 15129 |

### 7d. L_ProteanKingdom

Every value of this table is guessed.

| npc_id | name | npc_type | selling_group | level | title | box_drop_type | maximum_health | maximum_mana | evidence |
|---|---|---|---|---|---|---|---|---|---|
| 8027 | [Weapon Merchant] Jonas | 22 | 201 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 8028 | [Armor Merchant] Thalia | 22 | 202 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 8030 | [Supply Merchant] Tarron | 22 | 255 | 70 | 0 | 0 | 50000000 (g) | 2000 (g) | none |
| 8031 | [Potion Merchant] Sybel | 21 | 253 | 70 | 0 | 0 | 50000000 (g) | 2000 (g) | none |
| 80001 | [Quest] Alexia | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80002 | [Quest] Elia | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80003 | [Quest] Sasha | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80004 | [Quest] Rosa | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80005 | [Quest] Feanor | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80006 | [Quest] Ozra | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80007 | [Quest] Merith | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80008 | [Quest] Dementia | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80009 | [Quest] Captain Leonar | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80010 | [Quest] Sjurd | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80011 | [Quest] Gillen | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80012 | [Quest] Adamar | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80013 | [Quest] Darmus | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80014 | [Quest] Aleister | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80015 | [Quest] Lexia | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80017 | [Quest] Alec | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80018 | [Quest] Iceheart Harok | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80019 | [Quest] Shael | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80020 | [Quest] Arcaena | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80021 | [Quest] Cameron | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80022 | [Quest] Morison | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80023 | [Quest] Ned | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80025 | [Quest] Lorelei | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80026 | [Quest] Jassin | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80027 | [Quest] Duarte | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |

### 7e. L_HaddarLighlands

| npc_id | name | npc_type | selling_group | level | title | box_drop_type | maximum_health | maximum_mana | evidence |
|---|---|---|---|---|---|---|---|---|---|
| 8321 | [Quest] Bogar | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Bogar 29726 (2 sessions); Bogar 86289 |
| 8322 | [Quest] Vanessa | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Vanessa 29726 (2 sessions) |
| 8323 | [Quest] Magnid | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Magnid 29726 (2 sessions) |
| 8324 | [Quest] Milla | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | Vanessa2 29726 (2 sessions) |
| 80108 | [Quest] Baelkar | 0 | 0 | 70 | 0 | 0 | 100000 | 2000 | Lilith 29726 (2 sessions); Lilith 29634 |

### 7f. Other levels

Every value of this table is guessed. 7175 stands in L_CastleDefenceWar, 62021 (twice) in L_SevenFold, 80107 in both
Hagard Castle levels, 80110 to 80112 in L_NarunTower.

| npc_id | name | npc_type | selling_group | level | title | box_drop_type | maximum_health | maximum_mana | evidence |
|---|---|---|---|---|---|---|---|---|---|
| 7175 | [Quest] Sasha | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 62021 | Ayaz Ata | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80107 | [Quest] Lilith | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80110 | [Quest] Nia | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80111 | [Quest] Ari | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |
| 80112 | [Quest] Kai | 0 | 0 | 70 | 0 | 0 | 100000 (g) | 2000 (g) | none |

### 7g. Replaced values of content 0014

| npc_id | name | maximum_health | maximum_mana | evidence (open; TCP entry) |
|---|---|---|---|---|
| 7108 | Akasha the Peacemaker | 10000 (g) → 100000 | NULL → 2000 | proxy-20261210-220526: 358506; 358526 |
| 7109 | [Weapon Merchant] Adrian | 10000 (g) → 100000 | NULL → 2000 | phase3-anvil-20261212-203244: 10640; 10655 |
| 7110 | [Armor Merchant] Marcus | 10000 (g) → 100000 | NULL → 2000 | phase3-anvil-20261212-203244: 10612; 10626 |
| 8003 | [Scroll Merchant] Shael | 10000 (g) → 100000 | NULL → 2000 | phase3-anvil-20261212-203244: 11592; 11608 |
| 8047 | [Bank] Shiva | 10000 (g) → 100000 | NULL → 2000 | phase3-official-20261212-173003: 6601; full-proxy-20261206-190608: 15590 |

### 7h. Verification

- `ro-game::zone_setup_db`: every placed `NPC_C` of every level (394 in 29 levels) has a template, a placement and a seed
  with a name and HP; every level of `content.zone_map` is in the level export.
- `ro-content::phase3_items_real`: every placed merchant (174) opens the shop list of its trade, and no other NPC has a
  merchant's type.
- `ro-content::load`, `ro-import::group_14j`, `group_14f`: sample values, row counts, one status row per value.

### 7i. Other data a placed NPC needs (checked 2026-12-20)

Nothing else is missing that would hide a placed NPC: all 103 placed ids have a template with a mesh, an animation and a
selectable target; all 394 actors have a transform; every world map POI of an NPC has its placed actor, in the same
number; no NPC stands under the ground data of its level.

Open, not fixed here:

| Finding | Consequence |
|---|---|
| Zones -3 (Dark Valley War) and 15000 (Land of Despair) have no row in `content.zone_map` | no level and so no placement data is known for them |
| L_8v8Arena, L_DeathMatch, L_MageTournement, L_MountRace and L_SnowBall place no `NPC_C` | nothing to seed |
| Zone 18000 has no default level | it cannot be opened. 3000 (L_HaddarLighlands) and 4000 (L_HagardCastle) have theirs since content 0110 (K219); all 8 NPCs of both levels have a seed (7a, 7d, 7e, 7f) |
| 25 placed `[Quest]` NPCs have no row in `content.quest_registration`: 80001-80005, 80007, 80008, 80010, 80011, 80021-80023, 80025, 80026, 81001-81003, 81005, 81006, 81008, 81009, 81019-81021, 81024 | they are shown, but the client data gives them no quest |
| 9 NPC ids have quests but are placed on no level: 8100, 8112, 8113, 8115, 8119, 8120, 8121, 8325, 62019 | their quests cannot be started at an NPC of the level export |
| In the candidate level L_LunaskarKingdomNew `Garag` and `Dura` stand more than 70 m above the ground data, in L_ProteanKingdomNew `Elia` 17 m; three NPCs of L_Svaland have no ground data at their spot | the two kingdom levels are not the default ones; the client draws a placed NPC from its own level in every case |

## 8. The two event NPCs of Dorion (Phase 5 Task 15a, content migration 0240)

**Approved in principle** (the coordinator, 2026-12-22: K219 (4) asks for the two event NPCs; data rows only, no table
and no column is new); the values stay `guessed`. 8100 `[Quest] Darcia` and 8325 `[Quest] Ramazan`
were never captured: all 8 values of both are `guessed`, the name from `content.npc_template`, the others as every
captured quest NPC of the town (type 0, no shop, level 70, HP 100,000 and MP 2,000 as Agatha 7114). They are used only
while the NPC is switched on (`content.spawn_point.is_enabled`).
