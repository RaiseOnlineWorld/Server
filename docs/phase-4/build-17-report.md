# Serving the client build 2026-12-17 (17.0.0)

Decision K238 (3). Written 2026-12-22; second version of the same evening. It replaces the first one, which was written without reading the recording and was wrong in several central points (section 7). The catalog layer it describes is on the same branch: `catalog/builds/2026-12-17/`. The server still serves 2026-12-04.

Evidence, unless another is named: the official recording of 2026-12-22 (`official-drop-all`, three zone sessions, one TCP stream, complete from the start of the connection), read with `tools/drop-tables`, texts masked; as control the official session of 2026-12-12 with the same script; the RE peer's export of 146 new packages.

## 1. The answer

The transport is unchanged and nearly all replicated classes are too. Four things stand between the new client and our server:

1. **Call numbers moved** on the player pawn, the monsters and the controller. Solved in the layer for everything the Blueprints decide and everything seen; the rest needs the type list of the running client.
2. **Three TCP records grew**: the login result by one byte, the compact spawn entry (own spawn and list of players) by one byte, the zone info by four.
3. **Town NPCs and gathering nodes are spawned actors now**, no longer placed ones, and the town NPC has six new properties.
4. **The content** (maps, monsters, items, quests): its own task, branch `phase-4/snapshot-17`.

## 2. What depends on the build

| Thing | State | Evidence | With today's server | To do |
|---|---|---|---|---|
| Network version `0xf30096dd` | same | the handshakes of all three sessions | works (`ro-game/src/zone/udp_login.rs:122`) | nothing |
| UDP packets, bunches, channels | same | 275,000 datagrams without one reading problem | works | nothing |
| TCP frames, cipher, nonce | same | 116,321 records read | works | nothing |
| Login request c2s 0x01 | **0 or 4 bytes more at the end** | section 3; the earlier "unchanged" (`re-build17-tcp-diff.md`) looked at the text alone | **the login is refused** (trailing bytes) | in the layer |
| Login web (`lastVersion` 6) | **unknown** | TLS, not readable in a recording | unknown | the first start of the new client against our server shows it (`ro-login/src/handlers/login.rs:121`) |
| Login result s2c 0x01 | **+1 byte** | 39 → 40 bytes, two pairs | not known whether the client minds | in the layer |
| Compact spawn entry, 0x03/0x01 short form and 0x03/0x06 | **+1 byte per entry** | section 3 | the client reads the next entries shifted | section 3 |
| Zone info 0x35/0x01 | **+4 bytes** | section 3 | the last fields are read wrong or not at all | section 3 |
| All other TCP records seen | same | they read to the last byte | works | records never seen in the recording: unchecked |
| Class checksums and property handles | same for 14 classes | the exports carry the old value: player pawn, monsters, controller, player state, game state, loot box, player's stall, pet, social and helper components, world settings, spectator, game mode, HUD | works | in the layer |
| `NPC_C` (town NPCs) | **changed** | checksum `0x3d06ca97` → `0xaf01fc75`; 63 of 63 opens dynamic, 0 before | expected: the client refuses the class, so no NPC (not tried) | section 4 |
| Gathering nodes | **changed** | `0x26244241` → `0xf7f575da`, dynamic | not served yet (Phase 5) | in the layer; the opening in Phase 5 T15b |
| Call numbers | **changed** | section 5 | a call runs another function, or none | section 5 |
| Call parameters | same | both object dumps (section 5); 71 recorded calls, golden test | works | 7 pawn functions are gone, 17 calls are new |
| Enums | same width, but for one the messages do not use | both object dumps | works | nothing |
| Chat, clan, auction sockets | unknown | TLS | – | RE peer, from the packages |
| Relevancy values, frame kinds | copied, `guessed` | – | – | type list; recording |
| Content, shop prices | changed / unknown | patch notes | – | `phase-4/snapshot-17`; Phase 8 |

## 3. The TCP records

Method: for every record that no longer reads, 1 to 8 bytes were put in at every place between two fields, also inside list entries. Kept is only what reads **every** failing record to its last byte.

| Record | Before | Now | Reads | Place |
|---|---|---|---|---|
| Login result 0x01 | 39 bytes | 40 | the one sample, and the controller's second pair | at the end, `00` |
| Compact spawn entry: own spawn 0x03/0x01 (3 distinct), list 0x03/0x06 (110 distinct) | tail of 32 bytes after the clan name | 33 | all 113 | **at the end of the entry**, behind the alliance id |
| Zone info 0x35/0x01 (3) | 198, 208 | 202, 211 | all 3 | **at the end**, `00000000` |

The reading alone allows many places. The values decide it: column by column, 216 distinct entries of the new build look like 136 of the old one up to the alliance id, and only the byte behind it is new. It is 0 in 213 entries and 1 in 3, all three players in a clan. The patch notes bring Clan Premium with an animated clan name, so the layer calls it `is_clan_premium`, **guessed**: the server sends 0 until the RE peer has read the client. The object dump supports it: `NativePlayerState` got the member `PlayerClanPremium`, a byte, with this build. In the zone info the end of the old record (`…f041 01 00`: 30.0, 1, 0) stands unchanged before four zero bytes.

