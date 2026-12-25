# Where the quest items come from

Phase 5 Task 15a, written 2026-12-22 from build 2026-12-04 (development database, read only, by a script; not by the server's code). For every item a quest asks for: what gives it today, with which chance. No drop row was changed.

**532 items in 646 bring tasks of 279 quests**, 179 of them startable (an active registration).

## 1. How to read it

- **Open zones** are Dorion, Lunaskar, Protean, Death Valley, Haddar, Hagard, Narun Tower, Narungard and Arden Valley, each with its default level, as Phase 5 opens them (T5 to T5c). A monster counts when a field slot or a boss point of such a level names it; dungeons, events and hour-window bosses do not.
- **Monster chance** = the chance of the drop slot × the share of the item in its group. **Every slot has 50 %, a placeholder (K172)**, so every monster chance here is `guessed`; which monster has the item is the client's own list (`monster_drop_info`). Not in the number: the premium, the rune and the set bonus, and the drop caps.
- **Chest chances** are the same placeholder. **Craft** is the chance of the recipe. **Fishing** is the share of the fish in the area's list; the catch itself then succeeds with the fish's own chance (Bonito 40 %) plus the rod.
- **Kills** = the average number of kills of the best monster for the needed amount, at today's placeholder.

**A check of the lists.** 114 startable tasks also name the spawner slots of their monster (`quest_bring_task_slot`). In all 114 the monster of those slots has the item in its drop list. So a slot name is good evidence for a missing source as well (section 5).

## 2. Result for the startable quests

| Quests | State | What they need |
|---:|---|---|
| 121 | every item has a source | nothing (their zones and NPCs open with T5 to T5c; `CollectingMaterialsI` is not among them) |
| 18 | delivery quests | nothing: the accept gives the item (T9b) |
| 6 | an item comes only from a gathering node | gathering, T15b: `DorionQuest/Ramazan/ChickenwithVegetables`, `DorionQuest/Ramazan/MeatwithVegetables`, `DorionQuest/Ramazan/SteamedBonito`, `Haddar/85Quest/Toplama/CollectingMaterialsII`, `Haggard/85Quest/Toplama/CollectingMaterialsII`, `NarungardDungeon/85Quest/Toplama/DeliciousMushrooms` |
| 1 | `DorionQuest/85Quest/CollectingMaterialsI` | gathering **and** a dungeon: 616400000 Liverwort grows only in Darkness Cavern (13 nodes), 616800000 Snail Shell only in the clan dungeon (10 nodes) |
| 33 | sponsor letters | no source, on purpose (section 6) |

So **34 startable quests stay impossible** after T15b: the 33 sponsor quests and `CollectingMaterialsI`, the latter until Phase 7 T11 opens the two dungeons.

### Corrections to the plan's table (T15a)

| Item | The plan | Found |
|---|---|---|
| 910253000 Dorion Sigil | drop it from Death Valley monsters, K172 chance | **It has a source: quests.** `WeaponQuest` (both nations, repeats after 23 hours) gives 1, `WeaponQuestMonthly` (720 hours) gives 7, the wheel quests `WheelQuest7…` give 1 (solo) or 2 (party). `ObtainBookofDorionSigil` asks for 7. The web research names the 23 hours too (F 20469, OFFICIAL). No drop is needed, and one would make a reward for 50 player kills worthless |
| 201005001 Leather Boots (+1) | "the existing upgrade" | sold by the armour merchants 7110 and 7209 in Dorion (480 gold), 8028 and 8046; the bring task itself names Marcus (7110) and Draga (7209) |
| 616600000 Sea moss, 650005040 Carrot | not in the list | also only from nodes: Dorion 6, and Dorion 10, Lunaskar 5, Protean 5, Death Valley 46 |
| 650004110 Bonito | fishing or gathering | fishing, served since Phase 4 T32 |
| 141 sponsor letters | | **252** different letters of the 33 startable quests; 141 stand in no list at all, 111 in the pools 9500 and 95001, which no monster uses |

## 3. Proposals

| Item | Proposal | Mark |
|---|---|---|
| Dorion Sigil | no drop; keep the quest rewards | client data, official text |
| Liverwort, Snail Shell | leave the nodes where the client has them; one line in the exception list until Phase 7 T11 | client data |
| the 8 herbs, shells and mushrooms of open zones | one item per turn, always (U7). Each node lists exactly one item | node: client data; chance: `guessed` |
| Potato, Tomato, Carrot | the same rule. They are ordinary cooking items, not quest items, but their nodes in Dorion, Lunaskar and Protean list exactly one item, so there is nothing to choose; only mixed nodes (Death Valley, 12 items) wait for the operator's chances | `guessed`; **T15b's rule "a quest item always gives one" should read "a node with a single item always gives it"** |
| the monster items at 50 % | keep the placeholder until the chances are set for all monsters | `guessed` (K172) |
| Skill book of the four mini bosses | section 4 | OFFICIAL |
| Necrobook, Swamp Soup and the old Dorion items | nothing; their quests stay off (section 5) | – |
| sponsor letters | nothing; the quests stay off (K230 (2)) | OFFICIAL |

## 4. The Skill Book against the official chance

| | Official (PN 9.0.4, 29 Feb 2024) | Our rows |
|---|---|---|
| Monsters | Lizardbane, Wyrmcaster, Lizardflame, Lizardblade in Death Valley | the same: 62010, 62013, 62011, 62012, one slot each, only this item |
| Chance | **15 %** | **15 %** since K236 (1) (`drop_rate` 1,500); before, the 50 % placeholder |
| With Farm premium | **30 %** | 30 %: the Farm premium's `drop_percent` is 100, and the drop code adds it as a share of the chance. **15 % becomes exactly the official 30 %**, which confirms both the premium value and the formula |
| Time between two spawns | 4 minutes | 240 s at least; at most 320 s (62010, 62012), 360 s (62013) and **14,400 s (62011)**, from the level file |
| Where | only channels Death Valley 1 and 2 | every channel: the four points stand in the ordinary spawn group |

**Decided (K236 (1)):** `content.monster_drop_slot.drop_rate` = 1,500 for the drop tables 62010 to 62013, slot 1 (migration content 0250; `ro-import copy-drops` for a new database). Four bosses every 4 minutes at 15 % give about 9 books an hour and channel; a warrior needs 295 for all skills, a mage 470. A row of its own spawn group with a channel would keep them on channels 1 and 2; the table has the column (`spawn_group.channel_number`), one channel per group.

The book's other sources have no official number: 55 dungeon monster ids (all in closed levels), and the Chests of Development, Heroes and Legends. A moderator's text says that the Chest of Legends has no Skill Book; the client's list has it. The Tome of Ability comes from Demones 98004 (Inferno Temple, closed), the same three chests, selling group 1000 and one event reward.

## 5. Items of the quests that are not offered

24 of these 100 quests have a source for everything, 15 are deliveries, 61 cannot be finished. All stay off (K219 (3)).

| Items | Why there is none | If the quest is ever wanted |
|---|---|---|
| 28 items 601000000 to 604100000 (26 old collecting quests of Dorion) | the quests name the slots of old Dorion monsters (Wasp, Fishman, Giant, Werewolf …); those slots are in no level any more. No drop list has the items | the monsters need a place first; then the slot names say which monster gives which item (`guessed` chance) |
| 609600000 Necrobook | the quests of Haddar and Hagard name the slots `Necromancer1` to `3`; monsters 11029 and 12029 "Necromancer" stand in no level, and 60014 of Death Valley does not have the book | Necromancer 60014, by its slot name in the old Death Valley, `guessed` |
| 610300000 Swamp Soup | slots `TrollBeast1` to `3`; Troll Beast 11034 and 12034 stand in no level | none |
| 650005200 Snowman (10 Christmas quests) | no list has it; monster 62002 "Snowman" has no place | with the Christmas event, Phase 7 |
| 379301000, 379302000, 379303000, 379305000 (Halloween) | dropped by Witchy 56002, Spooky 56004 and Trickster Pumpkin 56005, which have no place | with a Halloween event; the hats 805001000 to 805006000 are rewards of the same quests |
| 10 food items 614600000 to 615500000 (`HelpingHand`) | no source of any kind | none |
| 120110001 (`Buy_a_weapon`) | the item does not exist | off for good (K228 (4)) |

## 6. Sponsor letters

| Sponsor | Quests | Startable | Letters | Of these in a drop pool |
|---|---:|---:|---:|---:|
| GENCER | 7 | 6 | 42 | 18 |
| Klasgame | 7 | 7 | 56 | 24 |
| Oyuneks | 7 | 7 | 49 | 21 |
| Sonteklif | 3 | 3 | 27 | 0 |
| Vatangame | 7 | 7 | 63 | 27 |
| dnzgame | 7 | 3 | 49 | 21 |
| Yemeksepeti | 7 | 0 | 77 | 0 |

The pools (9500 and 95001) belong to no monster. The official server took all letters out of the dungeons on 19 April 2024 (PN 9.2.0), so the missing source is not a fault of our import. The 15 quests of NPC 7114 are switched off by rows (K230 (2)); the other 18 wait with the event NPC 8100. **If 8100 is switched on, those 18 become startable and impossible:** they should get off rows as well.

## 7. Every item of a startable quest

| Item | Name | Needed | Quests | Source today | Kills |
|---:|---|---:|---|---|---:|
| 120110041 | Training Sword (+1) | 1 | BuyWeaponNew | **monster:** Turtle (52001; Dorion) 0.32 %; Ragabound (52002; Dorion) 0.32 %; Rabbitus (52003; Dorion) 0.32 %; Slythertooth (52004; Dorion) 0.32 %; 2 more kinds<br>**shop:** NPC 7109, 7208, 8027, 8029, 8045, 8047 for 730 gold<br>**chest:** Wooden Chest 50 %, Silver Chest 50 % | 312 |
| 201005001 | Warrior Leather Boots (+1) | 1 | BuyArmorNew | **shop:** NPC 7110, 7209, 8028, 8046 for 480 gold |  |
| 379101000 | Narun Dust | 10 | ObtainingNarunDust | **monster:** Cave Worm (30001; Narun Tower) 50 %; Wild Shroom (30018; Narun Tower) 50 %; Cobra (30003; Narun Tower) 25 %; Red Tail (30005; Narun Tower) 25 %; 9 more kinds | 20 |
| 379102000 | Narun Stone | 10 | ObtainingNarunStone | **monster:** Cobra (30003; Narun Tower) 25 %; Red Tail (30005; Narun Tower) 25 %; Giant Spider (30011; Narun Tower) 25 %; Archfiend Skull (30019; Narun Tower) 25 %; 12 more kinds | 40 |
| 379103000 | Narun Crystal | 10 | ObtainingNarunCrystal | **monster:** Bladesmen (30004; Narun Tower) 16.66 %; Elder Skeleton (30006; Narun Tower) 16.66 %; Cerberus (30008; Narun Tower) 16.66 %; Frost Fist (30009; Narun Tower) 16.66 %; 8 more kinds | 60 |
| 379104000 | Narun Cube | 10 | CollectMaterials | **monster:** Draha (30012; Narun Tower) 16.66 %; Spiderwoman (30013; Narun Tower) 16.66 %; Gravebane (30015; Narun Tower) 16.66 %; Lava Golem (30021; Narun Tower) 16.66 %; 1 more kinds | 60 |
| 389011000 | Small health potion | 1 | BuyPotionsNew | **monster:** Cave Worm (30001; Narun Tower) 25 %; Ragabound (52002; Dorion) 25 %; Rabbitus (52003; Dorion) 25 %; Slythertooth (52004; Dorion) 25 %; 11 more kinds<br>**shop:** NPC 7111, 7210, 8031, 8049, 9031 for 200 gold<br>**craft:** SmallHealthPotion, 100 %<br>**chest:** Narun Dust 50 %, Narun Stone 50 %, Narun Crystal 50 % | 4 |
| 389017000 | Small mana potion | 1 | BuyPotionsNew | **monster:** Cave Worm (30001; Narun Tower) 25 %; Ragabound (52002; Dorion) 25 %; Rabbitus (52003; Dorion) 25 %; Slythertooth (52004; Dorion) 25 %; 11 more kinds<br>**shop:** NPC 7111, 7210, 8031, 8049, 9031 for 350 gold<br>**craft:** SmallManaPotion, 100 %<br>**chest:** Narun Dust 50 %, Narun Stone 50 %, Narun Crystal 50 % | 4 |
| 389044000 | Skill book | 2 | EnhancingAbility | **monster:** Lizardbane (62010; Death Valley) 50 %; Lizardflame (62011; Death Valley) 50 %; Lizardblade (62012; Death Valley) 50 %; Wyrmcaster (62013; Death Valley) 50 %<br>**chest:** Chest of Development 50 %, Chest of Heroes 50 %, Chest of Legends 50 % | 4 |
| 601900000 | Flask | 1 | FlasksForPotions | **monster:** Barbarian (40029; Lunaskar, Protean) 50 % | 2 |
| 604400000 | Big Flask | 1 | FlasksForPotions | **monster:** Barbarian Orc (40030; Lunaskar, Protean) 50 % | 2 |
| 604500000 | Blue Feather | 3 | ObtainingBlueFeathers | **monster:** Harpy Queen (40061; Protean) 50 % | 6 |
| 604600000 | Bug Essence | 3 | HornetEssence | **monster:** Giant Hornet (40019; Lunaskar, Protean) 50 % | 6 |
| 604700000 | Burned wood | 1 | RestoringTheNature | **monster:** Burning Treant (40043; Lunaskar, Protean) 50 % | 2 |
| 605100000 | Earth Essence | 1 | ObtainingElements | **monster:** Elemental Caster (40027; Lunaskar, Protean) 50 % | 2 |
| 605200000 | Fire Essence | 1 | ObtainingElements | **monster:** Mattas Fire Guard (40028; Lunaskar, Protean) 50 % | 2 |
| 605300000 | Flame ring | 3 | ARingWithPower | **monster:** Fiery Skeleton (40037; Lunaskar, Protean) 50 % | 6 |
| 605400000 | Flame rock piece | 3 | ObtainingFlameRockPieces | **monster:** Flame Rock (40057; Lunaskar, Protean) 50 % | 6 |
| 605500000 | Flesh | 5 | DinnerTime | **monster:** Enraged Beast (40014; Lunaskar, Protean) 50 %; Awful Beast (40018; Lunaskar, Protean) 50 %; Stenchbeast (40023; Lunaskar, Protean) 50 % | 10 |
| 605600000 | Frost amulet | 5 | CollectingFrostAmulets | **monster:** Frost Soldier (40031; Lunaskar, Protean) 50 %; Frost Warrior (40033; Lunaskar, Protean) 50 %; Frost Knight (40034; Lunaskar, Protean) 50 %; Frost Guard (40035; Lunaskar, Protean) 50 % | 10 |
| 605900000 | Gold bag | 5 | ShiningGold | **monster:** Goblin (40015; Lunaskar, Protean) 50 %; Furious Goblin (40016; Lunaskar, Protean) 50 %; Goblin Warrior (40017; Lunaskar, Protean) 50 %; Shaman Goblin (40020; Lunaskar, Protean) 50 % | 10 |
| 606100000 | Hair | 3 | GeorgeousHair | **monster:** Gorgon (40045; Lunaskar, Protean) 50 %; Snake Queen (40050; Lunaskar, Protean) 50 % | 6 |
| 606200000 | Harpy foot | 5 | UnluckyMe | **monster:** Harpy (40056; Lunaskar, Protean) 50 %; Scavenging Harpy (40058; Lunaskar, Protean) 50 %; Ravenous Harpy (40060; Lunaskar, Protean) 50 % | 10 |
| 606300000 | Huge mace | 3 | BlacksmithsRequest | **monster:** Cyclops (40048; Lunaskar, Protean) 50 %; Dread Cyclops (40049; Lunaskar, Protean) 50 % | 6 |
| 606700000 | Orc token | 20 | CollectingOrcTokens | **monster:** Stalker (40038; Lunaskar, Protean) 50 %; Bandit Mage (40039; Lunaskar, Protean) 50 %; Orlaith (40040; Lunaskar, Protean) 50 %; Beastman Mage (40041; Lunaskar, Protean) 50 %; 2 more kinds | 40 |
| 606900000 | Poisonous bone | 3 | MoreAntidote | **monster:** Poisonous Skeleton (40032; Lunaskar, Protean) 50 % | 6 |
| 607000000 | Poisonous rock piece | 3 | ObtainingPoisonousRockPieces | **monster:** Poisonous Rock (40054; Lunaskar, Protean) 50 % | 6 |
| 607100000 | Poisonous Scorpion tail | 3 | PreparingAntidote | **monster:** Poisonous Scorpion (40005; Lunaskar, Protean) 50 % | 6 |
| 607200000 | Pork rib | 3 | WereHavingAFeast | **monster:** Mad Pig (40012; Lunaskar, Protean) 50 % | 6 |
| 607400000 | Purple sash | 5 | MythicSash | **monster:** Oracle (40047; Lunaskar, Protean) 50 % | 10 |
| 607500000 | Raw fabric | 5 | ObtainingFabrics | **monster:** Troll (40001; Lunaskar, Protean) 50 %; Elder Troll (40002; Lunaskar, Protean) 50 %; Troll Chieftain (40004; Lunaskar, Protean) 50 % | 10 |
| 607600000 | Red claw | 3 | IngredientForTheMeal | **monster:** Angry Crab (40022; Lunaskar, Protean) 50 % | 6 |
| 607900000 | Skull | 10 | TradingForGoods | **monster:** Saboteur (40046; Lunaskar, Protean) 50 %; Dire Troll (40051; Lunaskar, Protean) 50 %; Fat Ogre (40053; Lunaskar, Protean) 50 % | 20 |
| 608000000 | Soothsayers Red sash | 3 | TrueMythicSash | **monster:** Soothsayer (40059; Lunaskar, Protean) 50 %; Soothsayer (60020; Death Valley) 50 % | 6 |
| 608200000 | Tail of Helldog | 3 | ObtainingCerberusTails | **monster:** Cerberus (40064; Lunaskar) 50 % | 6 |
| 608400000 | Water Essence | 1 | ObtainingElements | **monster:** Mattas Ice Guard (40026; Lunaskar, Protean) 50 % | 2 |
| 608500000 | Wood piece | 1 | RestoringTheNature | **monster:** Treant (40036; Lunaskar, Protean) 50 % | 2 |
| 608700000 | Ancient writings | 1 | ObtainAncientWritings | **monster:** Archdemon (70008; Haddar, Hagard) 50 % | 2 |
| 608800000 | Bat wing | 5 | ObtainBatWings | **monster:** Vampiric Bat (70014; Haddar, Hagard) 50 % | 10 |
| 608900000 | Book of Corruption | 1 | ObtainBookofCorruption | **monster:** Undead King (70010; Haddar, Hagard) 50 % | 2 |
| 609200000 | Devil whip | 3 | ObtainDevilWhips | **monster:** Archdemon (60018; Death Valley) 50 %; Archdemon (70008; Haddar, Hagard) 50 % | 6 |
| 609300000 | Gravestone | 5 | ObtainGravestones | **monster:** Graveguard (70017; Haddar, Hagard) 50 % | 10 |
| 609400000 | Lizardman head | 5 | ObtainLizardmanHeads | **monster:** Lizardman (70020; Haddar, Hagard) 50 % | 10 |
| 609500000 | Lost eye | 1 | ObtainLostEyes | **monster:** Dread Servant (70018; Haddar, Hagard) 50 % | 2 |
| 609800000 | Rag | 5 | ObtainRags | **monster:** Overseer (70007; Haddar, Hagard) 50 % | 10 |
| 609900000 | Red feather | 5 | ObtainRedFeathers | **monster:** Crimson Harpie (70004; Haddar, Hagard) 50 % | 10 |
| 610000000 | Runic stone | 5 | ObtainRunicStones | **monster:** Runic Golem (70019; Haddar, Hagard) 50 % | 10 |
| 610100000 | Skullhorn | 5 | ObtainSkullhorns | **monster:** Gravecrawler (70016; Haddar, Hagard) 50 % | 10 |
| 610200000 | Sting | 5 | ObtainStings | **monster:** Stinger (70015; Haddar, Hagard) 50 % | 10 |
| 610400000 | Waist band | 5 | ObtainWaistBands | **monster:** Black Mummy (70006; Haddar, Hagard) 50 % | 10 |
| 610500000 | Bat wing | 5 | ObtainBatwing | **monster:** Chupabat (30017; Narun Tower) 50 % | 10 |
| 610600000 | Blue earring | 5 | ObtainBlueearring | **monster:** Frost Fist (30009; Narun Tower) 50 % | 10 |
| 610700000 | Dragon skull | 1 | ObtainDragonskull | **monster:** Draha (30012; Narun Tower) 50 % | 2 |
| 610800000 | Fiery ring | 5 | ObtainFlamering | **monster:** Lava Golem (30021; Narun Tower) 50 % | 10 |
| 610900000 | Larva | 5 | ObtainLarva | **monster:** Cave Worm (30001; Narun Tower) 50 % | 10 |
| 611000000 | Red earring | 5 | ObtainRedearring | **monster:** Fire Fist (30014; Narun Tower) 50 % | 10 |
| 611100000 | Skull wing | 5 | ObtainSkullwing | **monster:** Archfiend Skull (30019; Narun Tower) 50 % | 10 |
| 611200000 | Spider leg | 5 | ObtainSpiderleg | **monster:** Giant Spider (30011; Narun Tower) 50 % | 10 |
| 611300000 | Spiderqueens leg | 1 | ObtainQueensleg | **monster:** Spiderwoman (30013; Narun Tower) 50 % | 2 |
| 611400000 | Void stone | 5 | ObtainVoidstones | **monster:** Void Golem (30016; Narun Tower) 50 % | 10 |
| 611500000 | Wild mushroom | 5 | ObtainWildmushroom | **monster:** Wild Shroom (30018; Narun Tower) 50 % | 10 |
| 613700000 | Orc Commanders Helmet | 1 | ObtainOrcCommandersHelmet | **monster:** Orc Commander (70027; Haddar, Hagard) 50 % | 2 |
| 613800000 | Dragons Egg | 1 | ObtainDragonsEgg | **monster:** Bone Dragon (70026; Haddar, Hagard) 50 % | 2 |
| 613900000 | Undeadlords Staff | 1 | ObtainUndeadlordsStaff | **monster:** Lord of the Undead (70025; Haddar, Hagard) 50 % | 2 |
| 614000000 | Bloodspillers Axe | 1 | ObtainBloodspillersAxe | **monster:** Bloodspiller (70024; Haddar, Hagard) 50 % | 2 |
| 614100000 | Hellfires Sword | 1 | ObtainHellfiresSword | **monster:** Hellfire (70023; Haddar, Hagard) 50 % | 2 |
| 614200000 | Aarvad Essence | 10 | CrystalQuarry, ForgingtheTrail, GlimmerwingRelics and 9 more | **monster:** Turtle (52001; Dorion) 50 %; Ragabound (52002; Dorion) 50 %; Rabbitus (52003; Dorion) 50 %; Slythertooth (52004; Dorion) 50 %; 19 more kinds | 20 |
| 616100000 | Chanterelle Mushroom | 4 | DeliciousMushrooms | **gathering:** Narungard 5 nodes; not served yet (T15b) |  |
| 616200000 | Desert Marigold | 2 | CollectingMaterialsII | **gathering:** Haddar 5, Hagard 5 nodes; not served yet (T15b) |  |
| 616300000 | Dorion Sea Shell | 1 | CollectingMaterialsI | **gathering:** Dorion 6 nodes; not served yet (T15b) |  |
| 616400000 | Liverwort | 1 | CollectingMaterialsI | **none** |  |
| 616500000 | Peppermint | 2 | CollectingMaterialsII | **gathering:** Death Valley 45, Haddar 5, Hagard 5 nodes; not served yet (T15b) |  |
| 616600000 | Sea moss | 5 | CollectingMaterialsI | **gathering:** Dorion 6 nodes; not served yet (T15b) |  |
| 616800000 | Snail Shell | 1 | CollectingMaterialsI | **none** |  |
| 616900000 | Thyme | 2 | CollectingMaterialsII | **gathering:** Haddar 5, Hagard 5 nodes; not served yet (T15b) |  |
| 617000000 | Turmeric | 2 | CollectingMaterialsII | **gathering:** Haddar 5, Hagard 5 nodes; not served yet (T15b) |  |
| 650004110 | Bonito | 1 | SteamedBonito | **fishing:** share of the area's list: Death Valley 3 to 6.4 %, Haddar 33.3 %, Hagard 33.3 %, Lunaskar 15.2 %, Protean 15.2 % |  |
| 650005020 | Potato | 2 | ChickenwithVegetables, SteamedBonito | **gathering:** Death Valley 1, Dorion 15, Lunaskar 10, Protean 10 nodes; not served yet (T15b) |  |
| 650005030 | Tomato | 2 | ChickenwithVegetables, MeatwithVegetables | **gathering:** Death Valley 1, Dorion 15, Lunaskar 10, Protean 10 nodes; not served yet (T15b) |  |
| 650005040 | Carrot | 2 | MeatwithVegetables | **gathering:** Death Valley 46, Dorion 10, Lunaskar 5, Protean 5 nodes; not served yet (T15b) |  |
| 650006320 | Raw Chicken | 1 | ChickenwithVegetables | **monster:** Chicken (55006; Lunaskar, Protean) 50 %<br>**chest:** Wooden Chest 50 %, Silver Chest 50 % | 2 |
| 650008010 | Meat | 1 | MeatwithVegetables | **monster:** Bear (55003; Haddar, Hagard) 100 %; Wolf (55001; Haddar, Hagard, Lunaskar, Protean) 100 %; Zebra (55002; Haddar, Hagard, Lunaskar, Protean) 100 %; Elephant (55004; Haddar, Hagard) 100 %; 4 more kinds<br>**gathering:** Death Valley 60, Dorion 56, Haddar 48, Hagard 48, Lunaskar 58, Protean 58 nodes; not served yet (T15b)<br>**chest:** Wooden Chest 50 %, Silver Chest 50 % | 1 |
| 910253000 | Dorion Sigil | 7 | ObtainBookofDorionSigil | **quest reward:** WeaponQuest, WeaponQuestMonthly, WheelQuest7Lunaskar, WheelQuest7Protean |  |

## 8. Every other item of a quest that is not offered

| Item | Name | Needed | Quests | Source today | Kills |
|---:|---|---:|---|---|---:|
| 120110001 | ?? | 1 | Buy_a_weapon | **none** |  |
| 120110042 | Training Sword (+2) | 1 | Upgrade, Upgrade_an_item | **monster:** Turtle (52001; Dorion) 0.32 %; Ragabound (52002; Dorion) 0.32 %; Rabbitus (52003; Dorion) 0.32 %; Slythertooth (52004; Dorion) 0.32 %; 2 more kinds | 312 |
| 201001001 | Warrior Leather Vest (+1) | 1 | Buy_a_armor | **shop:** NPC 7110, 7209, 8028, 8046 for 800 gold |  |
| 370004000 | Adrenaline Potion | 1 | BuyCubes | **monster:** Manticlaw (61001; Death Valley) 50 %; Tyrant (70001; Haddar, Hagard) 50 %; Troll (40001; Lunaskar, Protean) 8.33 %; Elder Troll (40002; Lunaskar, Protean) 8.33 %; 58 more kinds<br>**shop:** NPC 7111, 7210, 8031, 8049, 9031 for 880 gold | 2 |
| 370007000 | Shuriken | 1 | BuyCubes | **monster:** Troll (40001; Lunaskar, Protean) 8.33 %; Elder Troll (40002; Lunaskar, Protean) 8.33 %; Croco (40003; Lunaskar, Protean) 8.33 %; Troll Chieftain (40004; Lunaskar, Protean) 8.33 %; 56 more kinds<br>**shop:** NPC 7112, 7211, 8030, 8048, 8132, 9030 for 2,500 gold<br>**chest:** Narun Dust 50 %, Narun Stone 50 %, Narun Crystal 50 % and 1 more | 12 |
| 379006000 | Resurrection Cube | 1 | BuyCubes | **monster:** Black Mummy (60009; Arden Valley, Death Valley) 50 %; Diviner (60010; Arden Valley, Death Valley) 50 %; Necromancer (60014; Death Valley) 50 %; Black Mummy (70006; Haddar, Hagard) 50 %; 63 more kinds<br>**shop:** NPC 7112, 7211, 8030, 8048, 8132, 9030 for 24,000 gold<br>**chest:** Narun Dust 50 %, Narun Stone 50 %, Narun Crystal 50 % and 1 more | 2 |
| 379301000 | Witch Hat (Dark Blue) | 100 | WitchHatDarkBlue | **none** |  |
| 379302000 | Witch Hat (Pink) | 100 | WitchHatPink | **none** |  |
| 379303000 | Trickster Hat | 100 | TricksterHat | **none** |  |
| 379305000 | Collectible Pumpkin | 100 | PumpkinHead, PumpkinHeadDarkBlue, PumpkinHeadPink | **none** |  |
| 389038000 | Fire Resistance Potion | 1 | BuyCubes | **craft:** FireResistancePotion, 20 %<br>**chest:** Wooden Chest 50 %, Silver Chest 50 % |  |
| 389039000 | Ice Resistance Potion | 1 | BuyCubes | **craft:** IceResistancePotion, 20 %<br>**chest:** Wooden Chest 50 %, Silver Chest 50 % |  |
| 389040000 | Lightning Resistance Potion | 1 | BuyCubes | **craft:** LightningResistancePotion, 30 %<br>**chest:** Wooden Chest 50 %, Silver Chest 50 % |  |
| 389043000 | Stone | 1 | Buy_Supplies | **shop:** NPC 7112, 7211, 8030, 8048, 8132, 9030 for 2 gold<br>**gathering:** Dorion 40 nodes; not served yet (T15b)<br>**chest:** Narun Dust 50 %, Narun Stone 50 % |  |
| 391010000 | Arrow | 1 | BuyCubes, Buy_Supplies | **monster:** Troll (40001; Lunaskar, Protean) 8.33 %; Elder Troll (40002; Lunaskar, Protean) 8.33 %; Croco (40003; Lunaskar, Protean) 8.33 %; Troll Chieftain (40004; Lunaskar, Protean) 8.33 %; 56 more kinds<br>**shop:** NPC 7112, 7211, 8030, 8048, 8132, 9030 for 2 gold<br>**chest:** Narun Dust 50 %, Narun Stone 50 % | 12 |
| 601000000 | Amphibian toenail | 5 | Amphibiantoenail | **none** |  |
| 601100000 | Bone necklace | 2 | BoneNecklace | **none** |  |
| 601200000 | Broken sword | 3 | BrokenSword | **none** |  |
| 601300000 | Brown fur | 3 | furs | **none** |  |
| 601500000 | Cheese | 3 | Cheese | **none** |  |
| 601600000 | Crabbion leg piece | 3 | Crabbionlegpiece | **none** |  |
| 601700000 | Piece of cloth | 5 | Clothpiece | **none** |  |
| 601800000 | Fishbone | 3 | Fishbone | **none** |  |
| 602000000 | Iron mace | 1 | ZombiesWeapons | **none** |  |
| 602200000 | Mace piece | 5 | Macepiece | **none** |  |
| 602400000 | Mushroom | 3 | Mushroom | **none** |  |
| 602500000 | Mushroom essence | 3 | Mushroom_essence | **none** |  |
| 602600000 | Needle | 3 | Needle | **none** |  |
| 602700000 | Paw | 5 | Paw | **none** |  |
| 602800000 | Scorpion claw | 5 | Scorpionclaw | **none** |  |
| 602900000 | Skull wing | 10 | Skullwings | **none** |  |
| 603000000 | Slime | 3 | Slime | **none** |  |
| 603100000 | Spider web | 3 | Spiderweb | **none** |  |
| 603200000 | Stick | 3 | Stick | **none** |  |
| 603300000 | Stinky shell | 5 | StinkyShell | **none** |  |
| 603400000 | Stomach | 5 | Stomach | **none** |  |
| 603500000 | Tooth | 3 | Gianttooth | **none** |  |
| 603600000 | Troll finger | 3 | TrollFinger | **none** |  |
| 603700000 | Werewolf nails | 3 | Werewolfnails | **none** |  |
| 603800000 | White fur | 5 | furs | **none** |  |
| 603900000 | Wild frog skin | 4 | Wildfrogskin | **none** |  |
| 604000000 | Zombie Axe | 1 | ZombiesWeapons | **none** |  |
| 604100000 | Liver | 3 | Liver | **none** |  |
| 609000000 | Brain | 5 | ObtainBrains | **monster:** Ogre (70021; Haddar, Hagard) 50 % | 10 |
| 609100000 | Death note | 3 | ObtainDeathNotes | **monster:** Deathlord (60017; Death Valley) 50 % | 6 |
| 609600000 | Necrobook | 5 | ObtainNecrobooks | **none** |  |
| 609700000 | Nose ring | 5 | ObtainNoseRings | **monster:** Gloomgong (70009; Haddar, Hagard) 50 % | 10 |
| 610300000 | Swamp Soup | 5 | ObtainSwampSoups | **none** |  |
| 614600000 | Beans (Fasulye) | 1 | HelpingHand | **none** |  |
| 614700000 | Chickpea (Nohut) | 1 | HelpingHand | **none** |  |
| 614800000 | Flour (Un) | 1 | HelpingHand | **none** |  |
| 614900000 | Olive (Zeytin) | 1 | HelpingHand | **none** |  |
| 615000000 | Rice (Pirinç) | 1 | HelpingHand | **none** |  |
| 615100000 | Salt (Tuz) | 1 | HelpingHand | **none** |  |
| 615200000 | Sugar (Şeker) | 1 | HelpingHand | **none** |  |
| 615300000 | Tea (Çay) | 1 | HelpingHand | **none** |  |
| 615400000 | Tomato Paste (Salça) | 1 | HelpingHand | **none** |  |
| 615500000 | Pasta (Makarna) | 1 | HelpingHand | **none** |  |
| 650005200 | Snowman | 40 | Dino, HPIncreaseScroll, PhysicalDefenseIncreaseScroll and 7 more | **none** |  |
| 650007010 | Worm | 1 | Buy_Supplies | **shop:** NPC 7112, 7211, 8030, 8048, 8132, 9030 for 100 gold<br>**gathering:** Death Valley 30, Dorion 40, Haddar 20, Hagard 20, Lunaskar 30, Protean 30 nodes; not served yet (T15b) |  |
| 805001000 | Witch Hat (Dark Green) | 1 | PumpkinHeadDarkBlue | **none** |  |
| 805002000 | Witch Hat (Pink) | 1 | PumpkinHeadPink | **none** |  |
| 805003000 | Trickster Hat | 1 | PumpkinHead | **none** |  |
| 805004000 | Pumpkin Head (Dark Green) | 1 | PumpkinHammer | **none** |  |
| 805005000 | Pumpkin Head (Pink) | 1 | PumpkinHammer | **none** |  |
| 805006000 | Pumpkin Head | 1 | PumpkinHammer | **none** |  |

## 9. Delivery items, given at the accept

| Item | Name | Quests |
|---:|---|---|
| 910242000 | Deliver the message 2 [Dorion] | PetQuest, ScrollQuest |
| 910245000 | Alexias Request | QuestEna |
| 910246000 | Popinas Request | QuestAiden |
| 910247000 | Enas Request | QuestPopina |
| 910248000 | Ramas Request | QuestAlexia |
| 910249000 | Millas Request | QuestMilla |
| 910250000 | Magnids Request | QuestMagnid |
| 910251000 | Vanessas Request | QuestVanessa |
| 910252000 | Bogars Request | QuestBogar |
| 910341000 | Visit Armor Merchant | ArmsandArmors, ForgeoftheHorde |
| 910342000 | Visit Weapon Merchant and get your weapon. | ForgedFury, SteelandValor |
| 910343000 | Visit the Potion Merchant and acquire healing and mana potions | BloodandBrews, ElixirsofResilience |
| 910344000 | Return to the Guard Captain to report your readiness for the challenges that lie ahead. | VisitThroktheMiner, YoureAllSet |
| 910345000 | Approach the Human Champion in the heart of the camp to continue your journey. | ChampionsAscent, PathtotheChief |
| 910346000 | Find the guard outside of the camp to begin your journey. | StrengthinShadows, TrialoftheValiant |
| 910347000 | Talk to Agatha | Welcome |
| 910348000 | Haldun [Quest] | TheWanderingGuide |
| 910349000 | Return to the Champion | HomewardMarchProtean |
| 910350000 | Return to the Chief | HomewardMarchLunaskar |
| 998010000 | Deliver the message [For the Kingdom 3] | ForThePeaceOfTheKingdom |
