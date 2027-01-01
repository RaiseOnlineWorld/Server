# Gathering: what the client shows and what the server decides (Phase 5 Task 15b)

Sources: the cooked Blueprints `NativeObjectBaseActor`, `BP_ToplamaBase` and `WBP_ObjectInfo` (patch copy, decoded offline 2026-12-22; offsets are script offsets), the SDK dump `dump-20261204-193545-Ingame.jsonl`, the engine source 5.8.2, and the server bodies read earlier (`../phase-4/re-professions-server.md`, `re-quests.md` R7). Data: the node tables of build 2026-12-04.

**Captures** (added 2026-12-22, evening): the official sessions `phase3-official-20261212-173003`, `phase3-anvil-20261212-203244` and `full-proxy-20261206-190608` hold 142 node channels (some nodes twice, on another connection) as **the client build 2026-12-04, which we serve,** sees them. The recording `official-drop-all-20261222` is of the client build **2026-12-17**, whose node record is another one (section 1a). Times below are seconds of the capture.

## 1. The client

| What | Where |
|---|---|
| The F key at a node (inside its `PlayerAreaBox`) stops the automatic run and the movement, turns the character, hides the key prompt and calls `Server_PossesObject(node)` on the `SocialSystemComponent` | ubergraph `0x00ab` to `0x0414` |
| There is **no request to stop**. The client sends nothing when the player walks away | the whole graph |
| The prompt comes back when `m_bResHpType` of the player is 0 again: at once after a stance 3 … 10 was seen, else after 1.5 s. So **every end must set the stance to standing**, and a refusal needs no record for the prompt | `CheckGatherStopped` |
| The node replicates two properties, `ObjeStatus` (`MMOObjeStatus`) and `TurnItemCurrentCount` (u8), both with a notify | dump: `CPF_Net` of `NativeObjeActor` |
| `ObjeStatus` 0 `WaitPosses`: visible, areas on. 1 `WaitSpawn`: hidden, hit area off. 2 `WaitCrack`: hidden, all areas off, input off, `OnDeastration` (the effect of the breaking) | `0x1507` to `0x171a` |
| `TurnItemCurrentCount`: the bar over the node shows count / `TurnItemMaxCount`; with `SmartScaleAfterDrop` (native default true) the mesh is scaled to the same share | `0x171b`, `0x2373`; `WBP_ObjectInfo.SetPercent` |

`TurnItemCurrentCount` counts the turns **left**: observed 6, 5, 4 … 0.

**The record of the node.** `StaticMeshActor` and the Blueprint classes add no replicated property and no net function, so all 94 placed classes share one RepLayout: the 15 `AActor` commands, `ObjeStatus` 16, `TurnItemCurrentCount` 17. The class checksum is computed as the engine does (`CoreNet.cpp:76-125`): `0x295e1466` (`AActor`) folded with `ObjeStatus`/`MMOObjeStatus` and `TurnItemCurrentCount`/`uint8` = **`0x26244241`**. That an enum property counts with its enum's name was checked on a captured class: the same computation over `MerchantProxyLite_C` (`PlayerID` int32, `PlayerRace` `ClassRace`, `PlayerName` FString, `PazarPreviewItem` TArray of `FPazarPreview` with its members, `PazarType` `EPazarOpType`) gives `0x19cb6a25`, the captured value. **Confirmed by the captures: all 142 node channels are exported with `0x26244241`.**

## 1a. The node's channel in the captures

| | Build 2026-12-04 (served) | Build 2026-12-17 |
|---|---|---|
| Actor | **static**: exported by its path under `PersistentLevel`, no spawn information | **dynamic**: spawn information with the archetype `/Game/MMO/MMOObje/MineObjects/<X>.Default__<X>_C`, an even NetGUID |
| Checksum | `0x26244241` | `0xf7f575da` = the same computation with `TurnItemMaxCount` (uint8) before the two others |
| Handles | 16 `ObjeStatus`, 17 `TurnItemCurrentCount` | 16 `TurnItemMaxCount`, 17 `ObjeStatus`, 18 `TurnItemCurrentCount` |
| Open | the roles, `ReplicatedMovement` (the place, whole cm), `ObjeStatus`, `TurnItemCurrentCount`; a value equal to the class default is left out | the same, `TurnItemMaxCount` when it is not the class default |
| Out of view | the channel stays open and is brought up to date when the player is near again | closed with `Relevancy`, opened again |