The two rows of zeros have no known meaning. They are in the layer as constants, so a value other than zero is refused loudly and no code can use them as a field.

The first look had it that the own spawn "does not differ" and that its difference came from the clan. It differs: by this byte.

**The login request** can end with 8 bytes instead of 4: four zero bytes as before, then four that are not zero. Three logins of the evening of 2026-12-22 have 4, five have 8; the four are the same in every login of one recording. Found by the agent on `phase-4/capture-opcodes`, read again here (lengths and equality only, no value). Their meaning is not known; they may mark the machine or the session, so they are never logged. The record of the new build reads whatever follows the zero bytes as `login_tail` and the server drops it; the record of the old build still refuses it.

## 4. Town NPCs

The new package `/Game/MMO/AI/NPC` owns six replicated properties, all sent with the open only: `GreetingsSound` 72, `NpcWidget` 73, `NpcNation` 74, `NpcDescriptionMsg` 75, `NpcDescriptionEmptyMsg` 76, `isTutorialNpc` 77. **Proof:** the engine's checksum over the parent's value and these six, in the package's order, gives the captured `0xaf01fc75`; of 17,280 orders and type spellings no other does.

In the recording all 63 opens read to the last bit:

| NPC | Open carries beside the usual fields |
|---|---|
| 7101 to 7108, 7113, 7114, 62019 (22 opens) | the window `/Game/MMO/Blueprints/UserInterface/Emre/WBP_QuestListMain.WBP_QuestListMain_C`, a description, `isTutorialNpc` true |
| 7109 to 7112 (24) | a description, `isTutorialNpc` true |
| 80006 (2) | the same window |
| 8027 to 8031 (16) | none of the six |

So 73, 75 and 77 are seen; 72, 74 and 76 were never sent and stand by the proof above. Wire form: the window is one bit (1 = by path) and a string; the text is flags (32 bits, 0), history (8 bits, 0) and three strings: namespace (empty), key (32 characters), source. This also answers G-X-01 for texts of this kind.

**Built** (branch `phase-4/build-17-npc`): the server opens the NPC as a spawned actor (archetype, level, place, facing), closes it out of view with `Relevancy`, opens it again under the same NetGUID, and sends window, nation, description and tutorial flag. The fact `udp.npc.placed_is_spawned` of the build layer decides; the old build keeps the placed form.

**The values** come from the level: the export of 2026-12-04 already gives Dorion's NPCs the same windows, the same text and the same flags as the recording. Only the 19 localization keys are others; the export of 2026-12-17 (branch `phase-4/snapshot-17`) has them: all 70 recorded values equal it, keys included, NPC 62019 and 80006 too. `GreetingsSound` and `NpcDescriptionEmptyMsg` are not set: no NPC of the level and no recorded open differs from the class default. Table `content.map_npc_presentation`, approved (K253 (1)).

## 5. The call numbers

**All of them are known.** On 2026-12-23 the user exported the object dump of the running 17.0.0 client (all classes with functions, flags and parameters; local file, never committed). `tools/build-layer/make_cache.py` builds the class net caches from it by the engine's rule: base class first, in a class the replicated properties and then the net functions by name.

| Proof | Result |
|---|---|
| The same script on the dump of 2026-12-04, against our old table, which came from another source and whose numbers are those of the captures | 10 of 10 classes equal, field by field |
| The new caches against every call told in the recording of 2026-12-22 | 109 of 109 equal |
| Against the layer as it stood before, from the recording, the packages and derivation | all 755 numbers equal, the 458 guessed ones too |

| Class | Numbers | Also recorded | Not in this build |
|---|---|---|---|
| ModularPlayerCharacter_C | 272 | 52 | 7 |
| MMOPlayerController_C | 185 | 39 | – |
| SocialSystemComponent_C | 207 | 6 | – |
| NPC_C and BP_NPC_Base_C | 140 | 4 | 1 |
| MMOPlayerState_C | 44 | 4 | – |
| CharacterHelperComponent_C | 6 | 4 | – |
| Chat areas, player's stall | 3 | – | – |
| **Together** | **857 verified** | **109** | **8** |

**Guessed: none. Open: none.**

- **Gone:** the walk style pair `MultiChangeLocamatif`, `ServerChangeLocamatif` (the option stays in our code, K248), `multiCastRunMontage`, `serverRunMontage`, `multiCastSetMovementMode`, `serverSetMovementMode`, and `AddDeleteItemLogCPP` (the log of a deleted item, which our server reads today: the new client no longer sends it).
- **New, 17:** eleven calls of the clan bank on the pawn (phase 6), six of the equipment information on the controller (phase 8). They are in the catalog with their parameters, `impl = "none"`. The dump gives names and types; the meanings are from the names, so `guessed`. It names no enum for a parameter, so the four enum parameters are matched by name (`EClanBankaCloseReason`, `EClanBankaPortalResult`, `EBankaServer`, `EPlayerEquipmentInfoReason`).
- **111 and 166** of the controller are `Client_` and `Server_StatusChangePlayerEquipmentEnabled(bVal)`: whether others may look at the own equipment. The client says it once per login, the server answers.

