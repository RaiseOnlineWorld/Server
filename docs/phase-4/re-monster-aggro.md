# Monster aggression — how a monster decides to attack (static decode, 2026-12-21)

Peer task (user sees it live): monster aggression is wrong — too many attack on sight and pile up; some should attack only when hit, some only as a group when one is hit, some be very aggressive. This decodes the client side (Ghidra + the AI data tables + the AI enums) and answers (a)–(d). No PII; monster ids/names are game data.

## 0. The one thing that changes how to read this

**The client's scan evaluator is a stub — the aggro decision is server-authoritative.** `MMO_Native_Player.AIScanTringer` (`0x145507DB0`) is a UFunction exec-thunk that tail-calls the pawn virtual at **vtable+0xEA0 = `0x1457745A0`**, and that body is **`mov al,0xff; ret`** (returns 0xFF). So on the shipping client the per-tick trigger scan does nothing; the real evaluation runs in the **dedicated server** (our `ro-game/src/ai/scan.rs`). `BT_GenericAI` (the behaviour tree every row points at via `behavior_tree_path`) is likewise interpreted server-side. What the client binary *does* hold and what is authoritative for the design:

1. the **enums** (scan type, behaviour type, message tag, group type) — verified;
2. the **data** (the 10 behaviour configs + their trigger lists per monster) — already imported in the Phase-3 tables `npc_ai_behavior` / `npc_ai_setting` / `npc_ai_trigger`;
3. the **hostility resolver** `isHostileTo` (`0x1457cbb90`) — a full client body (used for nameplate colour etc.), which defines what "enemy" (Dusman) means.

So this doc decodes **intent from data + enums + hostility**, and flags where the *server's interpretation* is the lever to fix the user's complaint.

## 1. The enums (verified, catalog `enums/rise/npc_world.toml` + `enums/blueprint.toml`)

- **`Enum_ScanType` / `EAIScanType`:** `Tag 0`, `TagDusman 1`, `TagDost 2`, `Dusman 3` (enemy), `Dost 4` (friend), `NONE 5`. ("Dusman" = TR *düşman* = enemy; "Dost" = friend.)
- **`Enum_BehaviorType`:** Idle 0, Follow 1, Flee 2, Patrol 3, Seek 4, **AttackMelee 5**, **AttackRanged 6**, Defend 7, Hit 8, Investigate 9, StopAll 10, GotoBox 11, SleepNpc 12.
- **`Enum_MessageTag`:** Talk 0, Lure 1, Threat 2, **Damage 3** (the "I was hit" message), Help 4.
- **`TagTrigerGroup`:** NOGroup 0, Family 1, OtherFamily 2, AisID 3.
- **`TagTrigerMoveType`:** UnMoveTarget 0, MoveTarget 1, Yok 2.

## 2. The data model (MonsterInfoDb `MonsterStructe.AISetting`, 1104 templates)

Each monster template carries an `AISetting` with **10 behaviour configs** (Idle, Follow, Flee, Patrol, Seek, AttackMelee, AttackRanged, Defend, Hit, Investigate) and scalar settings. Imported as three tables (Phase 3, `.superpowers/wt/p3-ci/docs/data/tables/`):

- **`npc_ai_setting`** (1104): `initial_behavior` (usually Idle), the attack/flee/follow distances and transitions, and the aggression scalars — **`agrry_mode` (`AgrryMode`, true in only 6 rows)**, `agree_delay_time`/`agree_maximum_health_damage`/`agree_maximum_health_threshold` (2 rows), and the **group** fields `idle_group_type` (`TagTrigerGroup`), `idle_group_radius`, `idle_group_move_type`, `idle_group_family` (`GroupFamily`, 0 in all rows).
- **`npc_ai_behavior`** (1104×10): per config `behavior_type`, `scan_type` (`Enum_ScanType`), **`target_tag_1`/`target_tag_2` = "Player" or "PawnAtack"**, the animation list, delay trigger.
- **`npc_ai_trigger`** (3875 = 2875 distance + 1000 message): the trigger elements that switch the AI to another behaviour. Columns: `trigger_list` ∈ {`WithinDistanceTriggers`, `BeyondDistanceTriggers`, `MessageTriggers`}, `actor_tag` (Player / PawnAtack / None), `behavior_to` (`Enum_BehaviorType`), `distance` (UE units = cm), `line_of_sight`, `scan_type`, `message_tag` (`Enum_MessageTag`). Health/LoseSight/OnSight lists are empty in every row.

## 3. (a) What makes a monster attack a player on sight, and at which distance

