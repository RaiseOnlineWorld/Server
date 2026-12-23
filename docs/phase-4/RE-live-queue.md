# RE work list: the open game client first, then the research for Phases 5 to 8

Written 2026-12-20 on the user's order: every open question that the RE peer can answer, one after the other. Part A needs the running client and goes first, while the user is in the game. Parts B to E need no game.

## Rules

- **Only the client that is connected to our local server.** Check the connections before the first read and after every reconnect. Never read a client on the official server.
- **Reading only.** Anything that writes, calls, hooks or traces needs the user's own yes in the peer's session, for each case. Nothing is injected by the peer.
- A value is written down with its address or bytecode offset and one of: verified, observed, guessed. A question that cannot be answered gets one line that says what would answer it.
- No player name, account, address of the official server or key in any note (K125, K156, R-SEC-1).
- Answers go to the named document on `phase-4/re`, one commit per group (A1 to A4, A5, and so on), with a message to the controller for A1 and for anything that contradicts the code. Merge `phase-4-item` first.
- What the user has to do in the game (stand still, cast, equip) is asked in the peer's session, in Turkish, one step at a time. Items for a test can be given by the controller: say which.

## A. With the open client

| Id | Question | Goes to |
|---|---|---|
| A1 | **Why the character cannot sit (first).** On the own pawn, standing still: `CharacterMovement.Velocity` (three components, full precision), `MovementMode` and `CustomMovementMode`, `MoveSkillLocked`, `LockSkillID`, `m_bResHpType`, `isCloseOturma`, `IsMount`, `SitTimeWait`, `isDead3()`, the water state, and which widget has the focus. Once after a fresh entry, once after C was pressed, then after a town return, after `Vanish` and after some arrows. The running server (d9839b10) does not replicate the stance yet; the new one will. | `re-combat.md`, Q-SIT |
| A2 | **Anvils** (K197): every live actor of class `Bp_Anvil_C` or a subclass with level, name and position, in Lunaskar now, and in Protean and Dorion when the user goes there | `docs/data/tables/map_anvil.md` 1c |
| A3 | **Stats against the server** (Tasks 12, 14 and 23): the pawn's own maximum HP and MP, attack, defence, weight (`+0x130C`), resistances, gear score and the byte `+0x1604` (a second HP cap of 14300) with what the character wears now; again with one piece less. The controller compares them with the server's numbers | `re-sets-runes.md` |
| A4 | **Speed:** the stamp `+0x1038` (20 s) and how `+0x101c` scales `MaxWalkSpeed`, with one buff active and after its end (G-P3-14) | `re-combat.md` |
| A5 | **Premium:** `PremiumInfoAllDB`, `PremiumInfoEx`, the active kind and the auction listing limit the client works out while a Complete premium is active (G-P4-51) | `re-premium.md` |
| A6 | **`MagicSendType` per skill** (RE-20, G-P3-146): where the loaded skill rows keep it; export the column if it exists | `re-combat.md` |
| A7 | **Awake level** (G-P4-70): the rows of `DT_PlayerAwakening` as loaded, `MaxAwakeLevel`, the item 900010000 "Level Up" | `re-item-services.md` |
| A8 | **Mounts and pets** (Task 13): the loaded classes of mounts and pets, their components and replicated properties (`read_class`), `IsMount`, the mount's movement component values, the pet's loot and follow parameters | `re-mount-pet.md` |
| A9 | **Equipment slots** (G-P3-66): `EquipmentArray[14..=39]` after the user wears one item of a kind (tools 150 to 157, the codes 121 to 125, one costume of each code). Say which item numbers are needed | `docs/phase-3/task-e2e-a-shop-inventory-equip.md` |
| A10 | **Class defaults:** `Default__DropBox_C` (G-P3-37: cull distance, update rate, priority), the same for the mount, pet, dropped box, quest, dungeon and event actors that later phases open; `InitNpcClinet.BoxDropType` by `read_function_props` (G-P3-19) | `re-class-defaults.md` (new) |
| A11 | **Parameter enums:** `read_function_props` for every RPC of the matrix in phases 5, 6 and 7 whose parameter is a plain byte or integer with a closed set of values: is an enum bound, and which | `re-rpc-enums.md` (new) |

