# Phase 4 — triage of the 47 inherited Phase 3 rows (plan Task 5, K179)

K179 gave Phase 4 the 47 rows that the phase-1 gap list (`docs/phase-1/gap-list.md`) still marks
Phase 3. They are indexed in `docs/phase-3/gap-list.md`, section "Phase 4 (inherited Phase 3
residuals, K179)". This file gives each row exactly one disposition, for the user's approval
(plan Task 5). The gap lists are not changed here; the controller applies the approved table.

**Dispositions**
- **(a) Close in Phase 4.** The named Phase 4 task closes the row with code and a test, or with an
  RE read and then code.
- **(b) Waiting evidence.** The row stays in Phase 4 until the named capture, live read or RE read
  arrives. Its provider is the user (a capture on the official server) or the RE peer. By K179, a
  (b) row that is still open at Task 20 moves to Phase 8.
- **(c) Move to Phase 8.** Phase 4 cannot close the row; the reason is given.
- **(d) Already closed.** Phase 3 work closed the row, but the row was never struck. The commit is
  given.

**Commits.** The (d) commits are on the branch `phase-3-combat`, which was squashed into `main` as
`6baaee8a` (K181). Every row was checked against that branch, the code and the graph on
2026-12-19. No commit after the gap list was written (`715e75e1`, 2026-12-18) closes a row. Those
later commits are documents and acceptance scripts only. The E2E-A2 m-2 and m-3 work, K172–K178,
the final-review fixes and the montage count were all merged before the list was written.

## Counts

| Disposition | Rows |
|---|---:|
| (a) close in Phase 4 | 10 |
| (b) waiting evidence | 22 |
| (c) move to Phase 8 | 4 |
| (d) already closed | 11 |
| **Total** | **47** |

## Rows

"Task" names the Phase 4 task that closes the row (a), or that applies the evidence when it
arrives (b). T22 and T23 are new tasks proposed below.

