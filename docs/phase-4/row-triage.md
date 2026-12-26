# Phase 4 matrix row triage of the first wave (K112, K121 U-1, K124; Phase 4 Task 6)

This file gives one line for every K112 matrix row of the six systems that the Phase 4 enum and struct review (`docs/phase-4/enum-review.md`) covers:
- player trade;
- item upgrade, with the adjacent awake, protection, recovery and item-change rows;
- bags;
- the bank;
- mounts and pets;
- premium.

Each line gives the row, its phase before Task 6, its phase now, why, and the source. "Old phase" equal to "New phase" means the triage looked at the row and left it where it is. A row that changed phase carries the note `Owning phase n (K121 U-1, Phase 4 Task 6, docs/phase-4/row-triage.md): …` at the end of its catalog `source`. That note follows the legacy cut point " Owning phase ", so the legacy rerun comparison never sees it. The matrix document `docs/protocol/implementation-matrix.md` is regenerated from the catalog.

The test `tools/ro-codegen/tests/phase_four_triage/mod.rs` (in the `implementation_matrix` binary) checks this file against the catalog:
- every line's new phase is the row's catalog phase;
- every changed line has the note in `source`;
- every record whose `source` carries the note has a changed line here;
- no record is listed twice.

K366 (5), 2026-12-26: K363 carried four of the phase 8 rows below on to phase 9 (`BankaToBankaMoveClinet`, `ClientBankaToInventory` and `UpdateInventoryBanka` of the player's pawn, `CharacterHelperComponent_C.StartHelperClinet`). Their lines keep the new phase 8 of this triage; their `source` ends with "Owning phase 9 (K363, K366: …)", and the test reads such a line as phase 9 (list: `docs/superpowers/plans/2026-12-22-phase-8-hardening.md`, "Carried to Phase 9"). K368 (4), 2026-12-26: `StartHelperClinet` is back in phase 8 as a `never_sent` row (decision K368), so its phase 8 line stands as written.

The rows that belong to Phase 6 (party, market, mail) or Phase 7 (events) stay where they are; their lines below say so. The player helper has a section since Task 33. The other phase 4 rows (crafting, name and nation changes, fishing, runes and set bonuses) are outside the six systems. Their tasks own them, and they have no line here, except the rows Task 35 moved out of phase 4 (K206; section "Task 35" below).

**Rules.**
1. **Player trade is a Phase 4 system.**
   - The roadmap's Phase 4 purpose is "trade, upgrade, set bonuses".
   - K129 keeps trade in Phase 4 when it moves the item core to Phase 3.
   - K132 Q2 puts the bank "in Phase 4 with trade".
   - The Phase 4 plan has the trade task (Task 10).
   - The catalog had filed the 21 trade RPCs of the player's pawn with the social systems of phase 6. No decision put them there; no earlier triage, gap row or register row mentions them. They move to phase 4 for Task 10.
2. **An `NPC_C` copy of a player RPC of these systems moves to phase 8.** This is rule 3 of `docs/phase-3/row-triage.md`, which the Phase 3 triage applied to the bag copies. The copies come from the pawn base the player and the NPC share (`MMO_Native_Player`), and an NPC has no owning connection:
   - the server can never send a client RPC on an NPC channel;
   - a client can call a server RPC only on an actor its connection owns, so the server only has to refuse it (anti-cheat hardening, phase 8).
   This moves the 11 trade copies (from phase 6) and the 9 bank and upgrade copies (from phase 4).
   The `NPC_C` copies of the item-change request (`ServerChangeItem`, `ServerChangeItem_v2`) stay in phase 4: the controller ruling 2026-12-12 (3) keeps them there by name. The same rule would move them; this is reported to the controller and not changed.
3. **The rows already in phase 4 stay**, each with the plan task that owns it. The awake, protection, recovery, cross-exchange and item-change rows go with the upgrade task (Task 11) until Task 11a names a different owner.
4. **Rows of the neighbouring systems stay in their phase:**
   - the PvP command-mode exchange (phase 7, events);
   - the merchant state (phase 6, market);
   - the chest reply (phase 8, pending evidence);
   - the upgrade captcha (phase 8, hardening);
   - the Mount Race notice (phase 7);
   - the `MAGIC_TYPE18` GM editor (phase 8, K132 Q9).
5. **A client RPC the official handlers of its system never send moves to phase 8** (controller ruling after Task 8). This is rule 2 for the player's own pawn: the record exists in the client, but no official sender is known, so phase 4 has nothing to implement. It moves three bank RPCs: `UpdateInventoryBanka`, `ClientBankaToInventory` and `BankaToBankaMoveClinet`. The evidence is in `docs/phase-4/re-bank.md` ("Records this server does not send"). The official answers are `SendClinetBankaIslem` and `BankaGoldIslemClinet`, and the 0x31 sync fills the window. A row comes back when a sender is read or captured.
6. **A row that only another system uses moves to that system's phase** (Phase 4 Task 35, K206, K218 (1)). `ServerTradeReady`, `ReadyActivateClinetSend` and `ReadyDecideClinetSend` belong to the event trades: only the PvP, clan PvP, party-versus and clan-dungeon trade windows call `ServerTradeReady`, and the pawn's handlers of the two client RPCs act on `TradeType` 1 to 3 only (`docs/phase-4/re-player-trade.md` T10-Q10-1). They go to phase 7 with the PvP command-mode exchange. The clan cape skin goes to the clan (phase 6, K207 (4)), the external title bonuses to the titles (phase 7, G-P4-27 and G-P7-10), and the rune-rate scan of the GM panel to the GM tools (phase 8, K132 Q9; `docs/phase-8/re-gm.md`).
7. **The NFT records move to phase 8** (K206 (4), the user's decision of 2026-12-21): they depend on the official game's blockchain side.
8. **The disputed rows of the coverage scan** (K207, `docs/superpowers/plans/future-phase-row-coverage.md`): the 34 `NPC_C` copies of owner-only RPCs in phases 5 to 7 move to phase 8 (rule 2), and the 7 ranking rows from phase 6 to phase 7 (K132 Q1).
9. **What Task 35 could not prove** (K210): the three rune socket records move to phase 5 with the rune system (K210 (2)); five rows move to phase 8 (K210 (5)), `RobBagExpansionSlots` with the GM tools and `ServerPlayerRocoItem`, `Client_GetItemInfoShoutMsg`, `ClientUpdateAnimal` and c2s 0x11 pending evidence. The requests among them are logged and change nothing (`ro-game::bank` `unproven_requests_change_nothing`). The take-back trigger of each is in its line and its `source`. **Take-back (2026-12-22):** `ClientUpdateAnimal` was recorded and is served in phase 4 again.
10. **Four rows without an owner** (the coverage review of 2026-12-22, C2; K218 (1)): two `NPC_C` copies (rule 2) and `Client_CraftingProcessSpeedChange` of the player's pawn, which nothing sends, move to phase 8; `Server_PossesObject` moves to phase 5 with gathering.

A row Task 35 moved carries the note `Owning phase n (K121 U-1, Phase 4 Task 35, docs/phase-4/row-triage.md): …` in its catalog `source`; the test treats it like the Task 6 note.

**TCP.**
- The only TCP records of these systems are the two 0x33 mount records (phase 4).
- The 0x31 inventory sync carries the bag, bank and premium fields, and the 0x03 actor entry carries `mount_item_num`. Both are closed Phase 1 rows. Phase 4 fills them with real values, and that work is tracked by tests marked `covers:` (K121 U-2). These records keep their phase and have no line here.

**HTTP and Socket.IO.** No record of these systems exists. The clan socket's "upgrade" notes are the WebSocket upgrade.

## Totals

172 rows reviewed; 114 changed phase (41 by Task 6, 3 by Task 8, 3 by Task 33, 67 by Task 35, which also moved 3 rows of Task 6 on):
- **Trade:** 21 rows from phase 6 to phase 4, 3 of them on to phase 7 by Task 35 (rule 6), and 11 `NPC_C` copies from phase 6 to phase 8.
- **Task 35:** 10 NFT rows (rule 7) and the GM rune-rate scan (rule 6) from phase 4 to phase 8; the clan cape skin (2 rows) from phase 4 to phase 6; the external title bonuses from phase 4 to phase 7; 34 `NPC_C` copies to phase 8 (8 from phase 5, 23 from phase 6, 3 from phase 7) and 7 ranking rows from phase 6 to phase 7 (rule 8); 3 rune socket records from phase 4 to phase 5 and 5 rows from phase 4 to phase 8 (rule 9); 3 rows from phase 4 to phase 8 and 1 to phase 5 (rule 10).
- **Upgrade:** 4 `NPC_C` copies from phase 4 to phase 8.
- **Bank:** 5 `NPC_C` copies from phase 4 to phase 8, and 3 RPCs of the player's pawn that the official handlers never send (rule 5, Task 8).
- **Player helper:** its answer RPC (rule 5) and an `NPC_C` copy (rule 2) from phase 4 to phase 8, and the party target record from phase 4 to phase 6 (Task 33).
- **Bags, mounts and pets, premium:** none.

60 rows stay: 48 in phase 4, 1 in phase 6, 4 in phase 7 and 7 in phase 8. Phase 4 has 148 rows after this triage (139 + 21 − 9 − 3), phase 6 has 171 (203 − 32), and phase 8 has 378 (355 + 20 + 3). These are the counts of Tasks 6 and 8. Task 35 takes 29 more rows out of phase 4 (4 to phase 5, 2 to phase 6, 4 to phase 7, 19 to phase 8).

## Rows

### Player trade (plan Task 10)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:ModularPlayerCharacter_C.ClinetTradeBaslatilmadi` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ClinetTradeItemSuccesOwner` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ClinetTradeItemSuccesTarget` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ClinetTradeItemlerVerildi` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ExchangeAgreeTradeClinetSend` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ExchangeCancelClinetSend` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ExchangeDecideClinetSend` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ReadyActivateClinetSend` | phase 6 | phase 7 | rule 1 moved it to phase 4 (Task 6); rule 6 moves it on to phase 7 (Task 35): only the event trade windows use it | class-net-field-tables.json; `docs/phase-4/re-player-trade.md` T10-Q10-1 |
| `rpc:ModularPlayerCharacter_C.ReadyDecideClinetSend` | phase 6 | phase 7 | rule 1 moved it to phase 4 (Task 6); rule 6 moves it on to phase 7 (Task 35): only the event trade windows use it | class-net-field-tables.json; `docs/phase-4/re-player-trade.md` T10-Q10-1 |
| `rpc:ModularPlayerCharacter_C.SendServerTradeBLock` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10; the real client sent it to the prototype (`c2s-rpc-registry.md`) | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.SendServerTradeTarget` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10; the prototype answers it (`rpc-interaction-handlers.js`) | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeAgree` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeCancel` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10; the prototype answers it (`rpc-interaction-handlers.js`) | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeCancelWait` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeDecide` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeGold` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10; the prototype answers it (`rpc-interaction-handlers.js`) | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeItem` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeItemFailedClinet` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.ServerTradeReady` | phase 6 | phase 7 | rule 1 moved it to phase 4 (Task 6); rule 6 moves it on to phase 7 (Task 35): only the event trade windows use it | class-net-field-tables.json; `docs/phase-4/re-player-trade.md` T10-Q10-1 |
| `rpc:ModularPlayerCharacter_C.TradeKabulPencere` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:ModularPlayerCharacter_C.TradeRecvGoldChangeSuccesClinet` | phase 6 | phase 4 | rule 1: player trade is a Phase 4 system; plan Task 10 | class-net-field-tables.json; roadmap; K129; K132 Q2 |
| `rpc:NPC_C.ClinetTradeItemSuccesOwner` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ClinetTradeItemSuccesTarget` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ExchangeAgreeTradeClinetSend` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ExchangeCancelClinetSend` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ExchangeDecideClinetSend` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ReadyActivateClinetSend` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ReadyDecideClinetSend` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ServerTradeGold` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ServerTradeItem` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ServerTradeItemFailedClinet` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.TradeRecvGoldChangeSuccesClinet` | phase 6 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:MMOPlayerController_C.ServerCommandModePvpTradeOkey` | phase 7 | phase 7 | the PvP command-mode exchange, part of the PvP command mode of the events (phase 7), not the player trade | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.ServerCommandModePvpTradeReady` | phase 7 | phase 7 | the same PvP command mode (phase 7) | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.ClinetCommandModePvpTradeOkey` | phase 7 | phase 7 | the same PvP command mode (phase 7) | class-net-field-tables.json |
| `tcp:0x84:actor_merchant_state_update` | phase 6 | phase 6 | the player merchant (market), a Phase 6 system; `docs/phase-3/row-triage.md` moved it there | catalog; Phase 3 triage |
| `rpc:SocialSystemComponent_C.Client_ExchangeItemRunResult` | phase 4 | phase 4 | the chest opening reply, not the player trade; the Phase 3 final review moved it to phase 8 pending evidence (G-P3-123); taken back by the play-test fix of 2026-12-23: the Fortune Teller's wheel waits for it, its codes are RE8-14's (`docs/phase-8/re-combat-records.md`) | catalog; `docs/phase-3/pending-rows.md` |

### Item upgrade (plan Task 11)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:ModularPlayerCharacter_C.ServerUprageItemBp` | phase 4 | phase 4 | the classic anvil request; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.ClinetUprageError` | phase 4 | phase 4 | anvil error reply; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.ClinetUprageItemPreview` | phase 4 | phase 4 | anvil preview reply; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.ClinetUprageItemSonuc` | phase 4 | phase 4 | anvil result reply; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.Client_UpgradeResultCallback` | phase 4 | phase 4 | upgrade result; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.ShowAnvilFx` | phase 4 | phase 4 | the anvil effect to observers; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.Server_JewelryUpgradeRequest` | phase 4 | phase 4 | jewelry upgrade request; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.Client_JewelryUpgradeResult` | phase 4 | phase 4 | jewelry upgrade result; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.Server_RewindableUpgradeRequest` | phase 4 | phase 4 | rewindable upgrade request (the executor `FUN_1457BA9D0`); upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.Client_RewindableUpgradeResult` | phase 4 | phase 4 | rewindable upgrade result; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:SocialSystemComponent_C.GetUpgradeRequiredDatas_Server` | phase 4 | phase 4 | the anvil asks for the recipe of an item and scroll; upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:SocialSystemComponent_C.Client_ResultUpgradeRequiredDatas` | phase 4 | phase 4 | the recipe reply; carries the official rates (blockers Q4); upgrade is Phase 4 (roadmap, K129) | class-net-field-tables.json; `docs/phase-3/blockers.md` Upgrade |
| `rpc:ModularPlayerCharacter_C.ServerChangeItem` | phase 4 | phase 4 | the item-change recipe request (`content.item_change`); controller ruling 2026-12-12 (3) keeps it in phase 4 | Phase 3 triage |
| `rpc:ModularPlayerCharacter_C.ServerChangeItem_v2` | phase 4 | phase 4 | the same request, list form; controller ruling 2026-12-12 (3) | Phase 3 triage |
| `rpc:NPC_C.ServerChangeItem` | phase 4 | phase 4 | controller ruling 2026-12-12 (3) keeps the `NPC_C` copies of the item-change request in phase 4 (rule 3 would move them to phase 8; reported, not changed) | Phase 3 triage |
| `rpc:NPC_C.ServerChangeItem_v2` | phase 4 | phase 4 | the same ruling | Phase 3 triage |
| `rpc:SocialSystemComponent_C.Server_CrossExchange` | phase 4 | phase 4 | the item changer (`ItemChangerModule`, `EGiveItemType::CrossExchange`), next to the upgrade NPC | class-net-field-tables.json |
| `rpc:SocialSystemComponent_C.Client_CrossExchangeResult` | phase 4 | phase 4 | its reply | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.Server_CanAwakeLevelChange` | phase 4 | phase 4 | the awake level goes with upgrade (K129; Phase 3 triage) | Phase 3 triage |
| `rpc:MMOPlayerController_C.Client_CanAwakeLevelcHange` | phase 4 | phase 4 | the same | Phase 3 triage |
| `rpc:MMOPlayerController_C.Server_UpgradeAwakeLevel` | phase 4 | phase 4 | the same | Phase 3 triage |
| `rpc:MMOPlayerController_C.Server_ProtectItem` | phase 4 | phase 4 | the item protection module (`EGoldLossType::ItemProtectionModule`), an item service of phase 4 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.Client_ProtectionItemResult` | phase 4 | phase 4 | its reply | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.Server_RecoverItem` | phase 4 | phase 4 | the item recovery module (`EGoldLossType::ItemRecoveryModule`), an item service of phase 4 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.ClientForceUpgradeCaptcha` | phase 8 | phase 8 | the anti-macro captcha (`ECaptchaType::UpgradeCount`), hardening (phase 8), not the upgrade itself | class-net-field-tables.json |
| `rpc:NPC_C.Client_JewelryUpgradeResult` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.Client_RewindableUpgradeResult` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.Server_JewelryUpgradeRequest` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.Server_RewindableUpgradeRequest` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |

### Bags (plan Task 7)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:ModularPlayerCharacter_C.ServerBagProcess` | phase 4 | phase 4 | moved to their owning phase 4 by the Phase 3 final review (K171 (5), G-P3-41); plan Task 7 | Phase 3 triage |
| `rpc:ModularPlayerCharacter_C.ClinetBagProcess` | phase 4 | phase 4 | moved to their owning phase 4 by the Phase 3 final review (K171 (5), G-P3-41); plan Task 7 | Phase 3 triage |
| `rpc:ModularPlayerCharacter_C.RobBagExpansionSlots` | phase 4 | phase 8 | rule 9: only the GM self page calls it (K210 (5)); take-back: the GM tools of phase 8 | K210; catalog |
| `rpc:NPC_C.ServerBagProcess` | phase 8 | phase 8 | moved to phase 8 by the Phase 3 triage (rule 3) | Phase 3 triage |
| `rpc:NPC_C.ClinetBagProcess` | phase 8 | phase 8 | moved to phase 8 by the Phase 3 triage (rule 3) | Phase 3 triage |
| `rpc:NPC_C.RobBagExpansionSlots` | phase 8 | phase 8 | moved to phase 8 by the Phase 3 triage (rule 3) | Phase 3 triage |

### Bank (plan Task 8)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:ModularPlayerCharacter_C.BankaGoldIslemClinet` | phase 4 | phase 4 | the bank is Phase 4 (K132 Q2); plan Task 8 | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.BankaGoldIslemServer` | phase 4 | phase 4 | the bank is Phase 4 (K132 Q2); plan Task 8 | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.BankaToBankaMoveClinet` | phase 4 | phase 8 | rule 5: the official bank handlers never send it (found by Task 8) | class-net-field-tables.json; `docs/phase-4/re-bank.md` |
| `rpc:ModularPlayerCharacter_C.ClientBankaToInventory` | phase 4 | phase 8 | rule 5: the official bank handlers never send it (found by Task 8) | class-net-field-tables.json; `docs/phase-4/re-bank.md` |
| `rpc:ModularPlayerCharacter_C.SendClinetBankaIslem` | phase 4 | phase 4 | the bank is Phase 4 (K132 Q2); plan Task 8 | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.ServerBankaIslem` | phase 4 | phase 4 | the bank is Phase 4 (K132 Q2); plan Task 8 | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.UpdateInventoryBanka` | phase 4 | phase 8 | rule 5: the official bank handlers never send it (found by Task 8) | class-net-field-tables.json; `docs/phase-4/re-bank.md` |
| `rpc:NPC_C.BankaGoldIslemClinet` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.BankaGoldIslemServer` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ClientBankaToInventory` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.SendClinetBankaIslem` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |
| `rpc:NPC_C.ServerBankaIslem` | phase 4 | phase 8 | rule 2: an `NPC_C` copy of a player RPC, never sent (client RPC) or only refused (server RPC) | class-net-field-tables.json (declared on `MMO_Native_Player`) |

### Mounts and pets (plan Task 13)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `tcp:0x33:player_change_mount_request` | phase 4 | phase 4 | the mount summon is Phase 4 (K113 Q9); plan Task 13 | catalog; K113 Q9 |
| `tcp:0x33:player_change_mount` | phase 4 | phase 4 | the same | catalog; K113 Q9 |
| `rpc:MMOPlayerController_C.ClientUpdateAnimal` | phase 4 | phase 4 | rule 9 moved it to phase 8 pending evidence (K210 (5)); taken back: the official recording of 2026-12-22 holds the call | catalog |
| `rpc:MMOPlayerController_C.ServerPlayerAnimalExchange` | phase 4 | phase 4 | pets; plan Task 13 | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.ClientReciveAnimalsInfo` | phase 4 | phase 4 | pets (K115 stub of Phase 1, owned by phase 4); plan Task 13 | catalog |
| `rpc:ModularPlayerCharacter_C.ServerChangeLocamatif` | phase 4 | phase 4 | the locomotion state (mount candidate, `NativeLocomatifState`); plan Task 13 | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.MultiChangeLocamatif` | phase 4 | phase 4 | the same, to observers | class-net-field-tables.json |
| `rpc:ModularPlayerCharacter_C.UcusDurum` | phase 4 | phase 4 | the flight state with mounts and wings (Phase 2 triage, K113 Q9); plan Task 13 | Phase 2 triage |
| `rpc:MMOPlayerState_C.ClientEventStartNotifyMount` | phase 7 | phase 7 | the Mount Race event notice (events, phase 7) | class-net-field-tables.json |
| `rpc:SocialSystemComponent_C.Server_UpdateSkillType18` | phase 8 | phase 8 | the GM skill editor of `MAGIC_TYPE18` (K132 Q9: GM content editors are phase 8) | Phase 3 triage |
| `rpc:SocialSystemComponent_C.Client_UpdateSkillType18` | phase 8 | phase 8 | the same editor | Phase 3 triage |

### Premium (plan Task 14)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:MMOPlayerController_C.ClientUpdatePremiumInfoNotice` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.Client_SwitchPremiumResult` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.Server_SwitchPremiumType` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.Server_ExchangePremiumCoupon` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.ServerPremiumReloadShop` | phase 4 | phase 8 | the closing scan of Phase 4: our shop page never sends it, Phase 8 Task 27 refuses it (G-P4-94) | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.ServerSendWebShop` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:MMOPlayerController_C.ClinetSendWebShop` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:SocialSystemComponent_C.Client_PremiumStateChange` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |
| `rpc:SocialSystemComponent_C.Server_ReloadPremiumFromDB` | phase 4 | phase 4 | premium; plan Task 14 | class-net-field-tables.json |

### Task 35 (K206)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:MMOPlayerController_C.CreateNftCharter` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:MMOPlayerController_C.NativeServerNftEquip` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:MMOPlayerController_C.NativeServerNftUnEquip` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:MMOPlayerController_C.NativeServerNftUnEquipBySlot` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:MMOPlayerController_C.Server_SetNFTBonus` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:MMOPlayerController_C.ClinetSendNft` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:MMOPlayerController_C.ClinetSendDeleteNft` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:SocialSystemComponent_C.Client_CharacterNFTMintResult` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:SocialSystemComponent_C.Client_GetNFTBonusChangeMenu` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:SocialSystemComponent_C.Client_NFTBonusSetResult` | phase 4 | phase 8 | rule 7: an NFT record (K206 (4)) | K206 |
| `rpc:ModularPlayerCharacter_C.Client_ClanCapeSkinUpdate` | phase 4 | phase 6 | K207 (4): the clan cape skin goes with the clan | K207; `docs/phase-4/re-remaining-rows.md` 11 |
| `rpc:NPC_C.Client_ClanCapeSkinUpdate` | phase 4 | phase 6 | K207 (4) moves both rows with the clan | K207 |
| `rpc:ModularPlayerCharacter_C.ClientExternalBonusInfo` | phase 4 | phase 7 | rule 6: the king and achievement title bonuses go with the titles; the join keeps its empty stub | G-P4-27; G-P7-10; K207 (2) |
| `rpc:SocialSystemComponent_C.Server_ScanRuneRates` | phase 4 | phase 8 | rule 6: a call of the GM panel (K132 Q9) | `docs/phase-8/re-gm.md` |
| `rpc:NPC_C.SendClinetCollectionRacePlusAcceptResult` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetCollectionRacePlusCompleteResult` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetCollectionRacePlusPartyCountChange` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetUpdateCollectionRacePlusAll` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetUpdateCollectionRacePlusFish` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetUpdateCollectionRacePlusGather` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetUpdateCollectionRacePlusTask` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SendClinetUpdateQuestTask` | phase 5 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.AuctionHouse_Buy_Items` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.AuctionHouse_Give_Items` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.AuctionHouse_Remove_BuyPazar_Items` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.AuctionHouse_Remove_Items` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClientNativeNewOfflineShopItem` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClientNativeOfflineShopInventorty` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClientReceiveAuctionMyOrders` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClientRefreshAuctionHouse` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.Client_ClanGradeUpdate` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.Client_UpdateClanBonusses` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClinetPazarSatinAlNativeFailed` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClinetPazarSatinAlNativeSuccesItem` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ClinetPlayerClanDoneteNP` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerBuyPazarKurNative` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerGetAuctionMyOrders` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerGetOfflineInventorySlotItem` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerGetofflineinventory` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerPazarKurNative` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerPazarKurNativeV2` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.ServerPazarSatinAlNative` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.Server_GetPartyDPSMetrics` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.Server_ResetPartyDPSMetrics` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.SetFiveClanCrystalClass` | phase 6 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.Client_GiveResultEventCompeteMatchReward` | phase 7 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.PvpWaitingUI` | phase 7 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:NPC_C.Server_Dungeon_Reset_Item` | phase 7 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207; `future-phase-row-coverage.md` |
| `rpc:MMOPlayerController_C.Client_GetPlayerRanking` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `rpc:MMOPlayerController_C.Server_GetPlayerRanking` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `rpc:MMOPlayerState_C.ClientUpdateRaceRank` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `rpc:MMOPlayerState_C.Client_KingTitleChange` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `rpc:SocialSystemComponent_C.ClinetGetPlayerRank` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `rpc:SocialSystemComponent_C.ServerGetPlayerRank` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `rpc:SocialSystemComponent_C.Server_RankReset` | phase 6 | phase 7 | rule 8: the rankings are phase 7 (K207 (2)) | K207; `future-phase-row-coverage.md` |
| `tcp:0x40:rune_socket_request` | phase 4 | phase 5 | rule 9: the rune system is built in phase 5 (K210 (2)) | K210; `docs/phase-4/re-sets-runes.md` |
| `tcp:0x40:rune_socket_result_failure` | phase 4 | phase 5 | rule 9: the rune system is built in phase 5 (K210 (2)) | K210; `docs/phase-4/re-sets-runes.md` |
| `tcp:0x40:rune_socket_result_success` | phase 4 | phase 5 | rule 9: the rune system is built in phase 5 (K210 (2)) | K210; `docs/phase-4/re-sets-runes.md` |
| `rpc:MMOPlayerController_C.ServerPlayerRocoItem` | phase 4 | phase 8 | rule 9: what the "use coin" item gives is not known (K210 (5)); take-back: a capture of the call with its answers, or a rule of what the coin gives | K210; catalog |
| `rpc:SocialSystemComponent_C.Client_GetItemInfoShoutMsg` | phase 4 | phase 8 | rule 9: when it is sent is not known (K210 (5)); take-back: a capture of a call | K210; catalog |
| `tcp:0x11:actor_flag_update` | phase 4 | phase 8 | rule 9: what it reports is not known (K210 (5)); take-back: a capture, or a read of the sender's callers | K210; catalog |
| `rpc:NPC_C.ChangeCapeSkinBonusType` | phase 4 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of a server RPC (K207 (1)) | K207 |
| `rpc:NPC_C.Client_CraftingProcessSpeedChange` | phase 4 | phase 8 | rule 8 and rule 2: an `NPC_C` copy of an owner-only RPC (K207 (1)) | K207 |
| `rpc:ModularPlayerCharacter_C.Client_CraftingProcessSpeedChange` | phase 4 | phase 5 | rule 10: no caller of its sender is known (G-P4-111), so Task 35 moved it to phase 8. **Taken to phase 5 by K269** (the profession foods): sent at a crafting speed potion's start and end; RE C7 (`docs/phase-4/re-c7-profession-buffs.md`) confirms the one byte and its field | `review-coverage.md` C2; K269 |
| `rpc:SocialSystemComponent_C.Server_PossesObject` | phase 4 | phase 5 | rule 10: gathering is a phase 5 system (Phase 5 Task 15, G-P4-112) | `review-coverage.md` C2 |

## Notes, guessed-value rows and gap rows that name another phase

Task 6 searched these places for a note or row that gives one of the six systems to a phase other than 4:
- the catalog (every `source`, `meaning` and `note`);
- the gap lists `docs/phase-{0,1,3}/gap-list.md`;
- the guessed-value registers `docs/phase-{1,2,3}/guessed-values.md`.

| Where | What it said | Done |
|---|---|---|
| catalog: the 21 trade RPCs of the player's pawn | `phase = 6`, no note | moved to phase 4 with the note (rule 1) |
| catalog: the 20 `NPC_C` copies above | `phase = 6` (trade) or `phase = 4` (bank, upgrade) | moved to phase 8 with the note (rule 2) |
| `docs/phase-0/gap-list.md` G-P4-07 (item instance semantics) | phase "3 (K129)" for the whole row, including the bag slot formula and the shared bank | the phase cell now names phase 4 for those two parts: G-P3-41 and K132 Q2 carry them |
| `docs/phase-0/gap-list.md` G-P2-08 (the 0x33 `mount_change_type` values, the mount speed unit) | phase 2 | no change: `docs/phase-1/gap-list.md` carries it as G-P4-21 (phase 4); P4-RE-16 asks for it |
| `docs/phase-0/gap-list.md` G-P4-03 (repair cost with premium) | phase "3 (K129)" | no change: the price is Phase 3's; the premium term is G-P3-61 (phase 4) |
| `docs/phase-1/gap-list.md` G-X-08 (the members of `CharacterAnimals`) | owner phase 4 | no change; P4-RE-18 |
| `docs/phase-3/gap-list.md` G-P3-31, G-P3-41, G-P3-42, G-P3-61, G-P3-144 | phase 4 | no change |
| `docs/phase-1/guessed-values.md`: premium time unit, the mount speed unit, the set mount-speed bonus | "premium phase", Phase 4, the Phase 1 tasks | no change (they already name the premium and item phase); P4-RE-19 asks for the premium time unit |
| catalog: `UcusDurum` | "Phase 4 (K121 U-1, Phase 2 Task 35 …)" | no change |
| catalog: the bag rows | "Owning phase 4 (… Phase 3 Task 42 final review …)" | no change |
| `ro-game` `magic::unbuilt` | `mount_or_pet_until_phase_4` | no change |

No other note or row gives these systems to another phase.

### Player helper (plan Task 33)

| Row | Old phase | New phase | Why | Source |
|---|---|---|---|---|
| `rpc:CharacterHelperComponent_C.StartHelperClinet` | phase 4 | phase 8 | rule 5: the official answer to a start is s2c 0x83 (4 of 4 captured), and the client body of this RPC is an empty stub | vtable `0x149E9C690` +0x508 → `0x1412B41B0`; `player-helper.jsonl` |
| `rpc:NPC_C.ChangePlayerHelper` | phase 4 | phase 8 | rule 2: a copy of a player RPC; an NPC runs no helper | class-net-field-tables.json |
| `tcp:0x08:character_helper_set_target` | phase 4 | phase 6 | the official writer sends it to the members of a leader's party; the party system is Phase 6 (the 0x08 party records) | `0x1456B6B80`, `0x1457C4AE0` |