## B. Phase 4, static

| Id | Question | Goes to |
|---|---|---|
| B1 | **Dismount and mount** (Q13-1, Q13-2): from `MountButtonPress` of the controller and the `Mount_Pets` widget to the record that is really sent, for mounting, dismounting, summoning and dismissing a pet; the s2c handlers that answer; expiry, damage, zone change. No hook | `re-mount-pet.md` |
| B2 | **The type-6 transform** (Q13-4, G-P3-18) | `re-mount-pet.md` |
| B3 | **Trade:** the native `ExchangeAgree` and `ExchangeDecide` bodies if they are in the client (who waits for whom, the order of the hand-over, distance, what cancels), the `Type` value in the partner's `OnExchangeDecideClinetSend`, flags that may not be offered | `re-player-trade.md` |
| B4 | **An expired rune** (G-P4-25): how the tooltip and the socket window read `RuinExpirationTime` (unit), and what they show for an empty, an open and an ended socket | `re-sets-runes.md` |
| B5 | **Awake level:** the window's bytecode: which requirement it hides, what it sends, what each answer does | `re-item-services.md` |
| B6 | **Type-4 buffs 10, 11 and 16** (G-P3-112): the two reads contradict each other; settle it on the native apply | `re-combat.md` |
| B7 | **The revive scroll** (RE-17) by bytecode instead of a trace: who calls `RecoveryIsInitItemRecovery`, and which record follows | `re-combat.md` |
| B8 | **Ranged monster swings** (RE-19, G-P3-145): `OnAIPerformRangedAttack`, the `montage_type` and the index of s2c 0x26; `IsNpcSleep` (G-P3-45) | `re-combat.md` |
| B9 | **Premium calls** (G-P4-52): the four coupon items (kind, hours), `ClientUpdatePremiumInfoNotice`, the web shop calls (`ServerSendWebShop`, `ClinetSendWebShop`, `ServerPremiumReloadShop`) and the URL or parameters the client opens its shop with; needed for our own web shop | `re-premium.md` |
| B10 | **Appearance calls the client sends at every entry and nobody answers:** `ServerHideHelmet`, `HelmetHidingEquip_Server`, `ServerhideWing`, `ChangeCapeSkinBonusType`, `ServerGetStatus`, `ClientExternalBonusInfo`: meaning, answer, what observers get | `re-appearance.md` (new) |

## C. Phase 5: quests and NPC dialogue (39 records)

Order of the records from talking to an NPC to the reward, the fields without a meaning, the client's own checks, the answer it waits for: accept, progress (kill, collect, talk, skill quest), turn in, abandon; random dynamic quests; the collection race; the quest teleport. Where the texts, conditions and rewards live in the client data, and which of them are not in our snapshot. → `docs/phase-5/re-quests.md`.

## D. Phase 6: party, clan, friends, market (171 records)

1. **Party:** invite, accept, refuse, leave, kick, leader, loot mode and roll, the experience share, the member frames, the party skill depot, party search, the damage meter. The 0x27 sub-opcodes marked guessed first.
2. **Clan:** creation, grades, invitation, assistants, donation, notice, bonuses, name change; the Socket.IO clan records marked observed.
3. **Friends** and whispers; player ranking.
4. **Stall and auction house:** setting up, preview, buying, the offline stall, orders, limits and fees; distance and zone rules; the market messages of the chat service.

→ `docs/phase-6/re-party.md`, `re-clan.md`, `re-friends.md`, `re-market.md`.

## E. Phases 7 and 8

1. **Events, dungeons, PvP** (123 records): registration and entry, the event map and the timers, score updates, the command-mode duel, anger gauge, dungeon reset and entry limits, castle war, the daily sign-in, bingo, the spin board, the lucky draw with the sub-event service. → `docs/phase-7/re-events.md`, `re-dungeons.md`, `re-pvp.md`, `re-daily.md`.
2. **The special skill area** (G-P3-34): the spline of `BP_SpecialSkillArea_C_1` in L_CastleDefenceWar. → `docs/phase-7/re-pvp.md`.
3. **GM calls** whose meaning is read from the name only (G-P8-21), from the panel's bytecode. → `docs/phase-8/re-gm.md`.
4. **The upgrade captcha and the rare-item announcement** (G-P4-62). → `re-upgrade.md`.

