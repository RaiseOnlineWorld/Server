# Phase 0 gap list (spec 0.10, plan Task 21)

Status: **final draft for user review** (2026-12-08). Approval: see the last section.

**Phase 1 closure (Task 39, 2026-12-09):** every G-P1 row of section 4 carries its status (closed, lifted by decision, closed by split, or carried) with the task and merge commit that closed it; appendix C lists the closed ones (C-35 … C-60). Open items carried to Phase 2+ and every new item found during Phase 1 are in [`docs/phase-1/gap-list.md`](../phase-1/gap-list.md). Rows of the other sections keep their place; three are re-tracked there (G-P2-12 (b), G-P3-12 (a)/(b), G-P4-17) and one is expanded (G-P8-08).

This list holds every open item that Phase 0 leaves behind: unknown or guessed protocol fields, unobserved values,
data that the client does not carry, things Node bypassed with hacks, deferred review findings and tooling
follow-ups. It is the single place a later phase looks before it starts (R-PROTO-2: an unresolved field is
written here, R-PROTO-10: a guessed value is listed at phase acceptance).

## 1. How to read this list

**Sources collected** (each item names its own): the catalog coverage report (`docs/protocol/coverage.md`,
`catalog/*/facts.toml`), the implementation reports and reviews of Phase 0
(`.superpowers/sdd/2026-12-06-phase-0-foundation/task-*-report.md`, review notes in `progress.md`, open questions in
`open-questions.md`), the open-question sections of the 176 table documents (`docs/data/tables/*.md`, section 5;
summarised in appendix B), `docs/data/poi-cross-check.md`, `docs/data/live-ram-tables.md`,
`docs/phase-0/socketio-spike.md`, the decision log (K1–K82) and `docs/brainstorm/authoritative-source-map.md` §10
(mapped in appendix A). Short source names used below: `T<n>` = `task-<n>-report.md`, `P:<line>` = line of
`progress.md`, `cov` = `docs/protocol/coverage.md`, `tables/<t>` = `docs/data/tables/<t>.md`.

**Columns.**

| Column | Values |
|---|---|
| ID | `G-P<n>-<nn>` item of phase n; `G-X-<nn>` protocol records met in several phases; `G-K36-<nn>` client patches and extraction tooling (K36); `G-Q-<nn>` deferred review findings (code quality); `C-<nn>` closed during Phase 0 (appendix C) |
| Phase | the first phase whose work needs the item (0 = before the Phase 0 acceptance, Task 22) |
| P1 | **B** = blocks Phase 1: the Phase 1 code cannot be written under R-PROTO-1 or an acceptance criterion cannot be met until the item is resolved or the user decides; **A** = Phase 1 acceptance item: a guessed or observed value is usable now but is listed at the Phase 1 acceptance for approval (R-PROTO-10); **–** = does not touch Phase 1 |
| Resolution | **observation** (official-server session with captures, K33), **RE** (client binary, memory dump, SDK, live read), **peer question** (Node peer `rizeonlinenodejs`), **user decision**, **later task** (implementation or follow-up task) |
| Owner | **user**, **controller** (the coordinating session; RE and research run as its subagents), **P<n> implementer** (the implementation tasks of phase n), **peer** |

**Phase 1** (spec §17, K8): login with `auto_register` → character create → character select → spawn in Dorion →
10 minutes in game without kick or disconnect, side services connected without errors (K22), golden tests of the
flow green, character state persisted across logout and server restart.

## 2. Summary

| Section | Items | Of them P1 = B | P1 = A |
|---|---|---|---|
| Phase 0 remainder (section 3) | 9 | 0 | 0 |
| Phase 1 (section 4) | 30 | 10 | 19 |
| Phase 2 (section 5) | 10 | 0 | 0 |
| Phase 3 (section 6) | 10 | 0 | 0 |
| Phase 4 (section 7) | 15 | 0 | 0 |
| Phase 5 (section 8) | 7 | 0 | 0 |
| Phase 6 (section 9) | 4 | 0 | 0 |
| Phase 7 (section 10) | 9 | 0 | 0 |
| Phase 8 (section 11) | 7 | 0 | 0 |
| Protocol, several phases (section 12) | 6 | 0 | 1 |
| Client patches and tooling, K36 (section 13) | 10 | 0 | 0 |
| Deferred review findings (section 14) | 27 | 0 | 0 |
| **Open total** | **144** | **10** | **20** |
| Closed during Phase 0 (appendix C) | 26 | | |

The counts above are the Phase 0 state. After Phase 1 (Task 39): of the 34 rows of section 4, 26 are closed (appendix C) and 8 are carried (G-P1-12 as G-P8-08; G-P1-24, -25, -28, -30, -31, -32, -34); all six blockers left open by K85 (G-P1-01, -02, -04, -06, -08, -10) are closed.

The ten Phase 1 blockers are G-P1-01 … G-P1-10. Four of them (G-P1-03, -05, -07, -09) can also be lifted by a user
decision for Phase 1 (send the affected arrays empty, send no system message, ignore the unknown login options); that
decision is asked together with this list.

## 3. Phase 0 remainder (before the Phase 0 acceptance, Task 22)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P0-07 | **Before any push:** the history of `phase-0-foundation` holds the old `vectors/zlib.json` (short player and clan names, own account and character ids) and the old local DB password in docs (cdd2932, 958a4d9); branch `phase-0/task-16` holds c95dea2 (fixtures with invertible synthetic values) and must never be pushed. **Decided (K87):** Phase 0 goes to `main` as one squashed commit; `phase-0-foundation` and `phase-0/task-16` stay local and are never pushed. Executed when Phase 0 is finished | 0 | – | user decision | user | P:149, P:184, P:230–231; open-questions "later / finishing" |

## 4. Phase 1 (login → create → select → in game)