**Nothing else moved.** `tools/build-layer/compare_layouts.py` compares both dumps: the parameters of 1,119 net functions and 1,587 replicated properties, with their structs (a base class counted for each class). The only differences are the six properties of `NPC_C`; the gathering nodes, whose native class `NativeObjeActor` now replicates `TurnItemMaxCount` before `ObjeStatus` and `TurnItemCurrentCount`, as captured (section 2). One enum of the whole client needs another number of bits, `EWorldMapPoiLayer`, which no message carries.

**A monster's calls** need the size of the monster's own cache (197), not that of `NPC_C` (203 now): it decides how the number is written. In 2026-12-04 both were 187. `ro-game/src/npc/replicated.rs` takes the monster's.

## 6. What comes next

**One build per server, chosen in one place** (`client_build` in `config/*.toml`; the build and CI scripts read it there now). Both builds side by side is not advised: a program holds the generated code of one build (spec 18.4), and neither the network version nor the login request tells them apart. The old layer stays complete, so going back is one setting, a new `ro-codegen generate` and a new build. For that the same source must compile for both builds: a field only one build has stays in the struct and is marked `absent` in the other layer (never on the wire), and a function the new build lost keeps its record without a number.

| Step | Amount | Needs |
|---|---|---|
| Layer, tests, tool | done on this branch | – |
| Codec for a soft class and a sent text | done, 70 recorded values | – |
| Meaning of the new TCP bytes | 3 places | RE peer: the readers of 0x03/0x06, 0x35 and the login |
| Town NPCs as spawned actors | done in the code | the import of the new snapshot |
| The walk style stays in the code (K248) | – | it cannot be sent to the new build |
| Dorion's content | see `phase-4/snapshot-17` | – |
| **First start of the new client against our server** | – | all of the above; the login web answers itself here |

**Standing in Dorion** needs no further number. The official server also sends `Client_StatusChangePlayerEquipmentEnabled(true)` once in each login; ours does not yet (phase 8). It needs the TCP records, the town NPCs, the content and a client that starts.

**What could keep the client from starting** (from files; nothing tried): the program is packed and checks itself; the login web may ask for another version; the way our test client is started was made for the program of 24 November and is untested with that of 17 December. Whether it still works is not known. The user still has the old packages elsewhere, so the old client can be used for tests meanwhile.

### From the official patch notes, to check in the new build (`docs/research/web/2026-12-17-patch-17.0.0.md`)

| Point | Question | State |
|---|---|---|
| New upgrade window | the same calls with the same parameters | recording: upgrade one item |
| Exchange, bulk dismantling | a new call? | no: no such function came | 
| `/playerinfo` | chat socket or a call? | calls: `Server_GetPlayerEquipmentInformation`, `…ByName`; phase 8 |
| Clan bank with coins | | eleven calls, in the catalog; phase 6. The clan symbol came with no call: clan socket |
| Preview with a joint purchase | shop call unchanged (`ServerSendWebShop` seen) | Phase 8 |
| No skill while stunned, a stun breaks the cast | server rule | Phase 3 cast rules |
| Monsters hit 50 % less often; no attack on sight in five maps | server rule or monster rows | snapshot |
| **Higher maximum of experience** | the fields did not change: `UpdateExpClinet` and `ChangeExpClinet` read with the same 64-bit types. Only the limit is another | value from the snapshot |

### For the second recording, one time each

Upgrade an item, exchange and dismantle in bulk, `/playerinfo`, walk style in the options (is it gone?), reset stat and skill points, bank gold in and out, class or nation service if at hand, mount on and off, gather one node to its end. Each gives a number that is still missing or a changed window.

## 7. Corrected from the first version

| First version | Right |
|---|---|
| The recording began after the login | It begins with the connection |
| The changed login result blocks the login | One zero byte at the end; not shown to block anything |
| Checksums of pawn, monsters and controller "almost certainly changed", because functions were added | Unchanged. Functions do not enter the checksum, only replicated properties |
| Pet and monsters have a new checksum `0x3d06ca97` | That is the value of 2026-12-04 |
| Town NPCs unchanged | The largest change of all |
| 319 fields on the pawn | 318 |
| "The start tool was already rebuilt for the new client" | Not known; only a file date was seen |
| Login request unchanged | It can carry four more bytes, and our decoder refuses them. My own scan had shown the login as not decoded and I did not follow it up (second version too) |
| The recording had been read through the lock | It had not been read at all; the statements came from the notes of others |