For C to E a record is done when each of its fields has a meaning with evidence, its direction and order are known, and the client's checks and answers are named. Nothing of these phases is coded before the user opens the phase.

## Part F — every open RE item (2026-12-22)

Collected from the knowledge graph and the open gap rows it points to. A row may already be answered in a later note: then name the note, and the gap row is closed. Status goes into `RE-live-queue-status.md` under the same id.

### Static, no client needed

| Id | Rows | Question |
|---|---|---|
| F1 | all phases | Finish the scan of official server bodies in the cooked Blueprints (`re-blueprint-server-bodies.md`): party, friends, stall and auction, events, daily, dungeons, PvP, GM. Quests and clan are done |
| F2 | G-P4-83 | The pet on the client: who calls `OnSpawnPetActor`, and from which record |
| F3 | G-P4-84 | `CharacterAnimals.Level`, `Type`, `Flag` and `ClientUpdateAnimal.isfind`: what the `Mount_Pets` window and the handler `0x1455125E0` do with them |
| F4 | G-P4-85 | The emote items of `Kind` 223: what they become when registered |
| F5 | G-P4-91 | `HideWingClient`: how the mirror's int becomes `IsWingsHiddden` |
| F6 | G-P4-89, G-P3-120 | `CanCheckForLoot` (+13328); the FText form of `LootError` |
| F7 | G-P4-52 | The four premium coupons: kind and duration of each; what triggers `ClientUpdatePremiumInfoNotice` |
| F8 | K208 | The Battle Point price: tables, string tables, quests, server bodies |
| F9 | A7, B6a | The real body of `Server_UpgradeAwakeLevel` (controller vtable +0xFF8) |
| F10 | B3 | `ExchangeAgree`, `ExchangeDecide`: bodies, and the `Type` the partner gets |
| F11 | G-P3-29, G-P3-124 | Who sets item flag 18 in the client; does any request drop or destroy an item on the ground |
| F12 | G-P3-101, G-P3-102, G-P3-110 | The client's handlers of `SendMyInfo` and `SendSkillPoint`; the scheduled point resets; the saved-magic calls |
| F13 | G-P3-111, G-P3-112 | Where the attack buff enters the attack; the type-4 buff kinds without an input |
| F14 | G-P3-32, G-P3-146 | Cast modes 3 and 4 of c2s 0x19; the Location vector per skill (`MagicSendType`) |
| F15 | G-P3-45, monster AI | `RemoteViewPitch16`; `agrry_mode` and the `agree_*` values |
| F16 | G-P2-18, G-P2-19, G-P2-31 | Mana of other players; the angular velocity form of 0x02; net indices 12 and 216 |
| F17 | G-P4-62, G-P4-79, G-P4-87 | The upgrade captcha and the rare-result notice; the trade refusal during a duel or an event; `MAPTYPE MOUNTRACE` |
| F18 | Phase 5, K210 | The quest server side still open (`re-quests.md`); the rune socket's three 0x40 bytes and the choice of the bonus |
| F19 | Phase 7 | The spline points of `BP_SpecialSkillArea_C` from the cooked level |
| F20 | G-P8-21 | GM parameters known only by name (`isSummon`, `ShowTopNotice`, `ForceKill`, `AllSsid`, the beacon replies) |

### With the client on our local server

| Id | Rows | Read |
|---|---|---|
| L1 | G-P4-83 | The pet cast, with the watch in place before the user casts. Say "ready" first |
| L2 | G-P3-66 | `EquipmentArray[14..39]` while the user wears one item of each kind |
| L3 | T35 | Where `AutoLootSettings` is held and its values; which socket the costume rune uses |
| L4 | G-P3-19 | The enum pointer of `InitNpcClinet.BoxDropType` |
| L5 | G-P3-134 | `RecoveryIsInitItemRecovery` when the revive scroll is used |
| L6 | T28 | The web shop page in the in-game browser, once our shop runs |

### Only an official capture answers these (the user, not the peer)

Upgrade attempts, a pet summon, a rune's expiry, an awakening, the ranged monster montage (G-P3-145), the anger gauge during a castle war, the meaning of most of the 359 guessed RPC parameters.