**Built for both (Phase 5 Task 1c):** the fact `udp.gathering_node.placed_is_spawned` of the build layer decides (2026-12-04 false, 2026-12-17 true); a spawned node is made from `Default__<X>_C` of its own class in the folder `udp.gathering_node.class_package_dir`, opens at the point it stands at now and carries `TurnItemMaxCount` (always: the content does not keep the class default, `guessed`); out of view it closes with `Relevancy` like every spawned level actor (`crates/ro-game/src/zone/level_actors.rs`).

The difference comes from the build: both kinds read to the last bit with their own table (no error). Distance of an open: up to 59.99 m in both, so `NetCullDistanceSquared` is 36,000,000. Emptied nodes are opened too (`ObjeStatus` 1, count 0). In the newer build an update with the two roles alone comes now and then; its reason is unknown and nothing hangs on it.

## 1b. A player beside the user gathers tomatoes (2026-12-22, build 2026-12-17)

It is a **node** (`Toplama_Domates_Lv1_C`), not a monster. The player: rogue, level 77, all seven tools worn in the slots 24 to 30 as `re-fishing-rod-equip-slot.md` says, in 24 an Enhanced Rare Sickle +6.

| Time | What the observer receives |
|---:|---|
| 1535.44 | the pawn opens with `m_bResHpType` 6 (`IS_FARM_1`), about 20 cm from the first node (count 3 of 6) |
| 1540.33, 1553.37 | the node's count 2, 1 |
| 1566.79 | count 0 and `ObjeStatus` 2 in one update |
| 1567.03 | the pawn's stance 0 |
| 1571.90 | `ObjeStatus` 1 |
| 1578.77 | stance 6 at a second node, 5 m away (count 6 of 6) |
| 1591.10, 1604.63, 1618.11, 1631.42, 1644.67 | count 5, 4, 3, 2, 1 |
| 1658.27, 1658.43 | stance 0; count 0 and `ObjeStatus` 2 |
| 1663.52 | `ObjeStatus` 1 |

**Nothing else.** No RPC on the pawn, no TCP record of the player between the start and the end: no montage call, no tool record (the tools were in its spawn entry), no item, no record per turn. The stance alone plays the work. The item cannot be seen from outside.

**Seconds per turn:** 13.4 on average; explained in section 1d. Six turns of six empty the node, one by one.

**The user** did not gather: no `Server_PossesObject` is in the recording (read to its end, 20:50). So the request, the answers, the item and the wear of the tool are still not observed.

## 1c. Gathering in the build we serve (2026-12-12)

| Node | Observed |
|---|---|
| Valerian (herbs, level 4) | stance 7 at 886.28; count 5 to 1 at 886.24, 886.74, 888.84, 891.02, 893.13; count 0 and state 2 at 896.48; stance 0 at 896.32; state 1 at 900.27 |
| Skin (level 3) | count 0 and state 2 at 288.06, stance 0 at 288.42, state 1 at 291.86 |

An emptied node breaks for **3.8 s** (3.79 and 3.80), then it is hidden. In the newer build it breaks for 5.0 s (ten nodes, 4.73 to 5.11). The herb gatherer has seven Legendary tools of level 5 and high awakening; its speed cannot be taken apart.

## 1d. The time of a turn

**`DropTime` of the placed node in seconds, twice that without a premium or with Elite, divided by 1 + the sum of all speed percents, at least 1 s.**

What the publisher says (patch notes on riseonlineworld.com, Turkish pages, read 2026-12-22):

| Notes | Statement |
|---|---|
| 9.2.0, item 10 | characters without premium and with Elite gather at half the speed: 20 s instead of 10; Battle, XP and Farm at the plain speed |
| 9.5.0 | a tomato in Dorion takes 6 s with a Common tool and from now on 8 s. The class default is still 6, the placed node has 8: **the placed node counts, and the unit is the second** |
| 10.0.4, item 5 | the bonus is taken of the speed: 10 s become 5 s with 100 %. (Its other example, 8 s with 50 %, does not fit; the captures do not either) |
| 10.0.5, items 7, 9 | no upper limit of the speed bonus. Harvesting takes 8, 8, 8, 7 s with a Common, Rare, Epic, Unique tool, counted with a Farm, XP or Battle premium: our table, value for value |
| 15.0.0, items 1, 2 | the least time of a turn is 1 s. A gathering is not interrupted while the health is above 50 % |