Blockers (B) first. Status of each row after Phase 1: the bold prefix of its title (Task 39).

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P1-01 | **Closed (Task 24, merge e9b0b5c):** coverage.md "Phase 1 gate", test `phase1_gate_has_no_open_item`: 0 open records; the 15 observed login HTTP objects were verified against official frames by user ruling (string forms guessed, register). **Coverage gate.** `cov` "Required for phase 1" still has guessed fields, records without codec and structs without meaning; the items are G-P1-02, -03, -04, -05, -07, -11, -12 and the `AntiCheatMessageToClient` field of G-P1-29. The 0.2 acceptance criterion counts them as not verified | 1 | B | RE + observation, or user decision per item | controller, user | cov; spec §17 Phase 0 criteria |
| G-P1-02 | **Closed (Tasks 1 and 14, merges 4275e7b, 5419f66):** types, handles, conditions, the `Actor` layout and the component handles (blockers.md G-P1-02); `rep_movement` / `root_motion_source_group` wire forms and 16/16 class codecs. Residual `mana`/`MaxMana` condition → G-P2-18. **8 replicated classes have no generated codec** ("a type is unresolved or has no wire form"): `ChatAreaMaradon_C`, `MMOPlayerController_C`, `MMOPlayerState_C`, `MerchantProxyLite_C`, `ModularPlayerCharacter_C`, `NPC_C`, `SocialGameState_C`, `WorldSettings`. Contributing gaps: unresolved parameter/property types (G-X-01), replication conditions (`cond`) in no source (every field written without one), the RepLayout of the generic `Actor` class not imported, component classes without RepLayout handles. The pawn and the Dorion level actors cannot be replicated without them | 1 | B | RE (class net cache, live reads) + later task (wire forms in the model) | controller, P1 implementer | cov "udp_class"; T9 §4 items 1, 4, 5, 9 |
| G-P1-03 | **Lifted (K85; annotated by Task 24, merge e9b0b5c; sent empty by Tasks 23 and 33).** Member meanings → G-X-08. **18 Phase 1 structs with members without meaning** (R-PROTO-1): `AutoLootSettings`, `ChannelSpesificRulesData`, `CharacterAnimals`, `ClientEventsStatus`, `ExternalTitleBonuses`, `ExtraBonusInfo`, `GameNftInfo`, `InventorySlotInfo`, `ItemRuinSlot`, `PazarPreview`, `PlayerCraftInfo`, `PlayerSequentialRewards`, `QuestStatusCPP`, `QuestTaskStatus`, `RuinSlotDetails`, `SequentialRewardData`, `ViewTargetTransitionParams`, `ZoneNetworkChannel` (member lists in `cov`) | 1 | B | RE (SDK, value matrix) + observation; or user decision: send the arrays empty in Phase 1 (codes no member) | controller, user | cov; T9 §4 item 8 |
| G-P1-04 | **Closed (Task 2, 365cfc8, merge 4275e7b):** both plain `u8`, 8 bits (blockers.md G-P1-04). Residual `BoxDropType` Enum-pointer read → G-P3-19. **`InitNpcClinet.NpcType` / `BoxDropType`**: byte parameters whose enum and bit width are open (the dump drops the enum of a `TEnumAsByte`); needed for the Dorion NPC initialisation (K35) | 1 | B | RE (live read of `FByteProperty::Enum` of the UFunction parameters) | controller | T9 §5 "Phase 1 gate items"; cov; P:394 |
| G-P1-05 | **Lifted (K85: `ItemFlag` 0, animal list empty; Task 24 annotation).** Meaning → G-X-08. **`CharacterAnimals.ItemFlag`** (Phase 1 through `ClientReciveAnimalsInfo`): name inferred from a placeholder, values open | 1 | B | RE / observation; or user decision: empty animal list in Phase 1 | controller, user | T9 §4 item 3, §5; cov |
| G-P1-06 | **Closed (Task 3, 88413af, merge 4275e7b):** every Phase 1 checksum in the build layer; `0xcaaaee3e` = `UActorComponent` (recomputed), `0x295e1466` = `AActor`. **Class checksum ambiguity:** the checksum `static-actor-classes.json` gives `BehaviorComponent` is exported for the sub-object `CharacterHelperComponent`; `behavior_component_class_checksum` sits in the base layer (R-PROTO-11 wants the class build layer); checksums missing for `SocialSystemComponent_C`, `CharacterHelperComponent_C`, `ChatArea_Base_C`. Resolve before the first pawn spawn | 1 | B | RE (capture + class table) | controller | T9 §4 items 5–6, §5; P:394 |
| G-P1-07 | **Lifted (K85: not sent in Phase 1).** Enum → G-X-09. **`Client_ReceiveSystemMessage.SystemMessageType`**: ambiguous enum (`RiseOnline_ESystemMessageType` or `MMO_ESystemMessageType`), so the RPC has no codec | 1 | B | RE; or user decision: no system message in Phase 1 | controller | cov; T9 §4 item 1 |
| G-P1-08 | **Closed (Task 4, a664d47, merge 8f9a34e):** 629 fields with unit and range, `MissingUnitOrRange` check, 0 such warnings; K99 for 0x12. **Units and ranges of Phase 1 fields** are in no source (R-PROTO-1 requires both): 66 `Phase1NotVerified` warnings; unit fields (`uu`, …) not set anywhere | 1 | B | RE / observation per field the Phase 1 code fills | controller, P1 implementer | T8 §7; T9 §4 item 10 |
| G-P1-09 | **Closed (K85 + Task 31, merge ba33115):** options parsed (TCP `SessionKey`, `MyCharacterId`, `MyUserId`, `MyAccountName`; UDP `GuidHash`), the others logged by name. Residual (UDP `MyUserId` compare) → G-P8-11 (a). **NMT_Login URL options** (`GuidHash`, `SessionKey`, `MyHash`, `MySecondaryHash`, …) are carried as one FString; parsing and the `GuidHash` check (spec §8) are Phase 1 work; options other than the two credentials have no catalog record | 1 | B | later task (parser) + RE (meaning of the other options, or a decision to ignore them) | P1 implementer, controller | T18 §8 item 5; spec §8 |
| G-P1-10 | **Closed (Task 5, 03ed0a1, merge 9f53192; K93; stubs Task 27, merge 4f2ca04):** ports decided from the peer research; in the real-client sessions (Tasks 37/38) every side service connected without error; payloads stay guessed (register). **Side-service port 8435 (subevent / luckydraw):** K22 needs the client to connect without errors, but the Socket.IO spike exercised only chat, auction and clan (8443, 2096); whether and how the client uses 8435 at login is unknown | 1 | B | observation (capture of the client's 8435 traffic) + peer question | controller, peer | K22; socketio-spike §Open points; source map §8 |
| G-P1-11 | **Closed (Task 4, merge 8f9a34e):** `bags_list` and `premium_infos` verified. Residual angular velocity and post-state tail → G-P2-19. Phase 1 TCP fields **never seen on the wire** (guessed; the layouts decode byte-exactly): 0x02 `smooth_sync_state.angular_velocity_x/y/z` (both directions), 0x03/0x05 `post_state_value` / `post_state_byte`, 0x31/0x01 `bags_list` (53 members, always empty) and `premium_infos` | 1 | A | observation (capture with bags, premium, spinning pawn) | controller | cov; task-8-preparation §status |
| G-P1-12 | **Carried → G-P8-08 (K91 (12), Phase 8):** decoded, kept and logged without a kick (Task 32, merge fca3419). **0x82 c2s** `protected_wrapper_value`, `builder_zero_byte40`, `builder_const_word48` guessed (K69); decoder policy `preserve` for all builder constants and the two empty texts; whether the official server checks any of them is unknown | 1 | A | observation (proxy captures) + user decision at acceptance | controller, user | T8 §7; T17 §7; K69 |
| G-P1-13 | **Closed by decision (K93, K98, K101; Tasks 6 and 20, merges 5758913, 6a7b6b1):** `class_start` values, 10 free points, start template; the remaining guesses are register rows for the Task 40 acceptance; item terms of derived values → G-P4-16. **Level-1 values:** rogue, mage and priest level-1 stats; mage and priest HP/MP (derived from COEFFICIENT + LEVEL_UP, K37); start gold, start items, start skill bar (assumed none); start point centre or random within the radius; item bonuses of the captured level-82 priest (formula test incomplete) | 1 | A | observation: create one character of each class on the official server, record TCP 0x31 and 0x13/02 | user, controller | K37, K45; T14a §6; T14a-impl §5; tables/class_start §5; open-questions "Phase 1 prep" |
| G-P1-14 | **Closed (K93, K97; Task 20 merge 6a7b6b1, Task 28 merge 572a692):** `^[A-Za-z0-9_]{3,20}$`, enforced by the server; ASCII has the same bytes in ANSI and UTF-8. **Character name policy:** names are read as ANSI by 0x03, 0x31, 0x35, 0x15, 0x81, 0x83 but as UTF-8 by 0x27/0x37; whether the official server allows non-ASCII (Turkish) names is unknown; `create-character` needs a rule | 1 | A | observation + user decision | user, controller | T8 §7; task-8-preparation question 6 |
| G-P1-15 | **Closed (Task 20, merge 6a7b6b1; K105):** race skin, eye, hair and tattoo lists and the morph bounds are checked at creation. Residuals: random-button tables → G-P2-21; nation transfer → G-P4-24. **Appearance validation:** limits per race (14g imported `race_appearance_option`, `race_tattoo_option`, `morph_slider_limit`); which race uses morph set _00 or _01; appearance on a nation transfer | 1 | A | RE / observation | controller | tables/character §5 q3; T14g §7 |
| G-P1-16 | **Closed (K104; Task 18, merge df4a7a3):** a compressed c2s 0x04 is accepted with bounded inflate; the 101-byte threshold is a register row; the facts stay `observed`. **Observed TCP facts:** compression send threshold (between 91 and 121 bytes, 101 assumed), the two compressed s2c opcodes, the client never compresses (a compressed c2s message is treated as unexpected; accepting one would need a protocol cap for `decompress_with_limit`), nonce charset, login result codes accepted / refused, refusal "teleport wait", first-login credential option | 1 | A | observation (a 0x03 payload of 91–120 bytes, more logins) | controller | `catalog/tcp/facts.toml` (12 observed); T10 §Open questions |
| G-P1-17 | **Closed by decision (K91 (5); Task 21, merge 8333eb9):** single use, 60 s (register row). **Tokens:** teleport token accepted at 11.9 s, survives one refused login, never seen reused after acceptance; GuidHash reuse unknown; `udp.token.format` observed; expiry is a design choice (spec §8) | 1 | A | observation (delayed connection, second login with an accepted token) | controller | T10 §Open questions; facts `tcp.teleport_token.*`, `udp.token.format` |
| G-P1-18 | **Closed (K91 (2); Tasks 13 and 33):** tick 30 Hz, `SocialGameState_C` 10 Hz (register row). Residual `NetUpdateFrequency` of the other classes → G-P2-20. **Update rates:** `udp.net_update_hz`, `udp.server_tick_hz` observed; `NetUpdateFrequency` of classes other than `SocialGameState_C` unknown | 1 | A | RE (class defaults in the running client) | controller | T10 §Open questions; `catalog/udp/facts.toml` |
| G-P1-19 | **Closed (Tasks 7, 19 and 24; merges 85f07f1, e5517f1, e9b0b5c):** login HTTP objects verified against official frames. Residual `/pre-login` secret → G-P8-08. **HTTP login facts observed:** JWT `alg`, byte-exactness required, signing literal (client constant, K47); input of the `/pre-login` `secret` MD5 unknown (our server can ignore it); password sent as typed or derived | 1 | A | RE / observation | controller | `catalog/http/facts.toml`; T10 §Open questions, §Concern; tables/account §5 q1 |
| G-P1-20 | **Closed (Tasks 5 and 34; merge c77da38):** 8443/8444 and 2096/2097 bound; the real client connected to the announced ports (Tasks 37/38). 0x35 of other zone servers: Phase 2 channel work (G-P2-03, G-P2-07). **Socket.IO ports observed:** chat and auction 8443 or 8444, clan 2096 or 2097, announced per zone server in 0x35; the client connects to exactly the announced ports | 1 | A | observation (0x35 of more zone servers) | controller | `catalog/socketio/facts.toml` (6 observed) |
| G-P1-21 | **Closed (K106; Tasks 22, 35, 38a; merges 6ee46d3, 6254cae, 1b8cd89):** the 47 Dorion NPCs are placed, opened and answered, visible in the Task 38 retest; their guessed values are register rows; `SITEM` stays in G-P3-02. **Dorion seed (K35):** `InitNpcClinet` and `NPC_C` opens were never implemented in Node; seed values of the 31 Dorion NPCs come from captures (name, npc_type, selling_group 201/202/253/254/255, level 70); meaning of `SITEM`; `npc_stat` is empty | 1 | A | observation (more `InitNpcClinet` captures) | controller | T14f §5; source map §1, §10; tables/npc_template §5 |
| G-P1-22 | **Closed by split:** c2s 0x03/0x0A → G-P1-31; s2c 0x05 `actor_kind` with c2s 0x05/0x01 → G-P1-32. **Login burst messages without known semantics:** c2s 0x03/0x0A (what the client announces, what the server answers); s2c 0x05 `actor_kind` (when 1, when 3) | 1 | A | observation / RE | controller | T8 §7 |
| G-P1-23 | **Closed for Phase 1 (K85, K98, K101; Task 23, merge 3eea922):** defaults sent; the tables → G-P4-23, G-P6-06, G-P7-10; helper minutes G-P4-18. **Persistent player data sent at login that no table owns:** premium state (`bPremiumType`, `iPremiumTime`, `PremiumInfoAllDB/ExDB`), `PlayerAnimalsDb`, `AutoLootSettings`, `SequentialRewardsDB`, `PlayerAIDb` (helper minutes), king and achievement titles, friend list, clan, offline stall (`PazarBackupDb`). Phase 1 sends defaults; owners in Phases 4, 6 and 7 | 1 | A | user decision (empty defaults now) + later task (tables) | user, P4/P6 implementers | T14a §6; migrations/game (no such columns) |
| G-P1-24 | **Carried → `docs/phase-1/gap-list.md` (Phase 6).** `StartTime` is now the instance uptime (Task 32, register row). **Login values without meaning:** `VerifyRank` values, `PunishmentParameters`, the `PunishmentEndAt` value meaning "no end", `StartTime` (sent as 0 / empty) | 1 | A | observation (captures of marked or punished characters) | controller | tables/character §5 q1–2; tables/character_punishment §5 |
| G-P1-25 | **Carried → `docs/phase-1/gap-list.md` (Phase 5).** `Client_UpdateServerTime` sends UTC (Task 33, fact `udp.date_time.*`). **Server time zone** (`Client_UpdateServerTime`, dates on the wire, quest and calendar times) | 1 | A | observation | controller | tables/quest_progress §5 q3; T14d §5 item 2; T14g §7 |
| G-P1-26 | **Closed by decision (K91 (8); Task 19, merge e5517f1):** server id 1 (register row). **Server number** for the server list: is our server 0 or 1 (`server_id` 1 in 8 disabled `…Aarvard` quest rows)? | 1 | A | user decision / observation | user | tables/quest_registration §5 q2 |
| G-P1-27 | **Closed by decision (K91 (3); Task 18 merge df4a7a3, Task 32 merge fca3419):** `UnknownOpcode` violation (warn), frame dropped, connection kept. **Unknown c2s opcodes:** 51 cipher-sync noise frames (0x45, 0x56, 0x73, 0x96, 0xab, 0xc4, 0xdf, 0xf4) are excluded from the fixtures as "not real opcodes" (P41); their true plaintext is unknown; Phase 1 needs a rule for an unknown c2s opcode (log and drop, or disconnect) | 1 | A | observation (capture with a known nonce) + user decision | controller, user | T17 §7; P41 |
| G-P1-28 | **Carried → `docs/phase-1/gap-list.md` (Phase 2).** **Guessed `ro-protocol` constants:** `ue::PackedBits::MAX_BITS = 4096` (engine default of `net.PackedMovementMaxBits`), `UniqueNetId` with type hash 0, the hard-coded `FName` index bound not checked | 1 | A | RE (live console variable and name table) | controller | T7 F2 |
| G-P1-29 | **Closed (Phase 1 golden tests, Tasks 17, 23, 25, 26, 33, 35, 38a, 38b):** UDP packets and bunches, login burst, UDP join bit-exact against frames 1450–1486, level actors, actor list, blink clear; `AntiCheatMessageToClient` not sent (register row). Records without a round trip → K112 matrix `tested` column (Task 39b). **Golden test limits:** the 0x04 fixtures are byte-exact against sanitizer-recompressed bytes (level 6), not the original server bytes; layouts outside the fixture's 29 opcode/direction pairs are not round-trip verified; `AntiCheatMessageToClient.Message` (guessed byte element; the client drops the bytes unread because EOS is not linked) is not sent | 1 | – | later task (Phase 1 golden tests) | P1 implementer | T17 §7, §9; cov |
| G-P1-30 | **Carried → `docs/phase-1/gap-list.md` (Phase 3, K129).** **Equipped items of the character list:** `/characters` sends `items` (catalog `EquippedItem`: `itemNum`, `slotNumber`) empty although a start template may give equipment (Task 20, container 3); the character select screen shows the character without its equipment. Needs a repository read of the equipped `game.inventory_slot` rows per character (`CharacterRepo` + `query!` + sqlx offline data) in `ro-db`, then the mapping in `ro-login` `handlers/characters.rs` | 1 | A | later task | P1 implementer | Task 28 brief (controller addition: read them or list them here); docs/phase-1/guessed-values.md `/characters` row |
| G-P1-31 | **Carried → `docs/phase-1/gap-list.md` (Phase 2):** the real client entered and played ten minutes without an answer (Tasks 37/38). **c2s 0x03/0x0A `actor_self_setup_complete` has no known answer** (the request side of G-P1-22): the catalog says the answer is open; in capture `zone-20261204-141121-multi` an s2c 0x13/0x02 follows it about 8 frames later. Task 32 checks the actor id, logs it and sends nothing. Check at the first real-client test whether the client needs a 0x13/0x02 (or anything else) after it | 1 | A | observation (Tasks 37/38) / RE | controller | Task 32 review M2; prototype `data/tcp-reply-plan.json` `0x03/0x0a` |
| G-P1-32 | **Carried → `docs/phase-1/gap-list.md` (Phase 2):** as G-P1-31. **c2s 0x05/0x01 `actor_init_ack` has no known answer:** the catalog names none; in capture `zone-20261204-141121-multi` an s2c 0x05 self transform (`actor_kind` 3, a position other than the login position) follows it about 5 ms later, and the Node peer answers it by replaying its reply plan (R-PROTO-9 forbids copying that). Task 32 logs it and sends nothing. Check at the first real-client test whether the client needs the 0x05 transform here, and what position it would carry | 1 | A | observation (Tasks 37/38) / RE | controller | Task 32 review M2; prototype `data/tcp-reply-plan.json` `0x05/0x01` |
| G-P1-33 | **CLOSED (Task 29b, merge 572ba83): start skill-bar shortcuts are loaded into the zone.** `load_entry` reads `game.character_skillbar` in the entry transaction (`CharacterEntry.shortcuts`, ordered by bar, slot; memory repo parity), `Player.skill_bar` is filled from it (rows outside bar 0-7 / slot 0-9, duplicates and rows past 80 are dropped and logged) and 0x31/0x01 `skill_shortcuts` writes them. Mapping: `bar` = `Colum` u8, `slot` = `slot` u8, two zero alignment bytes, `magic_id` = `SkillNo` i32; no type column (skill vs item is implicit in the id range). The default template rows stay as `content.character_new_skillbar` holds them | 1 | – | Peer RE `.superpowers/sdd/phase-1/peer-re-movement-skillbar.md` section 2 (`MMOClient_Handle_0x31` @ 0x14563AAD0, `SkillShortCutDb` @ 0xC70, 80 x 8-byte `SKILLSHOTCUT`) | controller | Task 29 report concern 1; Task 29 review M-1 |
| G-P1-34 | **Carried → `docs/phase-1/gap-list.md` (Phase 2 plan Task 11).** **Saving the skill bar is not implemented:** the client edits its bar and sends UDP RPC 304 `ServerSaveShortCut(SkillShortCut: Array)` (peer RE section 2); the server neither decodes it into `game.character_skillbar` nor writes the bar at save, so an edited bar is lost at logout. Needs bounds (80 entries, bar 0-7, slot 0-9, `magic_id` in `content.magic`, R-PROTO-7) and the save path of `CharacterSnapshot` | 2 | – | Implement RPC 304 handling and the bar save with the character save | controller | Task 29b |

## 5. Phase 2 (world: movement, multiplayer, zone change)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P2-01 | Zone change via `TeleportHash` was never verified live through our server; c2s 0x05/03 (teleport request, 2 frames) has no layout | 2 | – | observation + later task | controller, P2 implementer | spec §20; source map §6; T8 §7; T17 §7 |
| G-P2-02 | Gate use range: `map_gate.click_distance` (2500 cm, guessed, K75) — does the server enforce it? | 2 | – | observation | controller | K75 |
| G-P2-03 | Unproven zone numbers: Hagard (4000?; Haddar is 3000, observed, K190), 7500, 8000 (Blood Valley or Clan Boss), 8500 (Mage Tournament or Svaland), 9000, 10000, 11000, 12000, 13000, 15000, 15500, 16000, 17000, 18000, 4500, 5500; provisional −1 … −5; second-channel numbers; the number stored in `PlayerInfoDb.Zone`; 0x35 values of the other zones. Only 7000, 2000, 6000 and 3000 are proven on the wire | 2 | – | observation (0x35 in each zone) | controller | T14f §5; T14f-impl §5; tables/zone_definition §5; P:218, P:233 |
| G-P2-04 | Live level per zone (`zone_map`) settled only for 7000; zones 1000, 2000, 3000, 4000, 6000, 18000 have no default level; which of the three zone-6000 levels are live | 2 | – | observation (NMT_Welcome per zone) | controller | tables/zone_map §5; T14f §5; T14h §8 |
| G-P2-05 | **Actor relevancy / interest management** does not exist in Node (592 merchant and 50 pawn opens in the pcap, ~170/24 in Node; wave-2 merchant opens at join); Rust builds it first. Official open/close behaviour is not recorded | 2 | – | observation + later task | controller, P2 implementer | source map §10; spec §20 |
| G-P2-06 | Start and respawn points: which start point the server picks on login and death; `LevelNumber` 21 and 22000 (6 rows each); `IsResetPosition` / `IsAlwaysSpawnTown`; GateGUID duplicates between old and new levels | 2 | – | observation + RE | controller | tables/map_start_point §5; tables/map_level_setting §5; T14f §5 |
| G-P2-07 | Channel behaviour (fill-first, channel change, party/clan placement) runs on the spec §20 defaults until observed (K34) | 2 | – | observation | controller | spec §20 |
| G-P2-08 | Mounts: c2s 0x33 `mount_change_type` values; unit of mount `speed`; meaning of `Status` (mount, morph) | 2 | – | observation / RE | controller | T8 §7; source map §3; T14g §7 |
| G-P2-09 | Chat and zone rules: chat payload semantics (`IRP` entries, `hash`), `pmBlock`, broadcast replies with data, reconnect of the real client not observed; `zone_requirement` and `zone_channel_rule` values | 2 | – | observation | controller | socketio-spike §Open points; tables/zone_requirement §5; tables/zone_channel_rule §5 |
| G-P2-10 | World map: which `Levels[]` entry `tilesX`/`tilesY` describe; unit of `NorthRotation` | 2 | – | RE | controller | T14f §5 |
| G-P2-11 | **Speed check follow-ups (Task 36):** (a) no position correction on a refused move in Phase 1: the client keeps its position and only the server's stays; send the correction (and then cap the measured interval); (b) the window restart allows about two windows' distance around a boundary (a history of accepted moves closes it); (c) every server-side position set (teleport, zone change, respawn) must push `Effect::SpeedAnchor` with the destination (K94 P7) | 2 | – | done in Phase 2 Task 22: (a) the s2c 0x05 correction under the `correct` policy, the interval restarting at it; (b) the move history; (c) `server_set_position`, which the paths of Tasks 25, 27, 28 and 29 use | controller, P2 implementer | Task 36 report and review I-2, M-3; K108 |
| G-P2-12 | **Movement mode and mount in the speed check (Task 36):** ((b) re-tracked as G-P4-21 by K113 Q9, `docs/phase-1/gap-list.md`) (a) no catalogued c2s message carries the client's walk/run toggle (`PlayerWalkType`), so every player is judged at the run base (guessed); find what the toggle sends and set `Unit::speed.walk_type`; (b) the mount system sets `Unit::speed.mount` (`MountSpeed::of(content.mounts, item)`) and `walk_type = Mound` on mount and dismount (with G-P2-08) | 2 | – | RE + later task | controller, P2 implementer | Task 36 report; character-values.md §5b |
| G-P2-13 | **Chat message payload rejected (Task 38 Session A):** every c2s `chatMessage` from the real client (4 of 4) was refused by `ro-social` as `payload rejected class=Data`: the catalog shape (`IRP` string list, `Message`, `MessageType` number) does not match what the client sends; first log the shape (names and types only, never the text) on rejection, then correct the catalog | 2 | – | later task (with the chat service) | controller, P2 implementer | e2e-2 (server-e2e1/2 logs 15:56, 16:13) |
| G-P2-14 | **Socket.IO reconnect after a server restart fails with `invalid URI` (Task 38 Session B):** while the server restarted, the client reconnected to chat+auction and clan 4 times each and every attempt ended with `invalid URI`; a fresh login recovered; find the reconnect URL form (query, path, transport) and accept it | 2 | – | later task | controller, P2 implementer | e2e-2 (server-e2e2 log 16:03:03–16:04:10) |
| G-P2-15 | **Client RPCs not served in Phase 1 (Task 38):** (phases: appearance RPCs → 4 by K113 Q12; 0x03/0x0A and 0x05/0x01 → G-P1-31/32, Phase 2; 0x18/0x01 → G-P3-11) `ServerHideHelmet`, `HelmetHidingEquip_Server`, `ChangeCapeSkinBonusType` (sent at every entry), TCP c2s 0x03/0x0A and 0x05/0x01 (G-P1-31/32), 0x18/0x01 (G-P3-11); each needs its owning phase in the K112 matrix (helmet/cape display likely Phase 4 with equipment) | 2 | – | K112 matrix | controller | e2e-2 logs; Task 32 review |
| G-P2-16 | **Spawn protection of other players (Task 38b):** Phase 1 sends the abnormal-type 0x09 only to the player's own connection. With several players: a player in range of a spawning player gets its 0x03/0x05 entry with `is_blinking` = `tcp.actor_state.abnormal_type_blinking` and the 0x09 set (the capture sends the set just before the spawn list, frames 1045 -> 1063), then the 0x09 clear when its protection ends; players already in the zone carry `abnormal_type_normal` (28 captured entries) | 2 | – | later task (AOI) | controller, P2 implementer | Task 38b report; peer RE `.superpowers/sdd/phase-1/peer-re-blink.md` |

## 6. Phase 3 (combat, NPC spawn and AI)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P3-01 | **NPC and monster stats** are not in the client: HP, MP, level, attack, defence, resistance, exp, money for every NPC (`npc_stat` has 0 rows). Seed candidates from captures: Beast level 38 HP 2226, Chicken level 4 HP 20, Tower level 70 HP 1,000,000 | 3 | – | observation (K33) | user, controller | source map §9a, §9c; T14f §5; tables/npc_stat §5 |
| G-P3-02 | NPC template and AI meanings: SSID, SITEM, `nation_label`; family values 9/180/252; `AgrryMode` and Agree* scalars; `RandomMaxPlayerAtack`, `DeBuffAgreeMode`, `SendNotityf`; units of BoxLife, skill delays, AI times and speeds, `RandomPercent`; `Enum_ScanType` vs `EAIScanType` order; `Enum_MessageTag` / `Enum_IdleType` / `Enum_PatrolType`; reachability of the 6 suffixed rows | 3 | – | RE / observation | controller | T14f §5; tables/npc_template §5; tables/npc_ai_* §5 |
| G-P3-03 | Server-only actors: class of `npc_server_template` rows guessed from the spawner graph (4311 has ObjeType 2 in one of 5 spawners); 10 event-actor templates missing in MonsterInfoDb; `object_type` stored as raw member names (`NewEnumerator0` …) because `EventObjeType`'s display names are neither exported nor in the catalog | 3 | – | RE (exporter or catalog adds the user enum) | controller | T14f-impl §4 item 5; T14h §8; T14h-seed §5 item 1 |
| G-P3-04 | Respawn: official respawn times vs level values (`IsLoadDB` override); window-boss hours (`GetBosTime`); time boss 21001 at 23 h on DeathValleyClassic and 65LVLMap; boss channel rule (10 %) and `IsGolbalMainZone` | 3 | – | observation | controller | T14h §8 |
| G-P3-05 | Spawn geometry: yaw absent on 22 of 237 towers and on 2,137 spawners without `RelativeRotation` (2,159 NULL yaws; facing rule unknown); `TargetAlan` is written with six decimals and is read through a member-specific f32 rule | 3 | – | RE / observation | controller | T14h-seed §3, §4, §5 item 3; P:528 |
| G-P3-06 | Spawn verification: the official-server check of the POI table rests on 1 POI (Beast); 26 Death Valley towers unmatched (no TCP position, UDP not walked); Lunaskar and Death Valley UDP records not walked; 76 mob POIs not on a spawner and 3 whose identifier matches no slot; `source_count` 4/5 (15 rows) | 3 | – | observation (capture in a field zone with many monsters + UDP walk) | controller | poi-cross-check §4–7; tables/map_poi §5; source map §9a |
| G-P3-07 | Skills (14c): effect rows missing for named skills and rows without a skill (lists in T14c §4); `UseItem` names 8 items that do not exist and holds the placeholder 1 in 132 rows; 94 guessed columns; units of `cast_time`, `range`, chances; damage formula; buff stacking; damage-over-time step; type 25 has no table; 14g meanings `trigger_rate`, `actor_type` | 3 | – | observation + RE | controller | T14c §4; tables/magic*.md §5; T14g §7 |
| G-P3-08 | Combat formulas: use of `hit_rate` / `evasion_rate`; where the level cap 85 is defined; Node's combat model is a placeholder (attackPower × skill speed) and its kill/death packets are matrix-sourced, never compared with a capture | 3 | – | observation | controller | tables/class_coefficient §5; tables/level_exp §5; source map §10 |
| G-P3-09 | Combat protocol fields (K69, guessed, raw position kept): 0x15 `attached_value`, `event_flag`, `name` and the sub 1 / sub 2 split (`name_message_hp_1/2` only number them); 0x06 never captured, `is_unlock_value`; the 0x06 attacker-first order rests on the decompiled event body; missing layouts c2s 0x03 sub 4 and c2s 0x18/02 | 3 | – | observation | controller | T8 §7, §9; K69; P:274, P:358 |
| G-P3-10 | Saved buffs: is the stored instant the end or the cast time, does time run offline, which message tells the client | 3 | – | observation | controller | tables/character_saved_skill §5 |
| G-P3-11 | **c2s 0x18/0x01 `skill_use_ack` → s2c 0x18 `skill_use_actor_flag`:** the client sends it only from the `ServerPlayerAttack` path (prototype `docs/tcp-field-matrix.md` "0x18 sub 0x01 c2s"); the capture and the Node peer answer with s2c 0x18 (`combat_flag` 1, the caster's actor id). `combat_flag` 1 ("begin attacking/channeling") has no catalog fact, so it needs an R-PROTO-1 resolution before it is written. Phase 1 logs the ack and sends nothing (no combat) | 3 | – | catalog fact + combat system | controller | Task 32 review concern 3; prototype `docs/rpc-interaction-handlers.md` "Skill combat" |
| G-P3-12 | **Speed modifier sources of skills (K96, Task 36):** ((a) and (b) re-tracked per source as G-P3-14 … G-P3-18, `docs/phase-1/gap-list.md`; (c) stays here) (a) the MAGIC_TYPE4 speed effects must set the one slot `Unit::speed.slot` (`Percent(Speed)`, `Stopped` for speed types 22/47, `Neutral` on remove); the native combine (base × pct, no clamp) is guessed; (b) not wired: MAGIC_TYPE6 transform speed (`SpeedSource::Transform`) and `SetFrezePlayer` (`SpeedSource::Freeze`): until wired, a system that activates one inserts it into `Unit::speed.unwired` so the check never rejects; (c) a speed change inside an open window is judged at the new speed for the whole window (a buff ending, a root): the system that changes the speed pushes `Effect::SpeedAnchor` at the unit's position, or the check takes the highest speed since the anchor | 3 | – | later task | controller, P3 implementer | Task 36 report; review M-4; character-values.md §5b/§5c |
| G-P3-13 | **Combat and the spawn protection (Task 38b):** combat must refuse an attack by or against a blinking unit through `Player::can_attack` / `Player::can_be_attacked` (false while `AbnormalType::Blinking`; HDKO, inspiration only, fails a skill when caster or target blinks). Unknown: does an attack (or a skill use) of the blinking player end its protection early on the official server, and is the protection restarted on respawn or zone change | 3 | – | observation + combat system | controller, P3 implementer | Task 38b report; user note 2026-12-09 |

## 7. Phase 4 (items, economy, professions)

Professions (group 14i) have no phase of their own in the roadmap (K19); they are listed here with the item economy.

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P4-01 | ~~Drop and chest chances: scale, independent slots or one choice, equal chance within a pool, required sum; 141 rows with 50/500/5000 in `Amount` (pool 9292). Operator tables are seeded by the copy tool without chances (K51, K79)~~ **Closed (Phase 4 Task 20):** replaced by G-P3-128 and G-P3-143 (the real chances) and the ported generator bounds (K143). | 3 (K129) | – | observation + user decision (manual chances) | user, controller | T14e §5; K51 |
| G-P4-02 | ~~Upgrade chances, effect of "guaranteed" scrolls, result of a failure (`RATE_INFO_UPGRADE` empty in the client)~~ **Closed (Phase 4 Task 20):** the start chances are in `content.upgrade_rate`, guessed; the official session is Phase 8 T28 (`docs/phase-4/upgrade-parity.md`). | 4 | – | observation | controller | T14e §5; live-ram-tables |
| G-P4-03 | ~~NPC shop price the official server deducts; repair cost with premium (30 % or 70 %)~~ **Closed (Phase 4 Task 20):** the shop prices are verified (`ro_game::shop::price`); the premium takes its percent off the repair price (G-P3-61). | 3 (K129) | – | observation (one purchase per list, one repair) | controller | T14e §5 |
| G-P4-04 | `zone_bonus`: is 100 or 0 normal; `military_count`, `zone_kick_count` removed until resolved (P56); `gathering_tool_bonus`, `item_list`: purpose (drop if unused) | 4 | – | observation | controller | T14e §5; P56 |
| G-P4-05 | **Half closed (Phase 4 Task 20):** the boot logs the drop coverage (`ro-server` `boot.rs`) and `ro-import drop-coverage` prints it; `ServerID` of the display lists is 0 in every row, so nothing is lost by not carrying it. **Open:** `ro-import report` does not show the coverage | 8 | – | Phase 8 T10 (`the_report_counts_monsters_without_drops`) | P4 implementer | T14e-copy §5 items 1, 4 |
| G-P4-06 | Item data defects in Rise: 42 unreachable items, 126 bases without items; quest bring item 120110001; 3 missing drop pools (5 references); 67 SET_ITEM rows of removed items; `trigger_extras_id` 1001 … 1041 resolves nowhere; ITEMBASE loader counter 2835 vs 2832 in the map | 4 | – | RE (report only, rows kept raw) | controller | T14b §4 |
| G-P4-07 | Item instance semantics: `isSlotEmpty` true in all 81 observed open sockets; `RemainingRentalTime` is an end time (2026-12-22, tables/item_instance question 3), what ends then is open; serials of stackable items; does ItemFlag 10 show test-shop items as not tradeable; bag/slot index formula; shared bank (K57) to confirm; maximum stack size; 29 byte-wide ITEMTABLE columns could hide values above 255 | 3 (K129); the bag slot formula and the shared bank: 4 (G-P3-41, K132 Q2; Phase 4 Task 6) | – | observation | controller | T14b §4; tables/item_instance §5; tables/inventory_slot §5 |
| G-P4-08 | Units of item rates, delays, ranges and drains (14b guessed columns) | 3 (K129) | – | observation | controller | T14b §4 |
| G-P4-09 | ~~Anti-dupe write rules and serial reservation before commit belong to the Phase 4 repository~~ **Closed (Phase 4 Task 20):** `ro_game::item::txn` and the serial source (`item/serial.rs`), proven by the anti-dupe simulation. | 3 (K129) | – | later task | P4 implementer | T14b §5 item 2; P:262 |
| G-P4-10 | Official gold cap (KO used 2,100,000,000; Rise sends gold as a string) | 3 (K129) | – | observation | controller | tables/character §5 q5 |
| G-P4-11 | ~~Data assets not exported: `ItemChangerModule` (13), `RewindableItemUpgradeExchangeAsset` (2)~~ **Closed (Phase 4 Task 20):** both are exported and imported (`content.item_cross_exchange`, `content.rewindable_upgrade`). | 4 | – | later task (ro-uexport) | controller | T14g §7 |
| G-P4-12 | Inferred placeholder names: `ItemFlag` in `Server_GmGiveRewardItem`, `Server_UserItemShowWithRegion`, `CollectionRacePlusRewardItem`; `m_zoneFlags` bits and the tariff unit | 4 | – | RE / observation | controller | T9 §4 item 3; tables/zone_definition §5 q4 |
| G-P4-13 | ~~NPC shop and `PazarPreviewItem` arrays were never implemented in Node~~ **Closed (Phase 4 Task 20):** the NPC shop is Phase 3 Task 23; the stall and its preview are Phase 6 T16. | 3 (K129) | – | later task (from the catalog, not Node) | P4 implementer | source map §10 |
| G-P4-14 | Professions: units of `success_time`, `drop_rate`, `expiration_time`, rod watch times, `spawn_time`, `drop_time`; meanings of `time_minutes` (cooldown?), fishing tier, `drop_count`, nodes vs random points, pearl spawners vs 8000–8007, `FishPoint_C`, upgraded tools vs +0 assets; unknown fields `TimeDuration`, `Level`, `bFlag`, `Status`, `IsEquipItem`, `Level1_Fish`, `LevelNShuffle`, `iItem`/`iSecondaryItem`; objects 3005/3007; the Node peer was never asked about `TimeDuration`, `bFlag`, `iItem` | 4 | – | peer question + observation + RE | controller, peer | T14i §7, §9 "Updated data for the gap list"; T14i-impl §6 |
| G-P4-15 | Profession operator data: server-side gathering drops (rate, count, rune, secondary drop, sub-group drops) in `gathering_item` / `gathering_item_group`, the sub-group table has no row struct; which of the five crafting recipe lists the official server uses (K65 27-A: a setting picks one); Kurian in the gathering and shield tables | 4 | – | observation + user decision | user, controller | T14i §7; T14g §8; T14e §5 |
| G-P4-16 | **Narrowed (Phase 4 Task 20): the item terms are wired (`player/stats`). Still open: a stored item the content does not know refuses the whole entry (`PlayerError::UnknownItem`); the foreign key to `content.item` keeps such a row out today. Owner: Phase 8 T11.** Before: Item terms of the derived values not wired yet: the weapon damage of the attack formula (right-hand `Damage`, the class factor of the weapon kind; `content.item.damage` is not loaded and the item kind -> class factor column mapping is not derived), the weight bonus `m_sMaxWeightBonus` (no source), the HP/MP bonus carriers `m_TotalMaxHPBonus`/`m_TotalMaxMPBonus` of 0x13/02 (left 0); the worn items' STR/STA/INT, HP/MP and `Ac` terms are wired (Task 29). Weight of a stack and which containers count are guessed (guessed-values.md). A stored item the content does not know refuses the whole entry (`PlayerError::UnknownItem`; FK to `content.item` makes it a content/DB mismatch): Phase 4 should skip and log such an item instead of locking the character out (Task 29 review M-6) | 3 (K129) | – | client RE of the attack and weight functions; later task | P4 implementer | Task 29 report |
| G-P4-17 | ~~**Item speed sources (K96, Task 36):** (re-tracked per source as G-P4-19 and G-P4-20, `docs/phase-1/gap-list.md`) item set `IncMountSpeed` (`content.item_set.increase_mount_speed`) and the speed-debuff rates (`increase_speed_debuff_rate`, `decrease_speed_debuff_rate`) are not wired (`SpeedSource::SetMountSpeedBonus`, `SetSpeedDebuffRate`); units guessed (guessed-values.md)~~ **Closed (Phase 4 Task 20):** followed as G-P4-19 and G-P4-20. | 4 | – | later task | controller, P4 implementer | Task 36 report; character-values.md §5c |
| G-P4-18 | **Player helper / ROWA (K112):** s2c 0x83 `player_helper` (handler 0x145645E50: status, texts, ~9 u32 minutes/limits of `MMOPlayerHelperDb`, 2 bools) is never sent, so the HUD keeps its design-time placeholder "ROWA 12m left"; send the account's helper data at login (0 minutes when none) with the free/premium/daily minutes, the start/stop result, and the tables behind them | 4 | – | later task (Phase 4, K112) | controller, P4 implementer | `.superpowers/sdd/phase-1/peer-re-rowa.md`; catalog/tcp/opcodes/character.toml ~1275–1390 |

## 8. Phase 5 (quests)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P5-01 | Quest progress encoding: values of `completed`, meaning of `count`, `Index` in `ClinetCoplateAcceptQuest` / `ClinetGiveQuest`; is a cancelled quest removed; is a completed row kept while the quest is active again | 5 | – | observation (accept, finish, cancel, repeat one quest) | user, controller | T14d §5 item 1; tables/quest_progress §5 |
| G-P5-02 | Daily reset: time, quest list (`quest.setresettime`, `quest.addresetquesthash`), which hashes per character or account; quest wheel selection and spins per day | 5 | – | observation | controller | T14d §5 items 2–3; tables/quest_reset_hash §5 |
| G-P5-03 | Kill credit for party, solo and damage share (`EQuestTaskUpValueTypes`); `is_only_solo`; the hour window (2 Ramadan quests); effect of the required zone (acceptance, counting or both); `is_auto_complete_quest` remote turn-in | 5 | – | observation | controller | T14d §5 item 4; tables/quest §5; tables/quest_kill_task §5; tables/quest_required_zone §5 |
| G-P5-04 | Units and flags: `expiration_time`, `slot_teleport_add_cooldown` (30 everywhere), `give_flag` (= ItemFlag?); rewards for the Kurian class (114 quests have class rewards only for the other four) | 5 | – | observation | controller | T14d §5 item 5; tables/quest_reward_item §5 |
| G-P5-05 | Positions of the 1,913 quest spawn-slot names; 341 kill-task slot names have no spawner | 5 | – | RE (level export) | controller | T14d §5 item 6; T14h §8; tables/quest_*_slot §5 |
| G-P5-06 | The client checks a list of disabled quest hashes (0x14C33F8E8); where it is filled and the console command name are unknown | 5 | – | RE / observation | controller | T14d §5 item 7; tables/quest_disabled_hash §5 |
| G-P5-07 | Rise data errors and patch cases: registration 392; kill target 900554 (no checked reference); closing open progress rows of removed quests is a guessed proposal; a patch setting `is_account_quest` would need an account progress table | 5 | – | observation + later task | controller | T14d §5 item 8; T14d-impl §4; tables/quest_progress §5 q2; tables/quest §5 q4 |

## 9. Phase 6 (social)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P6-01 | Socket.IO events not exercised: clan `get-members`, `buffs`, `teleport-event`, `lucky`, `message`; auction buy and sell flows and `pazarMessage` replies with data; sioclient-cpp version unknown | 6 | – | observation | controller | socketio-spike §Open points |
| G-P6-02 | Never implemented in Node (do not port): `SocialSystemComponent` RPCs, clan DB fields (defaults), lucky catalog (sample), single-session auction in the proxy | 6 | – | later task (from the catalog) + observation | P6 implementer | source map §10 |
| G-P6-03 | `GuildInfoFlag` in `ClinetGetGuildMemberInfo`: meaning unknown | 6 | – | RE / observation | controller | T9 §4 item 3 |
| G-P6-04 | Reset times of `loyalty_monthly` and `action_points` (`EPointResetType`) | 6 | – | observation | controller | tables/character §5 q4 |
| G-P6-05 | **Clan creation event unknown (Task 38):** the client sent `create-clan` on the clan Socket.IO service (16:15:12); it is not in the catalog, logged as an unknown event and left unanswered, so the client's dialog gets no reply; catalog its shape and answer it (a refusal until the clan system exists, Phase 6) | 6 | – | later task (Phase 6; refusal earlier if cheap) | controller | e2e-2 (server-e2e2 log 16:15:12) |

## 10. Phase 7 (events, dungeons)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P7-01 | Official event ids (all seeded with provisional negative ids), official schedules, registration and announcement leads, bonus rates | 7 | – | observation | controller | T14h §8; K64, K77 |
| G-P7-02 | Event calendar: `DT_EventCalender` `Status`; EventDay numbering (1 = Monday assumed) and EventDay 0; Sevenfold `HoursAll` "1400" vs `EventHour` 22 | 7 | – | observation / RE | controller | T14g §7; T14h §8; T14h-seed §1 |
| G-P7-03 | Rewards: unit of the completion-reward drop rate (P58); Blood Valley winner gift 385054000 × 2 in the room vs × 1 in the calendar; `rank_reward` scale, `rune_type`, group, hidden `Status`, completeness of rank rewards and titles | 7 | – | observation | controller | T14h §8; T14e §5; P58 |
| G-P7-04 | Time units and resets: `Events_Ban` time unit; daily limit reset time of dungeons | 7 | – | observation | controller | T14h §8 |
| G-P7-05 | **Dragon's Lair:** provisional zone −5 (`zone_definition`, `zone_map`) while DungeonsInfoDT says 15500; `character_zone_id_fkey` now refuses 15500; the one dungeon → zone_definition violation is acknowledged; the 14h seed attaches `L_ClanDungeon/level` to −5 | 7 | – | observation (0x35 inside the dungeon) + user decision | controller, user | P:515, P:549; T14h-seed §5 item 6; tables/dungeon §4 decision 2 |
| G-P7-06 | K82 choices made without a client source (guessed): module names, `run_mode` attach for Lucky Draw and Sevenfold, the Snowball War name, room_type 101 (SoloDungeon) for the three class-default dungeon rooms, `winning_score` NULL for Mount Race and the dungeon rooms, NULL levels of room-only events; the values of the 8 further rooms from client tables and official texts (their rewards: G-P7-10) | 7 | – | observation | controller | K82; T14h-seed §1 |
| G-P7-07 | Collection race: the rules inside `CollectionRaceAsset` are not exported; `DT_CollectionRaceInfo` references the older asset while the live client uses the "Plus" scenario system | 7 | – | later task (ro-uexport) + RE | controller | T14g §7; tables/collection_race_scenario §5 q3 |
| G-P7-08 | Official behaviour after a disconnect or server crash inside an event room or dungeon (14a decision 4 stores the room in `character_event_room`) | 7 | – | observation | controller | tables/character §5 q7 |
| G-P7-09 | `DMCharacterData`: encoding of the hex `SkillBarData` variant | 7 | – | RE | controller | T14f §5 |
| G-P7-10 | **The rewards of 8v8 Arena, Clan Boss, Kaleb's Dungeon and Svaland are open:** the client's rooms name none. The 25 rows seeded before (K83, K90) rested on the player guide alone, which stays out of the repository (K220 (4)), and were wrong as win rewards: a drop list paid out in full to everybody who finishes. Removed in Phase 4 Task 39 (content/0140). Clan Dungeon, Solo Dungeon, Mage Tournament and Castle Defence War never had rows | 7 | – | observation (official recording, K220 (2)) or an official text; until then the operator's own values, outside the repository | P7 implementer, user | K83; K220 (4); `tools/ro-import` `level_spawner/room_events.rs` |

## 11. Phase 8 (hardening, production)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-P8-01 | Production configuration: production mode does not yet require `RO_DB_URL` (falls back to the passwordless file URL); production `log.dir = /var/log/rizeonline` is a guess (P18) | 8 | – | later task + user decision | controller, user | P:71; P18 |
| G-P8-02 | Admin API: plain HTTP on non-loopback binds; operators put TLS or a VPN in front (P38); mention at acceptance | 8 | – | user decision | user | P38 |
| G-P8-03 | Windows signals: the server listens for Ctrl+C (and SIGTERM on Unix) only; `ctrl_break`, `ctrl_close`, `ctrl_shutdown` are not handled (development platform only) | 8 | – | later task | controller | P:361 |
| G-P8-04 | Linux CI: scope `full` always fails on Linux (`C:/riseonlinepoc` hard-coded; **fixed by Phase 1 Task 40**: the full-data tests and `ci.ps1` / `ci.sh` read `RO_LEGACY_ROOT`, default `C:/riseonlinepoc`); `ci.sh` has no .NET steps (exporter is Windows-only); `ci.sh affected` needs python; `ci.sh` tested only in Git Bash; bash ≥ 4.4; case sensitivity of path rules; redundant `*.md` arm | 8 | – | later task | controller | Tci-split §Concerns 4–6; P:425; T14e-export §9 item 7 |
| G-P8-05 | The CI step "sqlx offline data usable" checks only `ro-db`; a `.sqlx`-only change does not rebuild `ro-import`'s tests in `affected` | 8 | – | later task | controller | Tk81 §Concerns |
| G-P8-06 | Release hygiene: binary numeric ids remain in fixtures (P23/P48; recheck before any public release); prototype documents contain plain credentials (an account password, the prototype's JWT secret) and must never be copied | 8 | – | user decision | user | P23, P48; T10 §Concerns; T14a §7 |
| G-P8-07 | Database upgrade practice: a database that existed before the cross-group keys (content 0011 / game 0010) may fail them; no such database exists in Phase 0 | 8 | – | later task | controller | P:549; T14z |
| G-P8-08 | (expanded by Task 39 in `docs/phase-1/gap-list.md`, K91 (12); the row there is authoritative, this one is kept for traceability) `/pre-login` secret and the 0x82 client report: not verified in Phase 1 (kept and logged, no kick, K91 item 12); both must be reverse engineered (MD5 input, 0x82 builder constants) and verified | 8 | – | later task (RE) | controller | K91 |
| G-P8-09 | `ro-import` shared level pass keeps the rows of waiting `level_actor` parts until their turn (group_14i import peak 233 → 348 MB); in a full multi-group run kept rows may live across groups. Acceptable for the offline tool; compact storage or biggest-part-first is a later optimisation | 8 | – | later task | controller | level-read-once review |
| G-P8-10 | UDP receive memory of a connection has no aggregate cap: each server-opened channel may hold 510 reliable bunches queued behind a gap and a 64 KiB partial bunch (engine parity, `RELIABLE_BUFFER`, `MAX_CONSTRUCTED_PARTIAL_BUNCH_BYTES`); with hundreds of channels at join a client can make the server hold about 17 times the bytes it sent. Hardening: a per-connection byte budget over `in_queue` and `in_partial`, closing the connection when exceeded | 8 | – | later task | controller | Task 30 review M-8 |
| G-P8-11 | UDP join hardening (Task 33): (a) the UDP NMT_Login `MyUserId` is not compared with the TCP login (the single-use GuidHash binds the connection); (b) a K107 restart of an attached link may change the client id, which the instance's connection does not learn (`UeConnection::set_client_id` is not reached through the endpoint); (c) a lost UDP link ends only the UDP session, the player stays until its TCP leave; (d) the `SocialGameState_C` world-system fields (taxes, king and castle-war state, the zone's other channels) stay at the class defaults until those systems exist; (e) `Client_UpdateSequentialDetails` and the `SocialSystemComponent_C` sub-object are not replicated | 8 | – | later task | controller | Task 33 |
| G-P8-12 | **Vertical movement is not checked (Task 36):** the speed check measures horizontal distance only (falling is gravity-driven); a fly or vertical teleport is caught only with the navmesh (K18) | 8 | – | later task (navmesh) | controller | Task 36 report |

## 12. Protocol records met in several phases

Each item is resolved by the phase that first implements the record (R-PROTO-1/2 stop rule applies then).

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-X-01 | **112 RPC parameters with unresolved type** (guessed, raw property class kept): 80 `ArrayProperty` without element, 22 Blueprint `EnumProperty` without enum, 8 `TextProperty` (FText has no catalog type), 1 `UpdateLevelVisibilityLevelInfo` (own net serializer), 1 ambiguous enum (G-P1-07). By declaring function this is **56 untyped Blueprint parameters** (27 arrays, 22 enums, 6 FText, 1 ambiguous enum); the plan's "46" was an older state of the source | 1–7 | – | RE (live reads) | controller | T9 §4 item 1; T6 §Unresolved; source map §2 |
| G-X-02 | **203 RPC byte parameters typed `u8`, guessed:** the dump leaves out the enum of a `TEnumAsByte` (proven case: `ClientTravelInternal.TravelType` is `ETravelType`, 2 bits); Phase 1 ones are G-P1-04 | 1–7 | – | RE | controller | T9 §4 item 2 |
| G-X-03 | **96 TCP layouts never captured** (guessed, user decision D1), 19 opcodes guessed, 511 guessed TCP fields; the enum attachment rule is textual, so an official value above a never-captured enum would be rejected | 2–7 | – | observation | controller | cov; T8 §9; P:270 |
| G-X-04 | **14 NMT messages never captured** (engine source only): Upgrade, Failure, JoinSplit, Skip, Abort, PCSwap, ActorChannelFailure, DebugText, NetGUIDAssign, SecurityViolation, GameSpecific, EncryptionAck, NetPing, DestructionInfo (opaque, no codec); the corpus has 7 messages, only empty `UniqueNetId`, one message per control bunch. Failure, NetGUIDAssign and NetPing are likely in Phase 1 (listed at its acceptance) | 1–2 | A | observation + later task (constructed-value tests) | controller, P1 implementer | T18 §8; T9 §4 item 7 |
| G-X-05 | 17 struct members are arrays of an unnamed struct; 2 struct fields guessed | 2–7 | – | RE | controller | T6 §Unresolved; cov |
| G-X-06 | 328 of 359 c2s RPCs were stubs in Node; meanings of RPC parameters outside the value matrix are missing | 2–7 | – | RE + observation per phase | controller | source map §9; T9 §4 item 8 |
| G-X-07 | **Pushed state changes (K99):** every change of a value the client shows is pushed when it happens, in the same tick: picking up, dropping, receiving or losing items, any inventory or equipment change, and every stat change that moves a derived value (weight, maximum weight and the other stats) sends the matching message (0x12 weight / maximum weight, 0x13/02, …). Phase 1 sends only the login 0x12 with the real values (Task 23); the pushes come with the systems that cause the change | 3–4 | – | later task (stats Phase 3, items Phase 4) | P3/P4 implementer | K99; docs/phase-1/blockers.md G-P1-08 "Step 3" |

## 13. Client patches and extraction tooling (K36)

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-K36-01 | On every client patch `enum-names.json`, `native-defaults.json` and the UEnum layout (+0x40 tagged name array, +0x48 value array, +0x50 count) must be re-checked; the enum reader is a throwaway (not committed) and the native values are not reproducible from committed material | patch | – | later task (commit a reader) | controller | T14e3 §6 item 3; P:445; `docs/tools/ro-uexport.md` §9 |
| G-K36-02 | Native property names come from the usmap and are **unchecked** for FName numbers: a numbered native member name would lose its number (`enum-names.json` covers only enum members) | patch | – | RE | controller | T14e3 minor 4 |
| G-K36-03 | `missingNativeDefaults` still lists `AntiAllianceArea`, `MMOQuestAreaRegion`, `MMOSafetyAreaRegion`, `MMOEventRoom`, `LevelBoundActor`, the tower's `Default__MMO_Native_Player` and engine/UI components; no mapped value depends on them today, a future mapping that does needs a dump entry first | 3–7 | – | RE (dump read) | controller | T14e2 §6 item 3; T14e3 §6 item 2; T14e-export §Remaining concerns |
| G-K36-04 | **Origin switch:** 7 tables are still read from the superseded prototype scanner (`live_ram_LEVEL_UP`, `_COEFFICIENT`, `_DMCharacterData`, `_PREMIUM_ITEM`, `_PREMIUM_ITEM_EXP`, `_QUEST_MANAGER`, `_SELLINGITEM`; values equal to `ro-ramtables`, key spelling differs); 56 superseded or non-table prototype files are still copied into every snapshot (`live_ram_*`, `pcache_*` globs). A patch cannot refresh them with repo tools | patch | – | later task | controller | P:461; T14a-impl §4 item 4; source-inventory §8 |
| G-K36-05 | `character-creation-rules.json` and `character-initial-values.json` come from a prototype generator; no repo tool regenerates them | patch | – | later task | controller | source-inventory §8; source map §1 |
| G-K36-06 | Snapshot reproducibility: `uexport` and `ramtables` outputs live in git-ignored `tmp/`; a fresh clone needs `ro-uexport` (about 18 minutes, Windows, client install) and the memory dumps; `tmp/uexport/2026-12-04-v3/ro-uexport-report.json` records the pre-fix `enum-names.json` hash (doc note) | patch | – | later task | controller | T14s2 §6; P:537; T14e-export §9 item 6 |
| G-K36-07 | A build layer cannot remove keys or fields: decide before the first client patch (spec §18.4); the build diff tool is deferred to Phase 8 (spec 0.11) | patch | – | user decision + later task | controller, user | P:170; spec §17 0.11 |
| G-K36-08 | Undecoded RAM blobs of the old scanner: `live_ram_UNK_14bee45a0` (316 int-keyed slots next to LEVEL_UP, no loader writes it), `live_ram_UNK_14bef9d20` (24), `live_ram_TARRAY_14c485cc8` (22). Not game-DB tables per `live-ram-tables.md`; identity unknown | patch | – | RE | controller | T14f §5; live-ram-tables (old files that are not tables) |
| G-K36-09 | **Kurian waits for a patch (K45):** 254 skill-tree skills without MAGIC rows, ClassType Portu 13–15, placeholder COEFFICIENT rows, 114 quests without Kurian rewards, Kurian in gathering and shield tables; tables take Kurian without a structural change | patch | – | later task (when a patch brings it) | controller | K45; T14c §4; T14d §5 item 5 |
| G-K36-10 | The memory dumps are from 2026-12-03, the build is named 2026-12-04: same executable (function addresses match), a data-only patch in between cannot be excluded | patch | – | RE (next dump compared with this build) | controller | T14e §6 |

## 14. Deferred review findings (code quality)

Minor review findings left open by agreement. Phase "next" = fixed when the file is next changed; none blocks a phase.

| ID | Title | Phase | P1 | Resolution | Owner | Source |
|---|---|---|---|---|---|---|
| G-Q-01 | Task 1: `ManualClock::advance` drops sub-millisecond durations; `ManualClock::now` returns start on `checked_add` overflow without a comment; `SystemClock::unix_millis` returns 0 before the epoch; `BuildIdError::TooLong` hard-codes 64 | next | – | later task | controller | P:54–59 |
| G-Q-02 | Task 1: nextest does not run doctests (add `cargo test --doc` when doctests appear); `cfg_attr(test, allow)` redundant with clippy.toml; `deny.toml` feature bans other than zlib-ng have no failing proof | next | – | later task | controller | P:57–61 |
| G-Q-03 | Task 2: `load_config` and `init_logging` parse log levels with different types; the credential test misses `token=` without spaces; the dotenv missing-file test could pick up a stray `.env` above the temp dir; the uncreatable-log-file test is vacuous if midnight passes | next | – | later task | controller | P:69–74 |
| G-Q-04 | Task 3: `export.mjs` does not assert value < 2^n for the bits op; no NaN/infinity f64 vectors (no NaN coverage may be claimed); the BigInt self-check compares values, not `bits_consumed` | next | – | later task | controller | P:86–89 |
| G-Q-05 | Task 4 (`ro-bitstream`): `read_int_wrapped` doc wrong for max 0; `write_fname` accepts names over 2048 characters that `read_fname` rejects; the limits-before-allocation test checks variants only; "failed read does not advance" asserted only for `read_bits`; `append` swallows a `Result`; `write_int_wrapped` has no fixed-byte assertion | next | – | later task | controller | P:98–103 |
| G-Q-06 | Task 5 (`ro-zlib`): vacuum guard 432 while the file has 499; a clean StreamEnd through the 1-byte probe is untested; the truncation test restates the 1032 formula | next | – | later task | controller | P:113–114 |
| G-Q-07 | Task 7: `unwrap_or_default` left in doc generators | next | – | later task | controller | P:315 |
| G-Q-08 | Task 9: fix table loaded twice in the udp import; `tcp/fields.rs` has 528 lines (R-RUST-12 split) | next | – | later task | controller | P:396 |
| G-Q-09 | Task 10: `http.jwt.sign_key` source offsets 0x70FD/0x7185 are one byte early (0x70FE/0x7186) | next | – | later task (catalog note) | controller | P:250 |
| G-Q-10 | Task 11 (`ro-db`): `close()` error dropped when the migration also fails; `schema_versions_match` reads without one snapshot; the sweep test does not catch an ignored filter on a clean server; partial cleanup if a CREATE panics | next | – | later task | controller | P:140, P:175 |
| G-Q-11 | Task 15 (`ro-admin`): the Host check accepts ports above 65535 | next | – | later task | controller | P:146 |
| G-Q-12 | Task 16: s2c 0x08 sub-opcodes without a table entry are skipped by the fixture tool, not rejected | next | – | later task | controller | P:228 |
| G-Q-13 | 14R: boolean `none_value` compared as text; only the first bad reference target is reported | next | – | later task | controller | P:439 |
| G-Q-14 | 14E (`ro-uexport`): DecodeCheck threshold; IsStruct heuristic; the I1 wiring is covered only by the real run; `Secrets.Key` is a static global; a leftover `.tmp` on kill | next | – | later task | controller | P:435, P:445 |
| G-Q-15 | 14-prep: 14c re-loads mappings; duplicate allow; 14c wall time; one-line `.env` sourcing note in the `ci.ps1` header | next | – | later task | controller | P:451 |
| G-Q-16 | 14S-2: `default_uexport_dir` doc wording (CWD-relative); retire `UEXPORT_PLANNED` | next | – | later task | controller | P:455 |
| G-Q-17 | 14a: `constraints()` helper; `statTotal` drop wording; `class_start_cross_checks` public test API (`#[doc(hidden)]`); zero-compared path untested; literal line break in `format!`; `changed_reference` string coupling; the FK relaxation covers all game tables | next | – | later task | controller | P:462, P:468 |
| G-Q-18 | 14c review minors whose status was not recorded: companion key type check, cap of the orphan list, a named constant | next | – | later task (verify, then fix) | controller | P:417 |
| G-Q-19 | 14d: joined-line SQL spacing; `quest_map.md` rule 9 wording; `quest.quest_expiration_minute` mapping note still says no minutes unit exists | next | – | later task | controller | P:471; T14d-impl §4 |
| G-Q-20 | 14f: `zone_map.md` §4 decision numbering; `zone_definition` row_basis wording vs doc; 14E-2: spline sources could state "all 8 objects read identical" | next | – | later task | controller | P:491, P:496 |
| G-Q-21 | 14h: `event_schedule.md` §6 wording; refusal tests assert only the SQLSTATE; SQL continuation spacing; table comments in docs | next | – | later task | controller | P:502 |
| G-Q-22 | 14S-3: f64 bound range checks for bigint/real in the parser; spurious min > max error after a parse failure; `PendingReference` reuse naming; `npc_agree_mode.md` decision 3 wording | next | – | later task | controller | P:521 |
| G-Q-23 | 14e-copy re-review minors handed to the K81 task (collapsed SQL continuations, leftover test row, `lock_for_report` doc note): status not recorded | next | – | later task (verify) | controller | P:533 |
| G-Q-24 | K81: `Split` portability under pwsh; `sslmode` ignored by the sweep; `[int]` parse; header line length | next | – | later task | controller | P:544 |
| G-Q-25 | 14Z: `drop_copy.rs:757` SQL spacing; `BlockedDelete` wording names parent keys and child table/constraint, not child rows | next | – | later task | controller | P:549 |
| G-Q-26 | Speed: generated `rpcs.rs` is 2.4 MB (`ro-protocol` builds in about 30 s); the snapshot reads every file twice (about 1.5 min in debug) | next | – | later task | controller | T9 §5; T13 §Concerns 3 |
| G-Q-27 | `ro-ramtables` reference checks (items, pools) run as an analysis script, not inside the tool | next | – | later task | controller | T13b §Concerns 2 |

## Appendix A. `authoritative-source-map.md` §10 ("things that must not be copied blindly")

| §10 point | Where it is handled |
|---|---|
| iter-60 TCP "world events" re-encoded from pcap values (hidden replay) | guard R-PROTO-9 / anti-goal; other actors are simulated, never replayed; relevancy: G-P2-05 |
| Wave-2 merchant opens at join; no actor relevancy | G-P2-05 |
| Test character seed values from pcap; stores do not persist gameplay | guard; Phase 1 creates characters from `content.class_start` and persists to the `game` schema; open values: G-P1-13 |
| Not implemented: `InitNpcClinet`, NPC_C opens | G-P1-02, G-P1-04, G-P1-21 |
| Not implemented: `AntiCheatMessageToClient` | G-P1-29 (not sent) |
| Not implemented: SocialSystemComponent RPCs, clan DB fields, lucky catalog, single-session auction | G-P6-02; system message: G-P1-07 |
| Not implemented: NPC shop + PazarPreviewItem arrays | G-P4-13 |
| Not implemented: TextProperty parameters | G-X-01 (8 FText) |
| Not implemented: Mage/Priest creation | G-P1-13 (K37, K45) |
| Combat model placeholder; kill/death packets matrix-sourced | G-P3-08 |
| Old documents written before the truth was solved | guard: the catalog was built from the generated matrices (Tasks 8, 9); no gap |
| Found later: Node sends `QUEST_MANAGER.ID` as `QuestHash` and `Type` as `QuestGroup` — wrong per the client code | guard for Phase 5 (T14d §6) |
| Found later: prototype documents hold plain credentials | G-P8-06 |

## Appendix B. Open questions in the table documents

Every table document has a section 5 "Open questions" (question, what it blocks, how to resolve). The thematic items
above cover the ones the reports named; the count per group shows where the rest sit (rows with a number, minus
"resolved" rows; counted 2026-12-08).

| Group | Documents | Open questions | Main items above |
|---|---|---|---|
| 14a character | 8 | 18 | G-P1-13, -23, -24, G-P3-08, -10, G-P4-10, G-P6-04, G-P7-08 |
| 14b items | 8 | 25 | G-P4-06 … -09 |
| 14c skills | 17 | 42 | G-P3-07 |
| 14d quests | 21 | 30 | G-P5-01 … -07, G-P1-26 |
| 14e economy | 27 | 47 | G-P4-01 … -05, G-P7-03 |
| 14f maps, NPCs, zones | 24 | 34 | G-P2-03 … -06, G-P3-01 … -03, -06 |
| 14g pak DataTables | 31 | 31 | G-P1-15, G-P2-08, G-P3-07, G-P7-02, -07 |
| 14h events, spawns | 15 | 17 | G-P3-04, -05, G-P7-01 … -06 |
| 14i professions | 25 | 28 | G-P4-14, -15 |
| **Total** | **176** | **272** | |

## Appendix C. Closed items (traceability)

C-01 … C-34 closed during Phase 0, C-35 … C-60 during Phase 1 (Task 39).

| ID | Item | Closed by |
|---|---|---|
| C-01 | `CHANGE_ITEM`: the old `live_ram_CHANGE_ITEM` was 51 raw slots of another structure | `ro-ramtables` 2,681 rows, imported as `content.item_change` (13b, 14b) |
| C-02 | K63 HP-threshold outliers had no report section (P71) | `[[range]]` + outliers section (14S-3, K80) |
| C-03 | 14i C1: farm `AnimType` FName number dropped by the exporter | FName numbers in export v3 (14E-3); node tables imported (14i-nodes) |
| C-04 | Region tables blocked by missing native defaults and spline curve defaults | 14E-2 + 14f-regions (588 points) |
| C-05 | `TownNation` of 45 start points | dump read (14E fix round, `Nation::ALL`) |
| C-06 | Peer contradictions on 0x15 and 0x06 | Task 8: 0x15 sets HP/MP, 0x06 is the attack event (residual: G-P3-09) |
| C-07 | Bank money without a column | `game.account.bank_money` (14a) |
| C-08 | Teleport destination positions (`PlayerTown` null in the DataTable) | `PlayerTown_C` actors through the level export; `map_gate_destination` 140 rows (14f, K63) |
| C-09 | 325 POI labels and 49 map names empty (CultureInvariantString) | exported and imported (K73) |
| C-10 | Drop copy tool and coverage report missing | K79, task 14e-copy (loader hook: G-P4-05) |
| C-11 | Fixed runtime SQL vs R-DATA-3 | K81 conversion, `.sqlx` regenerated |
| C-12 | Cross-group foreign keys | P64, task 14Z (20 keys, 0 violations) |
| C-13 | `ro-zlib` allocated before the u32 checks | `decompress_with_limit` (Task 7) |
| C-14 | 14c reference reports had no mapping syntax | `[[reference]]` blocks (14R) |
| C-15 | 8 leaked test databases | dropped 2026-12-07 with the user's command |
| C-16 | Literal DB password in docs | removed from the working tree (history: G-P0-07) |
| C-17 | `event_gift` (EVENTGIFT_MANAGER) without data | folded into 14h `event_completion_reward` (K69) |
| C-18 | 39 fish from riserehberi (guessed) | fish, rods and dismantle rules imported from client assets (K70 D1) |
| C-19 | Mage/Priest creation rejected in Node | K37 + K45: four classes open (values: G-P1-13) |
| C-20 | Socket.IO library | socketioxide `=0.19.1` confirmed with the real client (0.9d) |
| C-21 | c2s 0x05/03 gate GUID static or per teleport | static gate GUID confirmed by the decisive test (Task 10) |
| C-22 | Quest documents assumed 1804 records | one record per path (895) documented (14S-2, 14d) |
| C-23 | Client-compiled keys (JWT literal, 0x78 key) vs R-SEC-1 | protocol constants in the catalog (K47) |
| C-24 | CI: category guard listed tests four times; DB connection exhaustion with 3 slots | task ci-speed |
| C-25 | `ITEMEXT_31` existed only in the page cache (24 rows) | complete in `ro-ramtables` (231 rows) |
| C-26 | Peer questions on token lifetime, compression threshold, c2s compression | asked and answered (observed status remains: G-P1-16, -17) |
| C-27 | G-P0-03: index on `event_completion_reward.item_id` (N-28) | content migration 0012; table document and 14h schema test updated (23abddf) |
| C-28 | G-P0-04: refusal test of `character_skill_quest_character_id_fkey` | `group_14d` schema test: insert of an unknown character and refused delete of a referenced character (23abddf) |
| C-29 | G-P0-05: flaky `command_of_a_disconnected_client_does_not_run_forever` | the test waits for a handler-started signal, then drops the client; the handler task must still end through the 300 ms command timeout (23abddf) |
| C-30 | G-P0-08: stale text in `tables/inventory_slot` open question 3 | marked resolved: `game.account.bank_money` (23abddf) |
| C-31 | G-P0-09: real keyboard Ctrl+C stop of the server | 2026-12-08: the user started `scripts\start.bat development` (boot complete, admin API on 127.0.0.1:9130) and stopped it with a real Ctrl+C; clean shutdown (K87) |
| C-32 | G-P0-01: 14h seed, second round | `ro-import level-spawner`: 23 event definitions (K77, K82, K83), 28 schedules (21 disabled calendar + Castle Defence War once), 8 event_spawn, 146 rewards (all 121 approved via K88–K90 + 25 researched), 1 excluded (Kaleb 190450000, K88) (merge c9e8fb3) |
| C-33 | G-P0-02: Phase 0 catalog criterion not met | accepted by user decision K86: the remaining Phase 1 blockers are the first tasks of Phase 1; G-P1-03/-05/-07/-09 lifted by K85 |
| C-34 | G-P0-06: `level_actor` parsed the level file once per part | all parts of a run share one parse (`SharedPasses`); group_14i checks 591 → 220 s, group_14f 276 → 162 s; real-data output identical for 15 mappings, 130,057 rows (merge 8c914a1); memory note → G-P8-09 |
| C-35 | G-P1-01: Phase 1 coverage gate | Task 24 (merge e9b0b5c): `phase1_gate_has_no_open_item` on the committed catalog, 0 open records; the observed login HTTP objects verified by user ruling |
| C-36 | G-P1-02: 8 replicated classes without codec | Task 1 (merge 4275e7b) catalog replication data; Task 14 (merge 5419f66) wire forms and 16/16 class codecs, 114 tapes and 695 open payloads bit-exact (residual: G-P2-18) |
| C-37 | G-P1-03: 18 structs without member meanings | lifted by K85 (sent empty); Task 24 annotations (residual: G-X-08) |
| C-38 | G-P1-04: `InitNpcClinet.NpcType` / `BoxDropType` | Task 2 (365cfc8, merge 4275e7b): plain `u8`, 8 bits (residual: G-P3-19) |
| C-39 | G-P1-05: `CharacterAnimals.ItemFlag` | lifted by K85 (sent 0, empty list) (residual: G-X-08) |
| C-40 | G-P1-06: class checksum ambiguity | Task 3 (88413af, merge 4275e7b): build-layer checksums, recomputed with the engine algorithm |
| C-41 | G-P1-07: `Client_ReceiveSystemMessage.SystemMessageType` | lifted by K85 (not sent) (residual: G-X-09) |
| C-42 | G-P1-08: units and ranges | Task 4 (a664d47, merge 8f9a34e): 629 fields, `MissingUnitOrRange` check |
| C-43 | G-P1-09: NMT_Login URL options | K85 + Task 31 (merge ba33115): parser, `GuidHash` check, other options logged |
| C-44 | G-P1-10: side-service port 8435 | Task 5 (03ed0a1, merge 9f53192), K93; Task 27 stubs (merge 4f2ca04); no side-service error in Tasks 37/38 |
| C-45 | G-P1-11: TCP fields never seen on the wire | Task 4: `bags_list`, `premium_infos` verified (residual: G-P2-19) |
| C-46 | G-P1-13: level-1 values | K93, K98, K101; Tasks 6 and 20 (merges 5758913, 6a7b6b1); guesses in the register |
| C-47 | G-P1-14: character name policy | K93, K97; Tasks 20 and 28 |
| C-48 | G-P1-15: appearance validation | Task 20 (merge 6a7b6b1), K105 (residuals: G-P2-21, G-P4-24) |
| C-49 | G-P1-16: observed TCP facts | K104; Task 18 (merge df4a7a3); threshold in the register |
| C-50 | G-P1-17: tokens | K91 (5); Task 21 (merge 8333eb9) |
| C-51 | G-P1-18: update rates | K91 (2); Tasks 13, 33 (residual: G-P2-20) |
| C-52 | G-P1-19: HTTP login facts | Tasks 7, 19, 24 (merges 85f07f1, e5517f1, e9b0b5c) (residual: G-P8-08) |
| C-53 | G-P1-20: Socket.IO ports | Tasks 5, 34 (merge c77da38); real client connected (Tasks 37/38) |
| C-54 | G-P1-21: Dorion seed | K106; Tasks 22, 35, 38a (merges 6ee46d3, 6254cae, 1b8cd89); NPCs visible in the Task 38 retest |
| C-55 | G-P1-22: login burst messages without semantics | split into G-P1-31 and G-P1-32 (Task 32 review) |
| C-56 | G-P1-23: persistent player data without a table | K85/K98/K101 defaults (Task 23, merge 3eea922) (residuals: G-P4-18, G-P4-23, G-P6-06, G-P7-10) |
| C-57 | G-P1-26: server number | K91 (8); Task 19 |
| C-58 | G-P1-27: unknown c2s opcodes | K91 (3); Tasks 18, 32 |
| C-59 | G-P1-29: golden test limits | Tasks 17, 23, 25, 26, 33, 35, 38a, 38b golden tests; untested records → K112 matrix (Task 39b) |
| C-60 | G-P1-33: start skill-bar shortcuts | Task 29b (40f6934, merge 572ba83) |

## Approval

Approved by the user on 2026-12-08 (decision K84). Decisions taken in the same review: K85 (G-P1-03, G-P1-05, G-P1-07 and G-P1-09 lifted by decision) and K86 (one more attempt on the Phase 0 remainder; the remaining Phase 1 blockers are resolved in Phase 1).

Phase 1 closure (Task 39) approved by the user on 2026-12-09 (decision K114).