| ID | Title (short) | Disp. | Task | What closes it |
|---|---|---|---|---|
| G-P3-14 | Speed buff slot: the native combine (base × pct, no clamp) is guessed | b | T23 | **Closed by T23 (2026-12-20):** the live read (1.5 with +50 %) confirms base × factor, as built. Before: **RE peer, live read** (UE5CEDumper, local E2E client): the movement component's speed factor `+0x101c` with one known speed buff active, then with two. This settles the `SetSpeedPercent` combine. Wiring is done (`8b48ba83`). |
| G-P3-15 | Slows and speed debuffs in the speed slot | d | — | `8b48ba83` (Task 28, merge `768bb125`): one `Unit::speed.slot`, last write wins, a remove resets it (`buff::speed::fold`). The shared residual (the combine, the overlap) stays with G-P3-14 and G-P3-113. |
| G-P3-16 | Freeze (22) and stun (47) stop the unit | d | — | `8b48ba83`: a stun fills the freeze slot (`buff::Frozen`, clamp 1–5 s), so the unit cannot move or act. The AI, the swing and the cast all check `is_frozen`. |
| G-P3-17 | `SetFrezePlayer` root: `SpeedSource::Freeze` unwired | b | T23 | **Closed by T23 (2026-12-20):** the stun event is the only caller; the unused source is documented. Before: **RE peer, static:** the callers of `SetFrezePlayer` (`0x1456B5F90`) in the client. If the stun row is the only trigger, the row closes with the unused source documented. Otherwise the other trigger is wired. |
| G-P3-18 | Type-6 transform speed (`SpeedSource::Transform`) | a | T13 | 13a reads the unit of `magic_type_6.movement_speed` (RE). 13b wires `SpeedSource::Transform` with the type-6 transform the plan already names. Code and a test. |
| G-P3-19 | `InitNpcClinet.BoxDropType` Enum pointer | d | — | `d1dd9dd9` (R3-11 live-read batch): `BoxDropType` is a `ByteProperty` with no Enum (the expected null), so its width is 8 bits. That is the read the row asked for. Note: `docs/phase-3/RE.md` RE-25 sits under "Answered and closed" without this commit. |
| G-P3-20 | The Phase 2 speed window retired | d | — | `8b48ba83`: `movement::cast_window` is removed; a landed speed buff is a buff entry that the slot folds, with its cooldown and gate 8. |
| G-P3-21 | Spawned NPCs as dynamic UDP actors | d | — | `b820942f` (Task 20, merge `d069cc76`): opened with spawn information, closed with `Relevancy`, reopened under the same NetGUID (`zone/dynamic_actors.rs`; test `npc_wire/channels.rs` `npc_returning_reopens_under_the_same_net_guid`). |
| G-P3-22 | Money enforcement (gate cost refuses, never clamps) | d | — | `589ac79b` (Task 23, merge `f0df1699`): `MoneyPolicy::Enforce` is the only policy and `AlwaysSucceed` is removed. Tests: `gate.rs` `a_gate_the_gold_does_not_cover_neither_travels_nor_charges`; `shop.rs` `gate_without_gold_sends_the_cost_error_and_does_not_travel`. |
| G-P3-23 | The Phase 3 checks Phase 2 left out | a | T1, T4b | Done in Phase 3: the combat, dead and damage checks with 0x38 reasons 2 and 3, and the teleport block, which the official server never set (`6889df6b`); regeneration including sitting (`4674c025`). **Left:** (1) a town return or channel change is refused while the freeze slot holds. Neither `teleport/town.rs` nor `instance/channel_change.rs` checks `is_frozen`; T1, test red first, the refusal guessed and registered. (2) s2c 0x05 selector 100 (`0x64`, actor registry 1) for a monster the server places: T4b uses it for the spawn-point or ground snap, or records why not. **T4b: not sent; it is on the official wire, but not at a spawn.** `ro-pcap walk-tcp` finds 7 s2c 0x05 with selector 100 in three official captures (`session2-game`, `proxy-20261210-220526`, `phase3-anvil-20261212-203244`); the RE note (`bd69f903`) saw none. Six move a known monster (3 Chickens, 2 Trolls, 1 Awful Beast) 6.5 to 47 m in one step, after it stood still for at least 1.5 s; five of them land about 1 m above the standing height and fall to it, so the official server seems to free a monster that is stuck on its way. The seventh moves a pet together with its owner's teleport. None follows a spawn: a spawned monster is placed by its UDP open, a respawned one by a settled 0x02/0x02 state. Our monsters walk without obstacles and never get stuck, so nothing here sends it. **Left:** the pet's placement with its owner (T13), and the rule that frees a stuck monster (Phase 8, with the navmesh) |
| G-P3-24 | Zone-entry system message (K136) | d | — | `dd6a2558` (Task 1, merge `197c4589`). |
| G-P3-25 | `economy_log_payload_check` accepts malformed rows | a | T9 | A new game migration tightens the check to the four rules (the typed writer already obeys them). A DB test, red first, inserts each malformed row. No other migration touched the check after `migrations/game/0021_economy_log.sql`. |
| G-P3-27 | No in-place item reload after a write-behind conflict | d | — | Closed by the K145 ruling (`3d6748af`): the user chose to disconnect the player, and the spec was amended. **Plan conflict:** T9's bullet "an in-place item reload (G-P3-27)" contradicts K145. Drop it, unless the user reopens K145. |
| G-P3-28 | `GoldCarryCap` not wired | d | — | `c12f62da`: the boot wiring takes the cap from `content.mechanic_setting` (`ro-server/src/wiring.rs`, `ItemDeps::gold_carry_cap`). **Plan note:** T9's bullet "Wire `GoldCarryCap`" is already done. |
| G-P3-29 | A pending exchange is not shown to the client (`ITEM_FLAG_WAITINGPROCESS`) | b | T9 | **RE peer, static:** who sets item flag 18 in the client, and from which record. **User capture (T18 trade):** while an item sits in the trade window, does its inventory record carry flag 18? T9 sends the flag only if either confirms it (as the plan says). |
| G-P3-30 | A pending exchange has no timeout | d | — | Closed by the K145 ruling (`3d6748af`): "a pending Exchange has no timeout", and the spec was amended. **Plan conflict:** T9's bullet "a pending-exchange timeout that releases the lock" contradicts K145. Drop it, unless the user reopens K145. |
| G-P3-31 | The instance-scoped serial registry | a | T9 | Already in T9. Trade (T10) and the bank (T8) depend on it. Code, a test and an anti-dupe sim op. |
| G-P3-38 | The loot request is `LootItem`, not `ServerLootItemGet` | d | — | `42b39e7b` (Task 30): the code loots through `LootItem(slot)` (`loot/pickup.rs`), and `docs/phase-3/row-triage.md` records it. The Phase 3 plan is closed, so its text is not amended. |
| G-P3-43 | No byte golden for the 0x30 pair and the item decrement record | a | T22 | **Closed by T22 (2026-12-21):** `convert-combat` `[[item]]` manifests and `convert-rob-item`; fixtures `phase3/official/combat-items.jsonl` (the five 0x30 pairs) and `udp-rob-item.jsonl` (77 decrements); `ro-game::item_records_golden` matches every record byte for byte. Before: Extend `convert-combat`, or a converter like `convert-gate-text`, to the 0x30 frames of 2026-12-12 (206492..207059). Add a UDP converter for `UpdateInventoryNativeRobItemClinet`. Write byte goldens (R-PROTO-8). This ends the K171 (6) deferral for these records, which T7 and T8 touch. |
| G-P3-45 | Four monster-channel properties never set | b | T23 | **Narrowed by T23 (2026-12-20):** three of the four are stock engine replication; `IsNpcSleep` waits with G-P3-133. Before: **RE peer, static** (RE-9): what sets `RemoteViewPitch16`, `IsNpcSleep`, the `RemoteRole`/`Role` updates and `ReplicatedMovementMode` (the AI controller's aim and the sleep rule in the Blueprint bytecode). T4b may hit the falling mode first. |
| G-P3-55 | Two shop-check inputs without a name (`+0xF41`, `+0x13B2`) | a | T10 | 10a reads the writers of the player's `+0xF41` and the controller's `+0x13B2` (RE-10). 10b wires `shop::player_busy_flag` (the trade window joins `Player::is_busy`, as the row foresees) and `owner_controller_blocked`. Code and a test. |
| G-P3-56 | Shop refusals never captured | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** a purchase of several lines; a purchase without enough gold (`BuyingError` code); a purchase or sale out of the NPC's range (`NpcMesafeError`); a purchase into a full inventory; a gate without gold (`Client_GateTeleportCostError`). Then the register rows of Task 23 are confirmed or corrected. |
| G-P3-59 | A test-shop row of several non-stacking pieces gives nothing | c | — | The give cannot be reached from the client. Its probe `Server_GetFreeShop` never reaches the server, and `ShopItem_C` opens only through the free-shop reply (K175). Test items come from the GM `give_item`, and the test shop closes when development ends (K174). The answer matters only to Phase 8 operator tooling. RE-11 stays queued. |
| G-P3-64 | No byte golden for the 0x29 answers | a | T22 | **Closed by T22 (2026-12-21):** `combat-items.jsonl` (official, 5 unequips, 5 equips) and `phase3/existing/combat-d4d-items.jsonl` (D4-D, 4 and 2), serials replaced; `ro-game::item_records_golden` matches every 0x29/0x01 and 0x29/0x03 byte for byte (the catalog alignment holes excepted by name; the fixtures store them as zero). Before: A converter for the 0x29 frames (serials replaced) of D4-D and 2026-12-12, then a golden in `ro-game::equipment`. T7's bag equip reuses the 0x29 records. |
| G-P3-66 | Equip slot residue of D-3 (craft slots, 121..=125, costumes, code 17) | b | T7, T23 | **Waits for the live read** (T23, 2026-12-20). Before: **RE peer, live read** (RE-3, local E2E client) of `EquipmentArray[14..=39]` after **the user** equips one item of each kind: tool kinds 150..157, codes 121..=125, a costume of each code and a bag (code 17). T7 applies code 17 (the bags); T23 applies the rest. |
| G-P3-67 | `ComputeMaxHP`/`ComputeMaxMP`: float width and order, the `m_bAuthority` HP cap | b | T23 | **Closed by T23 (2026-12-20):** both bodies read and ported, the 16000 cap included. Before: **RE peer, static** (RE-12): an instruction-level read of both bodies. |
| G-P3-86 | `Superior Impact` re-use window: official 0.69–0.72 s, ours 0.45 s | c | — | K153 accepted the client's more lenient window. The row needs casts at fixed 0.60/0.65/0.70/0.75 s spacing with two weapon skills. Hand play cannot hit that timing, and a macro on the official client risks its anti-cheat. This is Phase 8 parity hardening. |
| G-P3-90 | Town return reason 3 (damage dealt) is guessed | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **Controller, offline** (no new capture): mine the 7 accepted town returns of 2026-12-12 against their last dealt hit (`ro-pcap`). **User capture (T18 session, steps `#a6b`, `#a6d`):** a town return 1–2 s after a dealt hit with no hit taken, and one after a hit taken from a player. |
| G-P3-93 | The same-victim kill-limit text has no carrier | b | T23 | **Closed by T23 (2026-12-20):** no record to a player carries the text (RE-13); nothing to send. Before: **RE peer, static** (RE-13): the death handler's send of that text. The alternative, a PvP capture that reaches the limit, needs two characters. |
| G-P3-95 | Entering with a character saved dead | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** log out while dead on the official server, then enter again, and record the entry's records. |
| G-P3-104 | The reset's item payment skips the usable-flag test | a | T21 | `0x1457CCC30` is the payment step of the stat and skill reset (`progression/points.rs` `RESET_ITEM`). 21a reads its flag test with the reset rule (RE); 21b applies it in the reset payment. Code and a test. |
| G-P3-105 | Experience at the level cap | c | — | Needs an official character at the cap gaining experience. The cap is 85 (K139) and the observation Priest is level 82, so no such character is available. If one becomes available, the row returns to (b). |
| G-P3-106 | No loyalty from monster kills | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** kill a monster whose `npc_stat.loyalty` > 0 and check whether `SendClinetLoyaltyChange` follows. |
| G-P3-111 | Where the attack buff enters the attack | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: The RE half is answered by `1b4cbded`, after the gap row was written: the client has no store (`ScheduleSkillApplyTask` is a stub). The buff is the recalc input `+0x14DC`, folded into `m_sTotalHit`, which is the port's choice (RE.md RE-21 is still listed as open). **Left, user capture:** a buffed damage sample, `Superior Impact` hits with `Aarvad's Myth` alone (displayed 1998) on one monster type, plus a Type 2 weapon skill of a non-rogue under the buff. It is separate from T17, because K169 (2) keeps the parity samples unbuffed. |
| G-P3-113 | A speed buff and a slow together; `Meditate`'s `Speed` | b | T23 | **Closed by T23 (2026-12-20):** the last applied speed type wins and any end resets to 1.0 (RE-15). Before: **RE peer, static** (RE-15): the buff manager Blueprint's fold (R3-07). Alternatively, **a user capture** (session A `#a8`): a speed buff and a slow active together. |
| G-P3-124 | No player ground drop | b | T9 | **RE peer, static** (follow-up to R3-04): does any client request drop or destroy an item to the ground? If none does, the row closes as "no such feature" and the unbuilt D-2 ground path is dropped. If one does, T9 builds it through `item::txn`. |
| G-P3-127 | A box for an empty drop list; the level-4 monster without a box | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** a kill of the level-4 monster of the 2026-12-04 capture, recording whether a box appears. Then check its box mode or family against Task 35's `npc_stat` row. |
| G-P3-128 | Nothing drops on the real snapshot | a | T16 | Box modes and money came with Task 35 (`0e23e7f7`), and the K172 placeholders make drops work in development. The row closes with Task 36's real chances (T16), together with G-P3-143. |
| G-P3-129 | The client's stand-up record is not captured | b | T23 | **Closed by T23 (2026-12-20):** c2s 0x18/0x03, `HizliKalk` and the replicated stance are served (RE-16). Before: **RE peer, static** (RE-16): the `MyCharacter` ubergraph at offset 4577. Alternatively, **a user capture** (session A `#a7`): sit 90 s, then stand up in place without a town return. |
| G-P3-131 | Monster regeneration interval bounded, not measured | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** a wounded monster left alone in view for at least 10 regeneration ticks. The family 180/252 structures part is Phase 7. |
| G-P3-132 | Stealth is server-side only (0x84 sub 5 values open) | b | T23 | **Closed by T23 (2026-12-20):** s2c 0x09 `state_tag` 7, the replicated `m_bInvisibilityType` and s2c 0x10 (RE-22 addendum; not 0x84). Before: **RE peer, static** (RE-22): the `OnInitializeStealth` relay and the values of 0x84 sub 5's `invisibility_type`. Alternatively, a stealth cast seen by a second character, in the T18 two-character session. |
| G-P3-133 | A monster's sleep has no record; the taunt's `damage` | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture:** an official `Sleep` or `Lullaby` on a monster (the replicated `IsNpcSleep`, frame by frame), with a character that has the skill, and a taunt's effect on the monster's HP. Together with RE-9 (G-P3-45). |
| G-P3-134 | The skill revive: the stripped `Regene`, the revive scroll, observers, stones | b | T23 | **Waits for its capture and the live trace** (T23, 2026-12-20). Before: (2) **RE peer, live trace** (RE-17, the K164 trigger): `RecoveryIsInitItemRecovery` on the local client shows the scroll's carrier. (1), (3) and (4) need **a user capture**: an official resurrection with a second character, in the T18 two-character session. |
| G-P3-135 | Placed actors refused at gate 0 | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** an official placed skill (`Aura`, `Shocking Footsteps`), giving the s2c 0x03 skill-actor spawn, its class and its kind. |
| G-P3-136 | The monster summon (`Sigil of Monster Summon`, `Mark the Weakling`) | c | — | The monster list is server-side data that no Rise table names, so the client RE (RE-18) is unlikely to hold it. An official use needs the Sigil item. It is not an item-phase feature. RE-18 stays queued; a positive answer pulls the row back. |
| G-P3-143 | The copied drop chances are placeholders (K172) | a | T16 | Task 36 replaces every placeholder in one pass: its migration and a re-rating of the rows still at the placeholder. |
| G-P3-145 | Ranged montage lists imported but not sent | b | T23 | **Waits for its capture** (T23, 2026-12-20). Before: **User capture (T18 session):** one of the 25 `V_ranged` types (for example Cunning Harpie) attacking from range, recording the s2c 0x26 `montage_type` and index. Alternatively, the RE peer reads `OnAIPerformRangedAttack` (RE-19). |

## Changes the plan needs if the table is approved

1. **T9 (item-core gaps):**
   - Drop the bullets for G-P3-27 (in-place reload) and G-P3-30 (pending-exchange timeout), because both contradict K145.
   - Strike the G-P3-28 bullet (`c12f62da`).
   - Add G-P3-25 (the `economy_log` check migration).
   - Add the G-P3-124 RE outcome.
2. **T1** gains the frozen gate of G-P3-23 (town return and channel change).
3. **T4b** gains G-P3-23's selector 100, and watches G-P3-45's falling mode. The RE note `docs/phase-4/re-ground-height.md` (`23df9620`) says the client settles a pawn on landscape collision **and** static-mesh collision. If T4a exports only the landscape grid, static-mesh floors in towns (bridges, building floors) are a known gap for T4a to register.
4. **New T22, captured-record goldens (K171 (6) for the item records):** G-P3-43 and G-P3-64. The tooling (`ro-pcap` converters) is parallel from the start; the goldens in `ro-game` come after T3.
5. **New T23, K179 evidence follow-ups:** each combat-side (b) row named above is applied when its evidence arrives, as code and a test or as a register update and a strike. A (b) row still open at Task 20 moves to Phase 8 (K179).
6. **T18 (official captures)** gains these steps:
   - shop refusals (G-P3-56);
   - town returns after a dealt hit, and after a hit taken from a player (G-P3-90);
   - a logout while dead (G-P3-95);
   - a kill of a monster with loyalty (G-P3-106);
   - a buffed damage sample (G-P3-111);
   - the level-4 monster kill (G-P3-127);
   - a wounded monster left alone (G-P3-131);
   - an official placed skill (G-P3-135);
   - a ranged monster's swing (G-P3-145);
   - the item flag of an item in the trade window (G-P3-29);
   - the equip-one-of-each-kind steps for the RE-3 live read (G-P3-66).

   With the trade's second character, it also gains a stealth cast (G-P3-132) and a resurrection (G-P3-134). Optional steps: `#a8` (G-P3-113), `#a7` (G-P3-129), and a sleep skill if a character has one (G-P3-133). K140 U-2 said no second official character existed in Phase 3. The T18 trade needs one, so the two-character rows depend on it.
7. **RE queue (`docs/phase-3/RE.md`):** add the new reads for G-P3-14 (the live combine), G-P3-17 (the `SetFrezePlayer` callers), G-P3-29 (the writer of item flag 18) and G-P3-124 (a client ground drop). Close RE-25 with `d1dd9dd9` and RE-21's store half with `1b4cbded`.