Every turn in the recording of 2026-12-22 whose node was in view (the premium of another player is not visible, so it is inferred):

| Node | Tool, its speed | `DropTime` | Turns | Mean s | Sum of the bonuses that gives it | Made of |
|---|---|---:|---:|---:|---:|---|
| Tomato, two nodes | Enhanced Rare Sickle +6, 20 % | 8 | 7 | 13.40 | 19 % of 16 s | tool 20, **no premium**: 13.33 s |
| Zebra, stag, three nodes | Common Knife, 0 % | 12 | 13 | 11.00 | 9 % | XP or Farm premium 10: 10.91 s |
| Asparagus | Enhanced Unique Sickle +5, 38 % | 7 | 5 | 3.73 | 88 % | tool 38, Craft premium 50: 3.72 s |
| Kingdom sandstone, four nodes | Enhanced Rare Hammer +6, 20 % | 18 | 28 | 7.69 | 134 % | tool 20, class 5, Craft premium 50, and about 59 that an observer cannot see |
| Oak, first run | Common Axe, 0 % | 12 | 5 | 6.58 | 82 % | class 5, Craft premium 50, and about 27 not seen |
| Oak, second run | the same | 12 | 1 | 7.94 | 51 % | class 5, premium 50 (7.74 s); the unseen part is gone, as when a food runs out |

**K269 (2) against these rows (Phase 5 close audit C-2):** the server adds a tool's row of `GATHERING_TOOLBONUS` to its own bonus. The two sickles above hold the same number in both tables, so the sum gives 40 % (11.43 s) for the tomato and 76 % (3.10 s with the Craft premium) for the asparagus, against the 13.40 s and 3.73 s timed. K322 (2026-12-25) keeps the sum until more timed recordings with upgraded tools (a Phase 9 recording row); a reading that fits both is that the row replaces the tool's own bonus.

The first three rows need no unknown and rule the other readings out. Without the doubling no bonus explains the tomato: 13.4 s is more than its whole `DropTime`. With the doubling for everybody the zebra would take 20 s. The class defaults (6 and 5 for the tomato) fit nothing. The last three rows only agree with the model; food, scrolls, sets, runes, titles and awakening add to the sum there. The first turn is not shorter than the others (12 runs). The stance and the clock of the turn begin together; there is no second stage.

## 1e. The items of a node: the repetition in the list is the chance

The publisher states shares for nodes with several items. The lists of build 2026-12-04, counted by repetition:

| Statement | The list |
|---|---|
| 9.5.0: gemstones at Excavation Site Lv3 from 6 % **to 9 %** | old maps (Arden Valley, Death Valley Classic) 6 of 100 = **6 %**; Haddar, Hagard 6 of 66 = **9.1 %** |
| 9.5.0: Lv4 from 12 % **to 25 %** | old maps 12 of 100 = **12 %**; Death Valley 20 of 80 = **25 %** |
| 9.5.0: hides from 66 % **to 80 %**, 5 pieces a node | old maps 2 of 3 = **66.7 %**, 3 turns; bear 4 of 5 = **80 %**, 5 turns; most others 5 of 6 with 6 turns, changed later (10.0.4, item 27) |
| 9.3.0: Dorion stone 50/50 | 4 of 8 = **50 %** |
| 9.3.0: Death Valley stone 80/20, 10 pieces | 8 of 10 = **80 %**, 10 turns (one tool of one node class: 6 of 10) |
| 9.3.0: kingdoms 85/15 with **7** pieces | 6 of 7 is 85.7 %. The list now has 8: 6 of 8 = 75 % |
| 9.3.0: Hagard 75/25 with **8** pieces | 6 of 8 is 75 %. The list now has 10: 8 of 10 = 80 % |
| 9.5.0: elephant hide 40 % | 4 of 8, 5 of 10; old maps 2 of 10 |

**This proves the rule of K239 (4):** three statements name an old and a new share, and the maps that were left alone hold the old one while the current maps hold the new one. Where a list and a statement differ, the list is the younger of the two: its number of turns no longer is the one of the statement. So **no share of the publisher is entered** in `gathering_item_group`: it would put values of 2024 over those of the build we serve.