**A monster is on-sight-aggressive iff its `Idle` config has a `WithinDistanceTriggers` element whose `behavior_to` is AttackMelee(5) or AttackRanged(6).** That element's `distance` is the **aggro radius** and its `actor_tag` + `scan_type` the **target class**:

- **Attack a player on sight** = an Idle `WithinDistance` trigger with `actor_tag = "Player"` and `scan_type = Dusman(3)` (treat the player as an enemy) → AttackMelee/Ranged. The radius is `distance` (UE units ≈ cm).
  - Observed spread (your import): Player+Dusman @ **500 cm (5 m)** in 505 rows (normal melee aggro), Player+Dusman @ **3000 cm (30 m)** in 146 rows (the "very aggressive" ones), Player+Tag @ 200 cm in 13 rows. ~735 rows aggro in total.
- **A monster with no such Idle→attack `WithinDistance` trigger is passive** — it never aggros on sight; it only reacts to being hit (§6). 9 rows carry an *empty* Idle within-trigger that loops back to Idle = no aggro.

`line_of_sight` on the trigger (and `AttackSetting.RequireLineOfSight`) gate whether a wall blocks it. So the "attack-on-sight distance" is **per monster**, the `distance` of its Idle→attack within-trigger, not a global value.

## 4. (b) What `PawnAtack` + scan 0 (Tag) @ 10000 means

`actor_tag = "PawnAtack"` is **not** "a player seen on sight" — it is **a pawn that is attacking** (in combat). With `scan_type = Tag(0)` the match is scoped by a `TagTrigerGroup` (Family/OtherFamily/AisID), and `distance = 10000 cm (100 m)`. So the 64 rows (Cyclops 11020/11023/11027, 11004, 11007, 11017, 11032, 95024, 97007 …) switch Idle→attack **when a tagged pawn within 100 m is already fighting** — i.e. **assist / join-the-fight aggro over a huge radius**, not aggression toward a peaceful passer-by.

**This is the most likely cause of the user's "too many attack and pile up".** If the server evaluates a `PawnAtack` within-trigger the same way as a `Player`+`Dusman` on-sight trigger (i.e. "attack any player in range"), then every one of these 100 m monsters aggros the instant *anyone* starts a fight nearby, and they pile on. The fix is to treat `PawnAtack` as a **state predicate on the scanned pawn (is-attacking) + group scope**, firing only when a qualifying pawn is actually in combat — not as a plain proximity-to-player trigger. (The client can't arbitrate this — §0 — so it is a server-reading fix.)

## 5. (c) Is there another aggression field (act type / IsAggressive / tribe / faction)?

No scalar `IsAggressive` / `act_type` / `search_range` drives it — which is why those columns came in empty: **Rise encodes aggression in the Idle trigger lists, not a scalar flag.** The extras that exist:

- **`agrry_mode`** (`AgrryMode`, bool) — true in only **6 rows**; a special "aggressive mode" flag whose exact effect is still open (boss-AI, N-23). Candidate for the "very aggressive" class if you want a scalar override.
- **`agree_*`** scalars (`AgreeDelayTime`, `AgreeMaxHpDamege`, `AgreeMaxhpPercent`) — non-zero in 2 rows; "agree" = aggro thresholds (delay before aggro / HP-based aggro).
- **Enemy determination** is `isHostileTo` (`0x1457cbb90`, full client body). It decides whether a candidate is a `Dusman`, from: **nation/realm byte @+0x1297**, **faction byte @+0x208**, **NPC family @+0xf14** (family **180 (0xB4)** is globally hostile via `g_bNpcFamily180Hostile`; family 252 (0xFC) is special-cased for castle war), **clan/alliance id @+0xffc**, **actor-type @+0x1ff** (1 player, 2/3/7 NPC kinds), **is-NPC flag @+0x1e0**, plus castle-war (`g_bCastleDefenseWarActive`, alliance `+0x200`) and arena paths. A monster treats a player as `Dusman` through this (NPC-vs-player branch), so a `Dusman`-scan Idle trigger = "attack hostile players in range". The **family/tribe** is `GetNpcFamily`/`SetNpcFamily` (the +0xf14 family id).

## 6. (d) How group / assist works

