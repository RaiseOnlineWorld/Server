# Live reads for the RE peer: the complete open list (2026-12-22)

This list replaces the open parts of `RE-live-queue.md` and of the "FINAL live list" in `RE-live-queue-status.md`. Everything here needs the running client; what static work can answer is not listed. Sources: the gap lists, `guessed-values.md`, the plans of Phases 4 to 8 and the task reports.

## Rules

- Only a client that is connected to **our own local server**. Never read a session of the official game (EAC).
- Read only. A write, a hook, a grant or an invoke needs the user's own yes for that case.
- No player names, ids, addresses or keys in a note.
- Say "ready" before an item that needs an action of the user, and say in one line what to do.
- Report each item on its own as soon as it is done; a value that was not there is an answer too.

## A. The user only stands in the game (one sitting, in this order)

**State 2026-12-22:** A1 to A10 are answered (`RE-live-results.md`): A1 without the client, A9 waits for a capture, the reader of A10 moved to B12. New first read of the next sitting: **A11**, `AllZoneInfoArray` (`+0xC90`), every zone with its number.

| # | Read | Unblocks |
|---|---|---|
| A1 | The class net field tables of `ModularPlayerCharacter_C`, `SocialSystemComponent_C`, `NPC_C`, `MMOPlayerController_C`, `MMOPlayerState_C`, `MMOOnlineBeaconClient`: index and name of every net function. About 359 catalog indices are `guessed` | the catalog; G-P2-31 (`ClientSetLocation` 12, `MulticastResetLocation` 216) |
| A2 | `Default__DropBox_C`: `NetCullDistanceSquared`, `NetUpdateFrequency`, `MinNetUpdateFrequency`, `NetPriority` (RE8-10) | G-P3-35, G-P3-37 |
| A3 | The pawn's movement defaults: jump height (`JumpZVelocity`), `GravityScale` and the world's gravity, fall limits, walkable slope, step height; `syncAngularVelocity` and `isAngularVelocityCompressed` of SmoothSync (RE8-9) | G-P2-19, the height rule of Phase 8 T18 |
| A4 | Pawn `+0x14D4`, `+0x14D8`, `+0x14E4`: values at rest, and their writers (RE8-24) | G-P3-75 |
| A5 | The two unnamed bytes of the client's shop checks: values and writers (RE8-26 (d)) | G-P3-55 |
| A6 | `PlayerControllerNative` vtable slots `+0xFF8` (`Server_UpgradeAwakeLevel`), `+0x1088` (the sign-in reward's hours), `+0xFA0` of the pawn (`CanAttack`), SocialSystem `+0x838` (animal exchange): resolve them from the instance's vtable | awakening, sign-in rewards, attack while mounted, the pet |
| A7 | The parameter types of the RPCs of Phases 5 to 7 that carry a closed byte or int (`read_function_props`); `EShoutItemInfoType` (values 0 to 9 live, the catalog stops at 6) | G-P4-172, the Phase 5 to 7 catalogs |
| A8 | `QuestTaskStatus`, `NewQuestDurum` and the accepted-quest record: `read_class` with offsets and widths | Phase 5, the first quest records |
| A9 | The GM panel's reward types (`Server_GmGiveRewardEx.iRewardType`) and their meaning (RE8-26 (a)) | Phase 8 T21 |
| A10 | The reader of the cape's bonus source (0 item, 1 skin, 2 king) (RE8-26 (c)) | G-P4-90 |

## B. The user does one thing, the peer watches

| # | The user does | Read | Unblocks |
|---|---|---|---|
| B1 | casts the registered pet's skill from the bar | which record or function starts `OnSpawnPetActor`, whether `Pet_C` exists afterwards, its owner, location and why it is not visible (RE8-23) | **G-P4-83: the pet, its following and its loot runs** |
| B2 | presses C to sit, stands up again | `m_bResHpType` before, during and after; whether the stance arrives from our server | closes G-P4-64 |
| B3 | puts on costumes, bags, badges, a bangle, a gorget, one after another | `EquipmentArray[14..23]` and `[31..39]`: item kind and slot code per index | the costume and bag slots of guessed-values line 203 |
| B4 | uses a costume rune coupon on a worn costume (needs one from the GM) | which of the four sockets of the costume holds the bonus | G-P4-170 |
| B5 | puts on the Magical Looter and kills a monster | which boxes the client asks for, how often, and what it does with the answer | G-P4-88 |
| B6 | casts one ground skill, one arrow skill and one skill on itself | `MagicSendType` as the client holds it, the location sent; `ExecuteSkill` with the caster as target (RE8-24) | G-P3-146, G-P3-130 |
| B7 | uses Sprint, then is slowed by a monster or a second character | whether the speed debuff scales the sent speed; the switch of the set's mount speed bonus | G-P4-20, G-P4-19 |
| B8 | opens the P window with a registered mount or pet | `CharacterAnimals.Level`, `Type`, `Flag`: who reads them and what each value shows | guessed-values line 430 |
| B9 | opens the web shop in the game, buys a small product, presses "Send to game" | the bridge call (`gameinventory`), the arguments of `ServerSendWebShop`, whether the page keeps its session over a zone change, how many connections the browser opens | the shop's last guesses |
| B10 | crafts an item with a cooldown | the cooldown the window shows against the value we send (UTC) | the craft cooldown |
| B12 | changes the source of the cape's look in the skin window | the byte of the bonus source and its readers | G-P4-90 |
| B11 | opens every window of the character services (name, nation, race, class) without confirming | which fields and limits each window reads | G-P4-150 and the services' guesses |

## C. After the next server build (the peer is told when)

| # | The user does | Read | Unblocks |
|---|---|---|---|
| C1 | puts on a fishing rod, then starts to fish | the slot of the rod in `EquipmentArray` (expected 6, two-handed), the stance, the fish shown at the bite | the rod's rule (guessed) |
| C2 | puts on one tool of each kind | slots 24 to 30 against the table of G-P3-66 | confirms the table |
| C3 | uses a Magic Puppet and starts the ROW Assistant with a Farm premium | the remaining time in the HUD, records 0x83 and `ChangePlayerHelper`, what a second client sees | G-P4-130 to G-P4-132 |
| C4 | uses a scroll with several uses | which record the client takes for the remaining uses | the multi-use items |

## Not live work, do not wait for it

Recordings of the official game (event zones, dungeon keys, the spin board, craft bonuses, battle point prices) need a person playing there and the user's decision; the peer does not start them.