One statement has no list: 14.0.0 (July 2026) adds **Lime** (650014108) to the lemon node with 20 %. The lemon lists of our build hold only Lemon. It is either the second drop (`SecondaryDropItem`) or a row of the server's own table; not entered, see section 5.


## 1f. The tool wears

The entry of a character (0x03) carries the duration of each worn tool. Players that came into view twice show what they used up between:

| Used up | Turns between |
|---:|---|
| 36 (skinning knife) | 6, all seen |
| 74 (the same knife) | 4 seen, then more out of view; 12 (two nodes) fit the numbers and the time |
| 38 (another knife) | one stance of at least 132 s, not counted; one node of 6 fits |
| 36, 36 (axe, sickle); 30 (secateurs, 2026-12-12) | not seen |
| 75, 133, 199, 248, 293, 303 | many, not seen |

So a turn costs **6, now and then 7**. That is the wear of a fishing rod: `trunc(sqrt(d × 0.05))` with `d` from 800 to 1,000 (`ItemWoreOut`, `../phase-4/re-professions-server.md`) gives 6 up to 979 and 7 from 980, one turn in ten. Built with the same function. That the damage comes from the same range is inferred from these numbers, not read (`guessed`).

## 2. The codes

`Client_ObjectEventLogMessage` carries `EObjectErrorMessageType`. The enum's own names are used; R7 and the plan had labels for some numbers that do not fit them:

| Code | Enum | Earlier label |
|---:|---|---|
| 2 | `RequiredItemDataNotFound` | "class" |
| 4 | `RequiredUseItemNotFound` | "inventory full" (that is 9 `InventoryFull`, 10 `WeightFull`) |
| 12 | `AlreadyDroppedItem` | "wrong slot" |
| 13 | `ObjectLevelError` | "tool level too low" (the body compares a level capped at 50 with `ObjectLevel`, `+0x328`). The server compares the profession level, which is capped at 50 too (`guessed`, audit C-7; RE question: the profession level or the tool's `ItemLevel`) |
| 16 | `EquipLevelNotInRange` | "wrong tool type" |
| 17, 18 | `GearScoreNotEnough`, `GearScoreToMuch` | "level" |
| 19, 20 | `ActionPointsNotEnough`, `ActionPointsToMuch` | – |
| 22, 23 | `GrandMasterLevelNotEnough`, `GrandMasterLevelToMuch` | "action points" |

0 is sent when a gathering begins, 1 when it ends.

## 3. Where a node stands

On the official server a node does not stay where the level places it. `ReceiveBeginPlay` of the server waits 20 to 25 s, collects every `ObjetRandomPoint_C` whose `ObjeSpawnType` equals the node's `GameObjectSpawnType`, and calls `RandomRadius`; the same runs when `ObjeStatus` becomes 0 after a respawn, if `IsReSpawn` and `SpawmRadius > 0` (`0x18af`). `RandomRadius` tries three times: a random point that still has room (`Is Spawn Obje`, `MaxObjeSpawn`), then a random reachable place of the navigation mesh within the point's sphere, 500 to 1,000 cm; then any point; at last `FirstSpawnLocation`. This answers question 1 of `map_gathering_node.md` and `map_gathering_point.md`. Every level but Arden Valley has points for the spawn type of all its nodes.

**Confirmed.** In the level all nodes of a map stand side by side at one spot outside the played area (Dorion: around 167,000 / -17,000), so without the move nobody could gather. In Dorion 120 observed places lie 55 to 955 cm from a point of the node's kind, none further than 1,000. A node that came back is at another place, under the same NetGUID, state and count in the same update:

| Node | Before | After |
|---|---|---|
| Valerian_7 (2026-12-12) | -15,344 / 10,618, state 1 | 2,070 / -1,973, state 0, count 6 |
| Lv_3_Agac_8 (2026-12-12) | 24,275 / -19,809, state 1 | -6,088 / -13,181, state 0, count 8 |
| a tomato (2026-12-22) | -191,928 / -48,729, state 1 | -158,261 / -27,174, state 0, count 6 |

The new place is anywhere in the level, not near the old one. The time of a respawn was not seen as it happened.

**Built** (`ro_game::gathering::place`): a random point of the kind with room, else any of the kind, a spot within 1,000 cm of it on the ground, at the start of the instance and at every respawn. Arden Valley has no points; its nodes stay in place. Not the same as the official server: no navigation mesh, so a spot may be out of reach; no wait of 20 to 25 s at the start.

**Nodes of an event.** The client build 2026-12-17 has 20 Xmas trees (`Lv_1_XmasTree_C`) in Dorion. Nothing in the node or its points names an event, so the class is listed in `gathering::node::SEASONAL`: its nodes are hidden (`ObjeStatus` 1, count 0) and refused until `Instance::set_nodes_of_class(class, true)` is called; `false` takes them away and ends every gathering at them with code 8. The switch is the server's (`guessed`); the event calls it.

## 4. What the server does (`ro_game::gathering`)

| Rule | Source |
|---|---|
| Within 2,000 cm in 3D; `MaxPlayerPosses` players; the order distance, full, already gathering, then the rest | read (`0x145686370`); the place of the emptied node (8), mount, busy among them `guessed` |
| Waits of 120 s (premium row; Craft 30 s; the 120 also in the patch notes 9.5.0) after a channel change, a teleport skill, and before another profession; told as a line of the item log | read (`0x145674780`, `0x1457CB380`); carrier and wording `guessed` |
| The worn tool of the node's profession in slots 24 to 30, any upgrade step; unbroken; for the player's level and profession level | slots captured; upgrade step = same family `guessed` |
| A Legendary tool (level 40) works through an entry of its own family that the loader adds to every node listing a tool: the official time of the material level (forum F 30893, 2026-07-14), the experience and drops of the best listed entry, never slower than it (`ro_content::gathering::official`); a Mythic tool (level 50), listed nowhere, works as the best entry not above it, now the Legendary one | Legendary times official (forum F 30893); the copied experience and drops and the Mythic rule `guessed` |
| A turn lasts `DropTime` seconds, doubled without a premium or with Elite, / (1 + class, premium, set, rune, title and tool percents), 1 to 100 s | observed and published (section 1d); that Royal, Craft and the two old premiums do not double follows from the wording "other premiums"; the 100 s and the rune's share `guessed` |
| One entry of the node's list per turn, every entry equally likely, one piece; two on the double roll | proven by the published shares (section 1e; K239); the roll as in fishing |
| An operator's rows in `gathering_item` / `gathering_item_group` replace the list: `Droprate` of 10,000 | `guessed` |
| Experience `GainXP` with the percents of tool, set, rune, premium, title; doubled as in fishing; none at the end of the list | read (R7), the rune's share `guessed` |
| A hit ends the gathering only at half the health or less | published (15.0.0); that exactly 50 % counts as low is its wording |
| The gathering ends with a step over 50 cm, a death, a transfer or leave, a tool taken off or broken, no room | `guessed` |
| An emptied node breaks for 3.8 s, then is hidden until `SpawnTime` seconds after the last turn, and comes back elsewhere | states and break observed; the unit of `SpawnTime` `guessed` |
| A turn wears the tool of the profession by 6 or 7; a broken one ends the gathering with code 3 | observed (section 1f); the range `guessed` |

33 nodes of level 50 in Death Valley (Golden Rain Tree, Dream Tree, Mythril) list no tool: they answer 21. The official table (F 30893) gives their Legendary times, but no source gives their drops or experience, so they stay closed (Phase 11 forum work package 4). Seven Ancient nodes ask for grand master level 3: since Phase 11 the grand master level is the lowest crafting level / 10 (forum F 20932), their experience 1000 a turn and their lists the official pools (forum F 30986, K411 (16); `ro_content::gathering::official`).

## 5. Open

1. The record of the tool's wear to its owner: built as every wear (s2c 0x34).
2. What ends a gathering on the server: distance, a hit, a cast?
3. Does the draw use `CareerRequiredItems.DropItem` when `ActorDropData` is empty?
4. How Lime comes out of the lemon node (a second drop beside the lemon, or a fifth of the turns), and where the official server keeps it.
5. The full wait texts and the record that carries them.
6. `NetUpdateFrequency` of the node class.

**One short recording answers 1, 3 and 5 and checks section 1d:** the user, with the premium noted and no food, gathers one tomato node to its end with a tool whose duration they noted, then tries a node of another profession at once.