- **Hit reaction (per monster):** the Idle config's `MessageTriggers` element with `message_tag = Damage(3)`: `behavior_to` = an attack behaviour → the monster fights back when hit (955 rows); = Flee → it flees (25 rows); absent / →Idle → no reaction (124 rows). So "attack only when hit" = a monster with **a Damage MessageTrigger→attack but no Player Idle WithinDistance→attack**.
- **Group assist:** `idle_group_type` (`TagTrigerGroup`): **`Family(1)`** rows (only 10) assist each other within `idle_group_radius`; `NOGroup(0)` rows do not. `idle_group_move_type` (`TagTrigerMoveType`) says whether the assisters move to the target. `idle_group_family` (`GroupFamily`) + `GetNpcFamily` give the family id the group/`AisID` scoping keys on (`OtherFamily` = a different family, `AisID` = a specific spawn/instance id).
- **The `PawnAtack`+Tag+group within-trigger (§4) is the other assist path** — a monster joins when a group-matched pawn is fighting within range. The `Help(4)` message tag is the "call for help" that a hit monster can broadcast to its group (its members' `MessageTriggers(Help)`→attack would join), distinct from `Damage`.

So the three behaviours the user wants map cleanly to data:
- **attack only when hit** = Idle has `MessageTriggers(Damage)`→attack, **no** `Player` Idle `WithinDistance`→attack.
- **group when one is hit** = `idle_group_type = Family` (+ `Help`/`PawnAtack` assist) and no broad on-sight trigger.
- **very aggressive** = Player+Dusman `WithinDistance` at a large `distance` (3000 cm rows), and/or `agrry_mode`.

## 7. Fix levers (server-side; the client cannot arbitrate — §0)

1. **Separate `PawnAtack` from `Player` triggers.** `PawnAtack` must require the scanned pawn to be *in combat* (and match the group scope), not fire on a peaceful player. Conflating them is the pile-up.
2. **Honour `scan_type`:** only `Dusman(3)` (and the hostility of `isHostileTo`) should aggro a player; `Tag(0)`/`Dost` are group/friend scans, not player aggro.
3. **Respect the per-row `distance`** (500 vs 3000) rather than a global aggro range, and `line_of_sight`.
4. The passive majority (no Idle→attack within-trigger) must stay passive and only honour their `MessageTriggers(Damage)`.

## 9. `isHostileTo` decoded for a monster looking at a player (peer follow-up)

`isHostileTo(A, B)` (`0x1457cbb90`) is a self-swapping loop; for the aggro scan it is called with **A = the monster (scanner), B = the player (candidate)**. The monster has its **is-NPC flag `+0x1e0` set**, which selects the NPC branch. Order of checks in that branch (first decisive one wins):

1. **Validity guards.** Monster not mid-destroy (`+0x5d & 2`), both actors have a live replication component (`FUN_1427d9e10`), player not null/pending, player targetable (`(*(+0x1060))(player) == 0`). Any fail → **not hostile**.
2. **Alliance (PvP-mode-gated).** Only if the server PvP-mode globals match (`_DAT_14c48d818`/`_DAT_14c48dbb8`): if **monster `+0xffc` > 0 AND player `+0xffc` > 0** → hostile iff `monster+0xffc != player+0xffc`. (A field monster's `+0xffc` is not set, so this is normally skipped.)
3. **Friend/exclusion list.** `FUN_14576e760(monster+0x57b)`; if the monster has such a list and the player is in it (`FUN_14576bdb0`) → **not hostile**.
4. **Faction/side byte.** If **player `+0x208` (faction) != 0** and **monster nation `+0x1297` ∈ {1,2}** → hostile iff `monster+0x1297 != player+0x208`.
5. **Family-180 rule.** If **monster family `+0xf14` == 180 (0xB4)** and the target is a player (`player+0x1e0 == 0`) → **return the global `g_bNpcFamily180Hostile`** (a ZONE_INFO flag — zone-controlled). 
6. **Nation/realm comparison.** Otherwise (and not the castle-war family 252 path), for the monster categories at `+0xf04` (0xB/0xC/0xD …) → hostile iff `monster+0x1297 != player+0x1297` (different realm/nation).
7. **Castle-war (family 252 / `+0xf04 == 0xFC`).** Alliance-id comparison under `g_bCastleDefenseWarActive` / `g_bCastleWarOwnerAllianceOnly`.
8. **Fallbacks.** If **monster `+0x1044` (realm/owner id) < 0 → return true (hostile to everyone)**; else compare the player's owner (`player+0x59`) / realm and return true/false.

**Where each field comes from in the monster data:**
- **`+0xf14` family** ← **`npc_stat.family_type` (`m_byFamilyType`)** — *verified copied to the actor `+0xF14`*. Enum `MonstersFamilyGroup` (1 Arachnida … 33 Reptile, 0 None); family **180 = 1 row**, 252 = 2 rows, 9 = 41 rows. The 180 rule is the only family-driven hostility and it is zone-gated.
- **`+0x1297` nation** ← the Nation enum. The monster DT only has `npc_template.nation_label` (free FText "Other"/"Protean Quest"/…, **null in 950 of 1104 rows**) — not the enum — so for almost all monsters the nation byte is unset/0. (`npc_stat.npc_group` / `m_byGroup` is a guessed "nation group", not confirmed to feed `+0x1297`.)
- **`+0x208` faction, `+0xffc` alliance, `+0x1044` realm/owner** are player/clan/castle-war concepts; the monster DT does not populate them for ordinary field monsters, so a field monster reaches the **`+0x1044 < 0` → hostile-to-all** fallback (step 8).
- `+0x1ff` actor-type and `+0xf04` category distinguish player(1)/NPC-kinds and gate steps 4/6; `npc_stat.npc_type` (`m_tNpcType`) is the merchant/function type, not an aggression field.

**So: how many of the 651 Player/Dusman Idle-trigger rows actually find a player hostile? — essentially all of them.** A normal field monster has no alliance (+0xffc), no nation (+0x1297; 950/1104 have no Nation label), and no realm/owner (+0x1044 < 0), so it falls through every faction/nation gate to step 8 and is **hostile to any player by default**. The only filtered cases are the ≤1 `family_type == 180` row (zone-gated by `g_bNpcFamily180Hostile`) and the handful of nation-bound guard NPCs. **Conclusion: hostility does NOT make the "aggressive" rows peaceful — the peer's "maybe many are peaceful to players" is FALSE for field monsters.** The user's pile-up is therefore driven by **the trigger `distance` (the 146 rows at 3000 cm) and the `PawnAtack` assist conflation (§4/§10), not by a hostility mismatch.**

## 10. What "a pawn that is ATTACKING" means for `PawnAtack` (peer follow-up)

The client scan is stubbed (§0), so the exact predicate is the server's to define; from the tag name + the `TagTrigerGroup` semantics + the data:

- `PawnAtack` scans for a pawn **in an attacking/combat state**, scoped by the config's group. But **`idle_group_family` (`GroupFamily`) = 0 in all 1104 rows** and **`idle_group_type` = `Family` in only 10 rows**, so the **64 `PawnAtack` trigger rows are overwhelmingly `NOGroup`** — there is no Family/OtherFamily/AisID group to say "attacking a member of my group."
- Under `NOGroup` the only coherent readings are: **(i)** any pawn attacking *anything* within 100 m, or **(ii)** a pawn attacking *this monster* (i.e. a retaliate/assist-self radius). **(i) produces exactly the user's pile-up** (every Cyclops within 100 m aggros the moment any fight starts); **(ii)** is tame (they only react when something hits them, which is already the `MessageTriggers(Damage)` path).
- For the groups that *are* set (`Family`/`OtherFamily`/`AisID`, the 10 Family rows), `PawnAtack` should mean "a pawn attacking a **group member**" — assist-your-kin within `idle_group_radius`.

**Recommendation for the fix:** treat `PawnAtack` as **(ii)/group-scoped** — fire only when the attacked target is the monster itself or a member of its `idle_group_type` scope — and for `NOGroup` do **not** aggro on any nearby fight. Reading it as (i) is the likely current over-trigger. (Needs the server rule / a live boss-AI confirmation to pin which the official server uses.)

## 11. Open / server-only

- **(corrected 2026-12-21, see §12)** The `BT_GenericAI` tree *is* shipped in the client — raw-cooked under `pakunpack/MMO/AI/AIBehaviorToolkit/Blueprints/BehaviorTree/` (tree, blackboard, 18 tasks, `BTD_MoveRange`, `BTS_SpeedDonus`). CUE4Parse decoded only the toolkit's BP/Enum/Struct into `zendecoded`, not the `BehaviorTree/` subfolder, which is why it looked absent. The node *structure* and wiring are therefore readable statically (done in §12). What remains server-side is only the **perception/scan predicate** that flips `BehaviorType` Idle→Attack (the client `AIScanTringer` is a `0xff` stub, §0); the authority for that is `ro-game/src/ai/scan.rs`, and this doc is the data/enum/hostility contract it must satisfy.
- `agrry_mode` (6 rows) and the `agree_*` scalars (2 rows) exact effect — boss-AI, still open (needs a boss-AI capture or the server rule).
- `PawnAtack`'s precise "is-attacking" predicate (any attack vs. attacking a group member) is inferred from the tag name + Tag/group semantics; a live/server confirmation would pin it.

## 12. The Idle wander loop — `BT_GenericAI` decode (peer aggression follow-up, 2026-12-21)

**Source:** `BT_GenericAI` + `BB_GenericAI` + the Task/Service/Decorator BPs, raw-cooked in `pakunpack/MMO/AI/AIBehaviorToolkit/Blueprints/BehaviorTree/`; plus `BP_SpawnerSlot`, `BP_AIC`, `BP_NPC_Base` in the toolkit. BT task bytecode is not CUE4Parse-decoded, so this is from each asset's FName/import table, string-referenced nodes, engine-node counts, and the parts that *are* decoded (`BP_SpawnerSlot` via kismet). The behaviour tree runs on the server, but it runs *these cooked assets* — reading them is reading the server's idle logic.

### 12.1 Tree shape (Idle branch)
`Is Idle?` (BB `BehaviorType == Idle`) → switch on `IdleType` (`Enum_IdleType`: `Stationary 0`, `RandomLocation 1`, `RandomWork 2`, `RandomTalking 4`):
- **`Random Location?`** (`IdleType == RandomLocation`, the wander case) → decorator **"Is Target Location Valid? / TargetLocation Is Not Set"** (`BTDecorator_Blackboard`, key `TargetLocation`) → **`MoveToIdleRandom`**.
- `Random Work?` → `BTT_DoWork`/`BTT_RandomWorkspace` (workspace actors, not wander).
- `Random Talking?` → `BTT_DoTalking`. `Stationary` → nothing.

Engine nodes present in the tree (byte-counted): `BTTask_MoveTo` ×1, **`BTTask_Wait` ×2**, `BTDecorator_Blackboard` ×1, `BTService` ×1 (= `BTS_SpeedDonus`), `BTComposite` ×2. There is **no** `GetRandom*` and **no** `MaxRandLocationDistance` node *in the tree itself* — the random point is computed in a task/pawn function (§12.3), and the tree only *moves to* and *waits on* the result.

### 12.2 Answers to the peer's questions

1. **Unit of `idle_random_location_delay` = SECONDS.** It is BB float key `RandLocationDelay` (from `IdleSetting.RandLocationDelay`), consumed by an engine `BTTask_Wait` (UE `WaitTime`, float seconds). Not minutes; not a bespoke unit. The guess "5 = 5 s" is correct. (`BTTask_Wait` also has an optional `RandomDeviation` in seconds — there are 2 Wait nodes — but there is **no `delay_random_deviation` column** in `npc_ai_setting`, so any deviation is a constant baked on the node, not data-driven. Exact node values need the decoded node props; see §12.4.)

2. **Wander is anchored to HOME (spawn), not current position.** The home anchor is BB key **`StartLocation`** = the pawn's `SpawnLocation` (confirmed: `BP_AIC::ChangeMoveFail` breaks `CharacterRef.SpawnLocation`; `BTS_SpeedDonus` reads `SpawnLocation`; `BP_NPC_Base` holds `SpawnLocation` + `MaxRandLocationDistance`). The random idle point is drawn within **`MaxRandLocationDistance`** (= `idle_maximum_random_location_distance`) of `StartLocation`. **Two radii, do not conflate:** `idle_maximum_random_location_distance` (Beast row 40021 = 1500 cm = 15 m) is the *wander radius*; `idle_maximum_slot_distance` (Beast = 7000 = 70 m) is the *leash* — enforced by `BTS_SpeedDonus`, which on tick computes `VSize(GetActorLocation − SpawnLocation)` and, when it exceeds `MaxSlotDistance`, raises `MaxWalkSpeed` to `MaxSlotSpeed` to hurry the monster back toward home.

3. **Navmesh-reachable-limited: YES.** The move is engine `BTTask_MoveTo` (pathfinds on the navmesh to `TargetLocation`). The toolkit's only random-point primitive is `K2_GetRandomReachablePointInRadius` (navmesh-*reachable*, the strict variant — proven in `BP_SpawnerSlot::RandomLocation`/`GetSlotRandomTransform`, which call `K2_GetRandomReachablePointInRadius(self, <origin>, out, Radius, ...)`). So an idle destination is always a reachable point on the navmesh within the radius, not an arbitrary sphere point.

4. **How often an idle monster moves:** one target per cycle. Flow: *TargetLocation unset* → compute a reachable random point ≤ `MaxRandLocationDistance` from `StartLocation`, set `TargetLocation` → `BTTask_MoveTo` (walk there) → `BTTask_Wait RandLocationDelay` s → clear `TargetLocation` → repeat. Effective period ≈ **(walk time to the point) + `RandLocationDelay` seconds**. With `RandLocationDelay = 5` that is ~5 s of standing plus the stroll — matching the server's "wander every 5 s" reading. So the server's `idle_random_location_delay = 5 s` / `idle_maximum_random_location_distance = 1500 cm` unit guesses are both **confirmed correct**; the one correction is that the 15 m is measured from **home**, and the separate 70 m leash is what actually bounds how far a monster can drift.

5. **Scanning is CONTINUOUS and independent of the wander delay.** The Idle branch carries exactly one service, `BTS_SpeedDonus` (the leash speed controller) — there is **no perception/scan service on the idle branch**. The `BehaviorType` Idle→Attack flip is driven by the server's trigger evaluation (the `WithinDistanceTriggers` / `Struct_ActorDistanceTrigger` + `TagTrigger` logic of §3, client-side `AIScanTringer` being a stub), which runs every server AI tick regardless of where the monster is in its move/Wait cycle. `RandLocationDelay` gates *movement*, never *perception*. (`InvestigateInterval` is a separate BB float — the re-scan cadence of the *Investigate* behaviour, i.e. searching after losing a target — not the on-sight scan.)

**Why a standing player gets piled on (mechanism, confirming the reviewer):** each monster perceives independently and continuously. A player who stops moving stays inside the on-sight trigger distance of every monster whose wander/leash brings it within range; each such monster fires its trigger on the very next tick — its 5 s idle Wait does not throttle perception — so wanderers converge one after another. This is inherent to continuous per-monster perception, not a bug in the wander timer. The lever is the on-sight trigger distance/predicate (§3, §7), not the idle delay.

### 12.3 The random-point computation (chain)
`StartLocation`/`SpawnLocation` (home, set at spawn on `BP_NPC_Base`) + `MaxRandLocationDistance` (BB key, referenced in `BP_NPC_Base`) → a reachable random point via `K2_GetRandomReachablePointInRadius` (the toolkit's sole primitive) → written to BB `TargetLocation`. `BTT_Move_Idle_HLM` then reads `TargetLocation` (`GetBlackboardValueAsVector`) and drives an async MoveTo (`CreateMoveToProxyObject`, `AcceptanceRadius`), with `AIMoveFailDead`/`StopActiveMovement` handling and a `BehaviorTransition` on finish. `BTT_Move_Idle_HLM` itself contains **no** `GetRandom`/`MaxRand` tokens, so the draw happens in `BP_NPC_Base` (or an engine helper) before the move, not inside the task.

### 12.4 Residual (small, needs a CUE4Parse decode of the raw BT assets)
- Exact node that calls `K2_GetRandomReachablePointInRadius` for idle (confirm `BP_NPC_Base` vs. an engine wrapper) and the exact origin arg (it is `SpawnLocation`/`StartLocation` by all surrounding evidence, but the call site itself is in undecoded bytecode).
- The two `BTTask_Wait` nodes' property values: which one is the idle-between-moves wait fed by `RandLocationDelay`, and whether its `RandomDeviation` is non-zero.
- To close these: CUE4Parse-decode `BehaviorTree/BT_GenericAI`, `Tasks/BTT_Move_Idle_HLM`, `BP_NPC_Base` into the `zendecoded` form, then read with `bp.py`. Everything above is from FName/import tables + engine-node byte-counts + the already-decoded `BP_SpawnerSlot`/`BP_AIC`.

## 15. LIVE — the client `BP_BehaviorComponent_C` is INERT (its values are class defaults; §12 stays the evidence) (2026-12-21)

**Correction (thanks to the server-side AI-row cross-check).** I first read a live monster's `BP_BehaviorComponent_C` and the values *looked* like they confirmed §12. They do **not** — they are the Blueprint **class defaults**, and the client never fills this component from the server's AI row (the client does not run the BT). So §15 is **not** evidence for the official per-monster AI values; **§12 (the BT asset + the `npc_ai_setting` table) remains the sole evidence** for the AI logic. What §15 *does* establish is that the client has no live AI data at all — a real, useful negative.

**Proof the component is inert:**
- **Config = exact class defaults.** Live Manki (`BP_NPC_Base_C` @0x7FF4BFC0A000, pawn `SpawnSSid` **52009**) read `IdleType=Stationary(0)`, `MaxRandLocationDistance=300`, `RandLocationDelay=10.0`, `IdleScanRate=3000`, `IdleBehaviorConfig BT=0/spd600`. `Default__BP_BehaviorComponent_C` (@0x7FF23ECB7A80) reads **identical** values (300 / 10.0 / 3000 / Stationary / BT0-spd600). The server's imported rows for Manki say otherwise (52009 passive, 10001 `idle_type=1`, dist **1500**, delay **5**, on-sight Player/Dusman@500) — so the live client values are defaults, not the row.
- **Runtime state is also inert.** The user attacked a kobold (`BP_NPC_Base_C` @0x7FF4BDFD2000, the player's `CurrentTarget` at pawn+13424, `SpawnSSid` **52015**). Its component still read **`IsAgree=false`, `AttackTarget=null`, `SeekTarget=null`, `SetTargetTime=0`, `CurrentBehaviorConfig` BehaviorType=0 (Idle)** — the client component does not reflect the aggro. The monster's visible attacking is driven server-side (replicated movement + the attack montages held in `MeleAtackAnimation`), not by this component's decision state.

**What therefore stands as real evidence (independent of the default values):**
- **The client does not run or receive the AI/BT.** `BehaviorComponent.BehaviorTree` (@3432) = **null**; config = defaults; runtime state stays Idle even when attacked. This firmly confirms §0/§11: the AI is server-authoritative; the client holds only an inert component (animation assets + delegates for local FX) and renders monsters via replicated transform/animation. (So a server reimplementation gets no help from, and owes no compatibility to, this client component.)
- **Field layout (reference only, values are defaults):** on `BP_BehaviorComponent_C` — `IsAgree`@193, `CurrentTagTrigerGroup`@194, `CurrentTagGroupRadius`@196, `TempCurrentBehavior`@496 (=0xFF idle), `IdleScanRate`@528, `CurrentBehaviorConfig`@1160, `IdleBehaviorConfig`@1336, `InitialBehavior`@2048, `IdleType`@2865, `MaxRandLocationDistance`@2872 (double), `RandLocationDelay`@2880 (double), `AttackTarget`@2656, `TargetsConsiderationRadius`@2664, per-behavior `Struct_BasicBehavior` configs (176 B each: Idle/Follow/Flee/Patrol/Seek/AttackMelee/AttackRanged/Defend/Hit). `RandLocationDelay` being a `DoubleProperty` is *type*-consistent with "seconds" (§12 #1), but the value (10) is a default, not proof.
- **`Enum_IdleType` live value map:** `NewEnumerator0=0` Stationary, `1=1` RandomLocation, `2=2` RandomWork, `NewEnumerator4=3` RandomTalking, `Enum_MAX=4`.
- **`Enum_BehaviorType` live value map** (from the component's enum objects + the per-behavior configs): AttackMelee config BehaviorType=**5**, AttackRanged=**6** — matches the `npc_ai_setting` doc (Idle 0 … AttackMelee 5, AttackRanged 6, Defend 7, Hit 8, Investigate 9).
- **`IsNpcSleep`** (pawn `BP_NPC_Base_C` @13968, `BoolProperty`) = false on both monsters — the offset is confirmed (item 8); seeing `true` needs an actually-sleeping monster. `SleepFx`@13976, `SpawnSSid`@13856, `SpawnLocation`(Transform)@13520, `RespawnTime`@13320, `SpawnerPlayerID/PartyID/ClanID`@4164/4168/4172 (=-1 for a normal monster), `CurrentTarget`@13424 (the monster's own target, and the player pawn's target field at the same name).

**Net:** §14 (watch a live monster's AI) can **not** be settled from the client — the client has no live AI state. It is **server-only** (capture of the server's own AI, or `ro-game/src/ai/`). §12 stays the authority for the AI contract.

## 7-09 — npc_agree_mode (scripted boss turns) (static, 2026-12-22)
Model: MonsterStructe.AgreeHpTurns[] → each turn has AgreeModeList[] → each mode = one scripted action (240 templates, 287 turns, 589 modes). These are boss HP/time **turns**, NOT the aggro switch (aggro = the Idle config's within-distance trigger). Server loads them into the AI profile; inert until the magic engine runs.
**Start condition** = `trigger_info` (`AgreeTringerInfo`, verified): 0 TimeTringer, 1 RandomTimeTringer, 2 HPTringer (3/4 MAX). Dist: HP 265, random-time 165, time 159. HPTringer fires while HP in [MinHpPercent..HpPercent] (0–1 fraction, 0.5=50%; 2 outliers store raw 70/40). Time/RandomTime: TringerWaitSeconds / RandomMin..MaxWaitSeconds. RangeAgree: RangeAgreeDistance + RangeAgree*WaitSeconds.
**Repeat** = `MaxTringerCount` (fires per life; HP triggers edge-latched per crossed line, reset at respawn). Region skills: RegionSkillCount + TringerRadius.
**Action** = `Mode` (`AIAgreeModeAtack`, verified 0..19): 0 TargetRegionSkill, 1 CenterRegionSkill, 2 RandomRegionSkill, 3 MultiAtackSkill, 4 FlaySkill, 5 FleeMode, 6 SpawnMonster, 7 DefanceSkill, 8 GotoTeleportTarget, 9 RecvTeleportTarget, 10 Stealth, 11 RangeAgree, 12 AtakSkill, 13 RangeHelpMonster, 14-18 Monoment*Spawn, 19 DeadSpawnMonster. magic_id=ModeSkillId (→content.magic). SpawnMonster/DeadSpawnMonster read npc_agree_spawn (spawn_npc_id, SpawnMonsterCount, SpawnRadius, Lifetime≈3600, RandomPercent≈1000, WaitTime). Most used: SpawnMonster 132, CenterRegionSkill 124, FlaySkill 102, TargetRegionSkill 100.
**0x84 health turn** [socket]: field `aiHpTurn` = turn_index (0-based into AgreeHpTurns — current scripted turn); carried by TCP 0x84/0x09 ACTOR_AI_HP_TURN_UPDATE + the 0x03/0x05 actor-entry short body (value 0 in every capture; aiHpTurn→turn_index inferred from names, not byte-proven).
**Montage + effect params** (MonsterStructe mode fields, client presentation): TringerAnim (montage), TringerNotityfFx (Cascade), TringerNotityfNiagra (Niagara), WaitAnim (bool wait-for-anim), SendNotityf (bool). Wire carriers = NPC_C multicasts: `MultiCastAgreModePlayAnim(AnimMontage)`, `MultiCastAgreeAlanSkill(TringerAnim, ArenaLocation[], SkillId)`, `MultiCastAlanEmiter(Fx, ArenaLocation[])`, `MultiCastAlanNiagra(ArenaLocation[], Fx)`, `MulticastAgreeReSpawmEmit/Niagara(Fx, ArenaLocation)`, `AIFlyAtack(SkillId, Location, TargetPawn, isTargetEffect)`. Open: DeBuffAgreeMode (bool), RandomMaxPlayerAtack (int), RandomPercent scale (1000).

## #3 (K219-2) — client monster data for Haddar/Hagard/Death Valley/Narun: no combat stats exist client-side (2026-12-22)

Scanned the full client monster catalog `data/database/monster-info.jsonl` (**MonsterInfoDb, 1104 rows**, of which 936 are real monsters `class=BP_NPC_Base_C`, the rest town NPCs/quest-givers). Result for the four requested fields (level / health / attack / defence):

- **There is NO level, HP, attack, defence or exp value anywhere in the client MonsterInfoDb** — a full recursive key scan over all 1104 rows returns **zero** genuine stat keys. The only combat-*adjacent* keys are AI tuning (`AttackMeleeDistance`, `AttackRangedDistance`, `AttackSpeed`, `NumAttacks`, `AgreeMaxHpDamege`, `AgreeMaxhpPercent`, `agreeHpTurns`, `HealthTriggers`). These are behaviour thresholds, not stats.
- The only other client monster table is **`DT_MonsterVFXInfoDB`** (VFX only). There is **no client NpcTable / bestiary / codex** with stats. 

So the import is not missing any client-side level/HP/ATK/DEF for these (or any) regions — those are 100% server-side (`NpcTable`), consistent with the standing rule. "A value that was not there is an answer too": the four stats do not exist in the client for Haddar (41 placements), Hagard (41), Death Valley (43) or Narun (27).

**What the client DOES hold per monster** (not stats, but may be absent from a server-stats import — offer if useful): `aiSummary` (aggroDistance, idle/melee/ranged movement speeds, melee/ranged attack distances, targetsConsiderationRadius, groupType/groupRadius, behaviorTree), `agreeHpTurns` + `AgreeMaxHpDamege`/`AgreeMaxhpPercent` (scripted boss-phase HP triggers — populated only on bosses, empty on trash), `meleeSkillWaitDelay` (e.g. `[1.0, 20.0]`), `rangeSkillDelay`, `npcRank`, `npcTitle`, `familyType`, `nation`, capsule/pawn dims, `worldMapPlacements` (spawn coordinates per region), `sItem`. Name plates = `npcTitle`/`npcRank` (both 0 for ordinary monsters). The bestiary draws from these same rows (no extra stat store).
