# Phase 4 closing scan (K215 (3))

First scanned on 2026-12-23 on `phase-4-item` e20a6f876, while batches 4-A to 4-D and the skill matrix `phase-4/p4-skills` still waited for their tests. **Brought up to date on 2026-12-24** on `phase-4-item` e06d2ac2b, the tree pushed as `main` 5c7cacadc (push 4). This scan only reads files. Nothing was built or run. "Closed" repeats what the row, the code's report or a green job says. It was not proven again. **Audit rows added on 2026-12-24** on `phase-4-item` c2dd35a32: the read-only closing audit of the closed phase (section 12) gave Phase 9 rows P9-300 to P9-333 and carried lines P4-C40 to P4-C70; the decisions are brought to K312.

**Rule:** each row is either done, or it stands in the plan of the phase that owns it. A row that no later task owns goes into the Phase 9 list (K277). Carried lines have an id `P4-C<n>`. They stand under "Carried by the Phase 4 closing scan" in the plans of Phases 5 to 8. A carried line that Phase 4 closed after all is struck there with its commit.

## 1. Result

| Source | Rows looked at | Outcome |
|---|---|---|
| Protocol matrix, phase 4 | 122 | 122 implemented and tested, `closed_phase = 4`, codegen check green (section 2) |
| Gap lists (`phase-0`, `phase-1`, `phase-3`) | every row without a closing mark, by script (2026-12-23), and the rows changed since | the open Phase 4 rows stand in a later plan, except those of section 3 |
| Skills (Task 38) | 1,891 skills | section 4 |
| Work since the draft | batches 4-A to 4-E, the post-push merges, RE answers, play | section 5 |
| Decisions K280 to K312 | 32 | section 6 |
| Plan boxes | Tasks 1 to 41 | section 7 |
| Carried lines | P4-C1 to P4-C70 | section 8 |
| Phase 9 list | rows of phase 4 | section 9 |
| Branches of this phase not merged | 1 (`phase-4/p4-skills`); three deleted by K308 (10) | section 10 |
| Closing audit of 2026-12-24 | 37 findings (2 high, 11 medium, 24 low) in 34 Phase 9 rows | section 12 |
| Guessed values | `docs/phase-3/guessed-values.md` holds Phase 4's too | K306 (1) approves the 47 Phase 4 guesses as a whole; they stay `guessed` until measured. Phase 8 T28 observes them, and T33 shows the whole register to the user |

## 2. The protocol matrix

- Phase 4 has 122 rows: 0 `none`, 0 `stub`, 122 implemented with a test. `catalog/implementation-matrix.toml` has `closed_phase = 4`, and `closed_phase_records_are_implemented_and_tested` passes in the gate run.
- `ClinetSendWebShop` was built in batch 4-B and is verified on 17.0.0 by a recording.
- `ServerPremiumReloadShop` has phase 8 and no code. Phase 8 T27 refuses it (P4-C25, P9-255).
- Client 17.0.0 states of these rows: 39 `verified (17.0.0)`, 81 `to check again (17.0.0)`, and 2 `not in 17.0.0` (`ServerChangeLocamatif`, `MultiChangeLocamatif`). The rows to check again follow the switch to the new client (P4-C1, Phase 5 T1c) and the trials of P9-134.

## 3. Gap rows no plan named

| Row | Outcome |
|---|---|
| G-Q-28 to G-Q-76, the open ones (code quality) | Phase 8 T36 (P4-C21) |
| G-P4-180, G-P4-181 | built in batches 4-B and 4-A (G-P4-181 closed by Task 37); the rest of G-P4-180 was P4-C30, which K294 closed |
| G-P4-190, G-P4-196, G-P4-197 | Phase 8 T28 (P4-C26) |
| G-P4-195 | Phase 8 T27 (P4-C25) |
| G-P2-17, G-P2-33, G-P3-132, G-P4-22, G-X-09 | their own text settles them; only the closing mark is missing. Phase 8 T33 strikes them |
| G-P4-83 (the pet's actor) | seen in the game on 2026-12-23 (spawn, loot, town return, sent away); only the mark is missing (P9-238 is answered). Phase 8 T33 strikes it. The owner's death, logout and zone change are play rows (P4-C33) |
| G-P2-11, G-P2-15, G-P3-12, G-P3-13, G-X-07 | index rows of an older list, continued by later rows |

## 4. Skills

Task 38b gave every skill a verdict, entered in `data/skill-matrix/reviews/` on `phase-4/p4-skills`. **That branch is not merged.** It holds the matrix tool, its pages and its CI check (Task 38a). It last took in `phase-4-item` before batch 4-E. Its merge and a regeneration are P4-C32 (Phase 5 T1). Until then, the rows with `none` or `stub` cannot be listed from the matrix itself. The list below comes from the reports.

| Group | Outcome |
|---|---|
| Text against data | the server follows the data (K241 (2), K290 (4)); the matrix marks the row "text differs"; a recording that shows otherwise corrects it |
| Built in batch 4-C (b2935bc28) | slow on monsters, chances of slow and stun, flat damage, HP return, finisher, the warriors' passives, critical chance, charge triggers, Camouflage, Slide, reflecting shields, MP regeneration, twenty more kinds of buff, item levels, monsters' skills, the stun's record |
| Built after the draft | blind stops skills and basic attacks, not item uses (K281, K282; fa59caa1f); the 43 proposed swing skills of monsters, on and `guessed` (K280, P9-249); the staff scroll and the B5 tail order; 18 placed skill actors (K290, SK-1 8c6b09d2c), with the shapes of their blueprints (SK-1b 7f4067b70); unlocked skills load from the database (K295, batch 4-E); the dagger setups of Slide and Savage and the stun victim's HP cap (play audit, batch 4-E); the gear-score brackets of a critical hit (skills-survivors 9f121d597) |
| Party skills | Phase 6 T7b (P4-C10 to C13); K290 (3): friendly placed actors act on the owner until T7b |
| Food for gathering | Phase 5 T15b (P4-C2) |
| Quest skills, runes | Phase 5 T8, T16, T3 (P4-C3, C4) |
| Procs of worn sets (Red Dragon Breath among them) | Phase 7 T38 (P4-C15) |
| Monsters' held turns, marks on the ground, proposals | Phase 7 T13 (P4-C16 to C18) |
| Placed actors still refused (11 rows without a row of numbers) | Phase 8 T28, T26c (P4-C23) |
| The rest, Pyrestorm's weapon effect among them | Phase 8 T26c takes every row that is still `none` or `stub` (P4-C24) |
| The user's ticks of skills played (38d) | the user's; Phase 5 T20 with the other play rows (P4-C33) |

## 5. Done since the draft

Every merge below went into `phase-4-item` after its own green job. The leak grep found 0 hits each time.

| Work | Merge | Proof |
|---|---|---|
| Batch 4-A: levels, experience cut, shop effects (Task 37), official values | 108f08b79 | effects-review2, 4,383 tests, 27 mutants killed |
| Batch 4-B: items, web shop bag, bound hours, pets as actors, end times (Task 39) | ac86b4d00 | batch-items-2c; the 20 + 3 deferred mutants of that job all killed |
| Batch 4-C: skills of every class, buff kinds, stun and slow, monsters' skills | b2935bc28 | batch-skills-3; 2b killed both survivors |
| Batch 4-D: client 17.0.0 login, town NPCs as actors, layer 2026-12-17 (Task 41) | 897504ceb | batch-17-8; all 857 call indexes proven from the dump |
| Snapshot of client 17.0.0 (K264) | 8c8741d4a | snap17 import green |
| The joined tree's fixes, M1 by K267 | 117c1ff64 | p4-full-a 4,599 tests, joined-fix runs |
| After push 1: client game database (K265), drop chances on 17.0.0 lists (K266), skill mutant survivors, values of the statistics engine (K268) | 79a146b65, a01de7629, 9f121d597, 21a1d4c98, 937f654e2 | p4-post-push 4,794 of 4,795 + heavy; p4-fix-report 23 of 23; official-values-k268 47 |
| The fishing pass after the tick's effects (no dupe) | f8d2636d9 | p4-fishdupe2, 184 of 184 |
| Skill gaps K280 to K282 | fa59caa1f | p4-skillgaps-fix2 |
| New character gift (K284) | 865127ba6 | p4-newgift |
| Play fixes: place-chosen skills, right-click routing (K287) | ecf4d400f | p4-playfix-6 |
| Placed skill actors SK-1 (K290), SK-1b shapes | 8c6b09d2c, 7f4067b70 | p4-skillactors-fix1, p4-skillactors-2 |
| Actors in World Partition cells (anvil, fishing areas) | 40a5b66d6 | p4-anvil-1 |
| Shop home paged like the official page | 9747a1306 | p4-shophome-4 |
| **Batch 4-E** (`phase-4/batch-play2`), rounds 1 and 2: Fortune Teller one reward (K294), emote kind 223 routing, unlocked skills (K295), audit tests of play rows 11-25, anvil cell (K297, export v7) | 3538e4b44 | round 1 was red on one catalog test, so later scopes did not run; round 2 green: quick 4,013, db 449, golden 225, codegen, heavy 180 |
| **Batch 4-E, round 3** = the Phase 4 gate: matrix sweep (coverage markers, 6 rows raised to verified), ground heights for every server-chosen position (K306 (1)), pet name in the first open | 983f743e0, e06d2ac2b | quick 4,033, db 449, golden 225, codegen, deny, uexport, heavy 180, full 30 (quick was rerun after a format and a CI-class fix) |
| RE answers of the peer (B5, B8, B10, SK-1 to SK-7, SK-1b, C2 to C7, A1, A2, A5, A11, CanAttack, Fortune Teller, ExchangeResult codes RE8-14, the live sittings, the Phase 9 static batches 1 to 14, the master queue sweep) | 25 merges from a131751c9 to e1e011980 | docs only; the peer's static loop ended on 2026-12-24 ("both lists fully accounted"); left: one live sitting with the user and recordings |

**Play results** (`.superpowers/sdd/plans/PLAY-TEST-PHASE-4.md`, client 17.0.0, builds 8c8741d4a and 41655f58b):
- **Confirmed:** stat point spend; premium end time; level up; bank between two characters; player trade; fishing at Dorion; the pet (register, call, loot, back to town, sent away); the Quiver of Eternity; an extra bag; Repair Hammer and Magic Hammer; Magic Puppet and a five-minute ROW Assistant run; the assistant using an open skill that is not on the bar; Rapid Arrow, Quick Shot, Triple Shot, Penta Shot, Frost Arrow's slow, Explosive Bolt, Camouflage; mount with Dash; Dorion's anvil (early evening); web shop rows 1 to 7.
- **Found and fixed:**
  - the shop window did not open (hosts line);
  - place-chosen skills landed at the caster;
  - emote registration by right-click failed;
  - the Fortune Teller's wheel spun forever with a full bag;
  - the anvil was refused at 7 m (its World Partition cell);
  - the pet's name was missing at the first summon;
  - the shop home was too full.

  Every fix is merged and green in the gate tree. **None was played again yet.** The list "Next build to try (7dd978a3e)" holds them (P4-C33), except the place-chosen skill fix and the one-chest right-click check of the "NEXT BUILD (p4-playfix)" list, which the audit found missing (P4-C51, P9-312).
- Rows 11 to 25 were not played: the user asked for an adversarial audit of their tests instead. It found one wrong (Slide refused: unlocks never loaded, now K295) and seven weak rows. Batch 4-E strengthened them.

## 6. Decisions K280 to K312

| K | Subject | Phase 4 state | Owner of what is open |
|---|---|---|---|
| K280 | 43 monster swing skills on | built (fa59caa1f) | `guessed` each: P9-249 |
| K281, K282 | blind; party skills | blind built (fa59caa1f) | party skills Phase 6 T7b (P4-C10) |
| K284 | new character's gift | built (865127ba6) | item numbers `guessed`: P9-297 |
| K285, K288 | gathering spawn points and respawn times from recordings, two tables | not Phase 4 code | Phase 5 T15b (P4-C37) |
| K286 | the fan guide's data may enter the repository | the guide-rows check skips `docs/research/guide/` (7cefc4da9) | — |
| K287 | right-click items, skill book, shop test | (1) built (ecf4d400f); (2) the book is Phase 5 T16 (P4-C3); (3) process | — |
| K289 | server-wide event state (`zone_id` NULL) | not Phase 4 code | Phase 7 T24 (P4-C38) |
| K290 | placed skill actors | built (8c6b09d2c, 7f4067b70) | 11 refused rows, the trail's rule: P4-C23; party: P4-C10 |
| K291 | every client GM command | not Phase 4 code | Phase 8 T21 (P4-C35) |
| K292 | clan points in the member window | not Phase 4 code | Phase 6 T10 (P4-C36) |
| K293 | GM punishments; skill-book right-click | (2) not yet: the right-click is still refused with the line of K287 (2) (`instance/skill_quest.rs`) | (1) Phase 8 T19 (P4-C35); (2) Phase 5 T16 (P4-C3) |
| K294 | a chest gives one item | built (batch 4-E, 3538e4b44) | play (P4-C33); the codes of a refusal: P9-296 |
| K295 | unlocked skills load from the database | built (batch 4-E) | new unlocks Phase 5 T8, T16 (P4-C4) |
| K296 | push without asking when all, full are green | pushes 3 and 4 made by it | — |
| K297 | the anvil's cell | built (batch 4-E, export v7) | wire form `guessed` until the upgrade session: P4-C34 |
| K298 to K305 | Phase 9 questions, batches 1 to 8 | the Phase 9 rows are marked answered | their phases. For Phase 4: K302 (3) answers P4-C18, K304 (1) closes G-P4-73 as is, K304 (5) brings the upgrade session (P4-C34), K305 (2) is Phase 8 T35, K305 (3) approves the K218 moves |
| K306 | Phase 9 batch 9 | (1) ground heights from the maps built (round 3); the 47 guesses approved; (3) the Quiver's 30 days built in 4-B | (4) a GM's nation change of a clan member: Phase 6 T10 (P4-C36). Five town points without ground (two of Tarron Camp, three of Sevenfold) are left over in the map, and are skipped by K306 |
| K307 | no conversion of old saved positions | nothing is built | — |
| K308 | noon questions of 2026-12-24 | (1) **Phase 4 is accepted** (push 4, 5c7cacadc), the open items carried; recorded in the acceptance report. (10) the three superseded branches are deleted (section 10) | (2) the old drop slots: Phase 5; (3) Phase 7; (4) Phase 6; (5) to (8), (11) Phase 8; (9) the live rows gather in the Phase 9 list |
| K309 | bingo, panel, announcements, GM | not Phase 4 code; (2) to (7) built on `phase-8-ahead`, (6) for a GM's session | (6) is GM-only by the question asked, built on `phase-8-ahead` 2c0610b3c (merged 1b2140dfb); a binding for every account is not decided (P9-300, answered) |
| K310, K311 | rare-drop announcement details; the bingo chip | not Phase 4 code | Phase 8 T27; Phase 7 T29 |
| K312 | Redemption Scroll and Export Character Scroll are built; the export tables approved; T19 and Q15 follow K245 (2) | sold and refused since Phase 4 (audit A-2, D-5) | Phase 8 T17, T19 on `phase-8/k312-scrolls` (P4-C40, P9-304) |

## 7. Plan boxes that stay open

| Box | State | Target |
|---|---|---|
| T3, three refactors | not started | Phase 8 T36 (P4-C21), as the plan's own note says |
| T11 parity and T20 "upgrade parity passes" | the protocol and test are written; the official attempts were never made | Phase 8 T28b, the upgrade session of K304 (5) (P4-C34) |
| T15 (E2E-B, E2E-C), T17 (parity samples) | not run | Phase 8 T28, T32, T33 (P4-C22) |
| T16, T40 tools (drop sample, the recording readers) | the generator `tools/capture-content` is here. The readers `tools/drop-tables` and `tools/monster-stats` are on `phase-8/t28a-evidence` | Phase 8 T28 (P4-C31, P9-122) |
| T18 (official captures) | not made | Phase 8 T28b |
| T40, "every monster measured well enough" | the Spider's chances and the statistics engine's values are merged; monsters' skills are the `guessed` proposals of K280 | Phase 8 T28; P9-249, P9-260 |
| T38a, T38c | the matrix lives on the unmerged `phase-4/p4-skills` | Phase 5 T1 (P4-C32); the open rows by section 4 |
| T38d | the user's | Phase 5 T20 (P4-C33) |
| T41 box 2, the old/new comparison for the user | the snapshot is merged; no comparison page for the user was found | Phase 5 T1c (P4-C1) |
| T41 box 3, switch of the default build | the dev server and its database run 17.0.0 (K261); the 17.0.0 usmap is in use; the repository moves in Phase 5 (K272 (2)) | Phase 5 T1c (P4-C1) |
| T19, skill tree in play (points at level 80, activation, reset, tree gate) | stat and skill points seen on 2026-12-20 and a stat point on 17.0.0; reset and tree gate not reported | Phase 5 T20 (P4-C33) |
| T19, steps 1 to 7 never tried | the cart and sending to the game were played (shop rows 3, 5); the rest was not | Phase 5 T20 (P4-C33) |
| T19, the three bugs of 2026-12-23 | fixed and green in the gate tree, not played again | Phase 5 T20 (P4-C33) |
| T19, set and rune bonuses, bag to bag, last chest of a stack | deferred by the user | Phase 5 T20, steps 18 to 20 |
| T19, monsters that join a fight (K205) | deferred by the user | Phase 7 T11b, T32 |
| T20 acceptance | anti-dupe, the matrix and `all,full` are green; parity is not | parity: P4-C34 |

**Phase 3's acceptance was never run** (`docs/phase-3/acceptance-report.md` is a placeholder). K181 closed that phase with open items. Phase 8 T33 runs the scripts of every phase on the final code (P4-C22).

## 8. Carried lines

The lines P4-C1 to P4-C31 stand as before, with these changes made in the later plans:

| Id | Change |
|---|---|
| P4-C1 | notes added: the dev database already runs 17.0.0 (K261); the repository moves in Phase 5 (K272 (2)); the migration number 9002 of the 2026-12-17 drop chances is renumbered when it moves; `map_anvil.cell` then comes from the import |
| P4-C3 | K293 (2): the right-click of a skill book does nothing, as on the official server; skills open only from the skill window. Today it is refused with a line |
| P4-C4 | K295: skills already unlocked work now; new unlocks stay with T8 and T16 |
| P4-C5 | note: `phase-4-item` keeps its own copy of `tools/drop-list-chances/generate.py`; Phase 5's change is taken when Phase 4's chances are generated again |
| P4-C15 | Red Dragon Breath (a set proc on damage received), found by the play audit, is one of its rows |
| P4-C18 | the question is answered by K302 (3): not back to back, a wait between two stuns, `guessed` |
| P4-C23 | 18 placed skills are built (K290, SK-1b); 11 stay refused; the trail's rule stays `guessed` |
| P4-C24 | blind is built (K281, K282); Pyrestorm's weapon effect is added |
| P4-C30 | **struck**: every chest gives one item (K294, batch 4-E 3538e4b44); the chances stay `guessed` (P9-262) |

New lines:

| Id | What is carried | Target |
|---|---|---|
| P4-C32 | The skill matrix (Task 38a): merge `phase-4/p4-skills`, regenerate it over batch 4-E, skill gaps, skill actors and K295, let its CI check run; its `none` and `stub` rows go to the owners of section 4 | Phase 5 T1, step 1 (before T16 step 3 regenerates it) |
| P4-C33 | The Phase 4 play rows not yet played, played before the Phase 5 list. They are listed after this table | Phase 5 T20 |
| P4-C34 | Upgrade parity (Tasks 11, 20) and the anvil's wire form (K297): the official upgrade session at Dorion that the user records (K304 (5)) | Phase 8 T28b |
| P4-C35 | Every GM command of the client (K291) and the punishments /Mute, /DisableAttack, /Banned until their Un… command (K293 (1)); written on `phase-8/gm-chat-commands` | Phase 8 T21, T19 |
| P4-C36 | Clan points and the donated pool in the member window (K292, `guessed`); a GM's nation change of a clan member removes it, a leader is refused (K306 (4)) | Phase 6 T10 |
| P4-C37 | Gathering spawn points and respawn times from the recordings, two tables (K285, K288); written on the Phase 5 side | Phase 5 T15b |
| P4-C38 | Server-wide event state, `zone_id` NULL (K289); written on the Phase 7 side | Phase 7 T24 |
| P4-C39 | The test-only Paladin coefficient copies differ from the `COEFFICIENT` table (no effect on the server; noted at the K268 fit) | Phase 8 T36 |

Lines of the closing audit of 2026-12-24 (section 12). Each stands for its Phase 9 row, which holds the evidence and what settles it; the owner phase carries the line in its plan's "Carried by the Phase 4 closing scan" table when it takes it in:

| Id | What is carried | Target |
|---|---|---|
| P4-C40 | P9-304 (medium; audit A-2, D-5): Build K312 on phase-8/k312-scrolls: export transfer (T17) and jail with the Redemption Scroll (T19); correct T17/T19/Q15 text | Phase 8 T17, T19 |
| P4-C41 | P9-301 (low; audit D-4): Add register rows for c2s 0x33 mount_change_type and ServerUprageItemBp.TypeValue; mark TypeValue 1 verified (play) | Phase 5 T1 |
| P4-C42 | P9-302 (high; audit B-1): Map Expiration::Minutes to opening time + minutes in loot::chest::expiry; test a timed chest lot | Phase 5 T1 |
| P4-C43 | P9-303 (high; audit C-1): Ground the type-18 dash end with GroundGrids::player_stepped; refuse NoDestination before the charge; real-grid tests | Phase 5 T1 |
| P4-C44 | P9-305 (medium; audit A-8): Add three tests: trade ends with the no-room text on gold cap, weight and slots; nothing written | Phase 5 T1 |
| P4-C45 | P9-306 (medium; audit B-3): Write economy_log rows for the start gold and items in the character creation transaction; DB test | Phase 8 T27 |
| P4-C46 | P9-307 (medium; audit C-2): Ground the portal exit at placement, refuse an exit without ground before the charge; register row; real-grid test | Phase 5 T1 |
| P4-C47 | P9-308 (medium; audit C-3): Apply NO_TELEPORT to the dash, the portal (cast and pulse) and the Swap target; tests | Phase 5 T1 |
| P4-C48 | P9-309 (medium; audit C-4): Judge Escape's town-return refusals and the placed-actor cap before the MP/cooldown charge (or refund); same-pass tests | Phase 5 T1 |
| P4-C49 | P9-310 (medium; audit C-5): Add instance-level real-grid tests for skill warps, Escape, cross-zone gate, GM zone transfer and channel move | Phase 5 T1 |
| P4-C50 | P9-311 (medium; audit C-6): Make a missing grid for a level with town or arrival points a boot error; update boot messages; boot test | Phase 5 T1 |
| P4-C51 | P9-312 (medium; audit D-1): Add (a)-(c) to P4-C33; test 0x29 + Server_ExchangeItemRun for one slot in one tick | Phase 5 T20 (play), T1 (test) |
| P4-C52 | P9-313 (medium; audit B-6, D-3): Rewrite or strike register rows 39 and 104 to K294; fix the opening/ChestOpening doc comments | Phase 5 T1 |
| P4-C53 | P9-314 (medium; audit D-6): Enter the 17.0.0 played marks; re-judge the 55 wrong and 64 text-against-data verdicts after the p4-skills merge | Phase 5 T1 (with P4-C32) |
| P4-C54 | P9-315 (low; audit A-1): Write economy_log kind 4 for the awakening's Action Points; test | Phase 6 T18 |
| P4-C55 | P9-316 (low; audit A-3): Move Quiver of Eternity and the 22 emotes from NOT_BUILT to WITHOUT_A_MAGIC | Phase 8 T27 |
| P4-C56 | P9-317 (low; audit A-4): Add the clan discount to upgrade::fee_of and the gate cost; tests | Phase 6 T10, T12 |
| P4-C57 | P9-318 (low; audit A-5): Rename IsResetQuest to IsOnlyGradeUpdate in the RE note and the register row | Phase 5 T1 |
| P4-C58 | P9-319 (low; audit A-6): Refuse a Rearrange with weight_in > 0 that does not fit at apply; two-moves-one-tick test | Phase 5 T1 |
| P4-C59 | P9-320 (low; audit A-7): Kick or reload the stale serial holder, not the committer; test the owner re-enters | Phase 5 T1 |
| P4-C60 | P9-321 (low; audit A-9): One test per trade offer refusal: StackFull, Full, refused items, gold | Phase 5 T1 |
| P4-C61 | P9-322 (low; audit A-10): Add zone transfer, stall, gathering and enemy-nation cases to the trade-end test | Phase 5 T1 |
| P4-C62 | P9-323 (low; audit A-11): Test the bank inventory_full refusal and its order against too_heavy | Phase 5 T1 |
| P4-C63 | P9-324 (low; audit A-12): Map the SOLD_OUT conflict to PurchaseRefusal::SoldOut for Action Point and gold purchases; test | Phase 8 T27 |
| P4-C64 | P9-325 (low; audit A-13): Remember refused expiry serials until the next entry; test | Phase 5 T1 |
| P4-C65 | P9-326 (low; audit A-14): Pass the injected clock to the start-item expiry and the animal-entry deletion; fake-clock test | Phase 5 T1 |
| P4-C66 | P9-327 (low; audit B-4): Compute the anvil paid chance in exact integer arithmetic; boundary tests | Phase 5 T1 |
| P4-C67 | P9-328 (low; audit B-5): Apply is_busy and the zone-transfer check in open_chest; reply BusyOrDead; test | Phase 5 T1 |
| P4-C68 | P9-329 (low; audit C-7): Take Escape's town points and NPC ground from the zone net's level | Phase 7 T24 |
| P4-C69 | P9-330 (low; audit D-2): Add the unplayed parts of play rows 8, 29, 30 to P4-C33 | Phase 5 T20 |
| P4-C70 | P9-331 (low; audit D-9): Strike G-P4-18 in the phase-0 gap list with the Task 33 commit | Phase 8 T33 |

The play rows of P4-C33:
- The list "Next build to try (7dd978a3e)":
  - the Fortune Teller gives one reward, every chest one item;
  - emote registration by right-click;
  - unlocked quest skills (Slide) cast;
  - the anvil works next to it;
  - the shop home shows 12 cards a page;
  - placed skill actors show their real areas;
  - landing on the ground;
  - the pet's name shows at the first summon.
- Task 19:
  - steps 1 to 7;
  - the skill tree box.
- The pet with the owner's death, logout and zone change (the rest of G-P4-83).
- Play rows 11 to 25 (audited, not played).
- Play rows 32 to 58, except those confirmed (section 5).
- The user's skill ticks (38d).

## 9. The Phase 9 list

- New row **P9-297** (guessed values, phase 4): the item numbers of a new character's gift (K284) until a recording of a new character's first entry shows the official set.
- New rows **P9-300 to P9-333** (phase 4) from the closing audit of 2026-12-24 (section 12): P9-300 a question to the user (answered at once: K309 (6) is GM-only), P9-301 a guessed value, P9-302 to P9-333 other gaps (P9-332 and P9-333 answered at once).
- Answered by the RE peer on 2026-12-24: P9-093 to P9-099 (`7e81d77a2`), P9-102, -104, -105, -109, -110, -119 (`1baa578a4`), P9-106 (`11b663b1d`). Of the live rows only P9-089 (phase 8) stays open.
- The phase 4 rows of the list are the "to find" of this phase:
  - static RE P9-001 to P9-087, mostly answered or waiting for Ghidra on a finished analysis;
  - live RE P9-090 to P9-105, one sitting with the user;
  - recordings P9-121 to P9-186 and P9-296;
  - measurements P9-258 to P9-263 and P9-269;
  - the open question P9-232.
- The counts at the end of the list were refreshed. K298 to K306 answered 39 of the 40 questions to the user without the counts being changed.

## 10. Branches of this phase not merged

| Branch | State |
|---|---|
| `phase-4/p4-skills` | real work (Task 38a, the 38b verdicts): P4-C32 |
| `phase-4/p4-effects` | two test commits whose content `phase-4-item` holds in a later form (79 gains to level 80); superseded |
| `phase-4/item-evidence` | one regeneration of the protocol code on an old base; superseded |
| `phase-4/build-17-report` | an older version of `docs/phase-4/build-17-report.md`; `phase-4-item` holds the newer one (fb93eacec); superseded |

The three superseded branches were deleted by K308 (10). `phase-4/re`'s last commit (1baa578a4, the answers of P9-102 to P9-119) is merged into `phase-4-item` (c2dd35a32). Only `phase-4/p4-skills` stays (P4-C32).

## 11. Questions

The three open questions of the draft are answered:
- Spider Queen's stun: K302 (3);
- the Phase 4 guesses: K306 (1);
- the K218 moves: K305 (3).

What the user still holds:
- the play rows of P4-C33;
- the skill ticks of 38d;
- the upgrade session of K304 (5);
- the live RE sitting;
- P9-232.

## 12. The closing audit of 2026-12-24

After the acceptance (K308 (1)) a read-only audit of the closed phase ran in four areas on `phase-4-item` cfd3b897e: items (A-1 to A-15), upgrade, chests and shop (B-1 to B-6), skills and ground (C-1 to C-7), coverage and forgotten items (D-1 to D-9). The reports are local (`.superpowers/sdd/phase-4-audit/`); the routing of the code fixes is `.superpowers/sdd/phase-4-audit/ROUTING.md`.

| Outcome | Findings | Phase 9 rows |
|---|---|---|
| High | B-1 (a timed chest reward becomes permanent), C-1 (the type-18 dash is not grounded) | P9-302, P9-303 |
| Medium | A-2 and D-5 (decided K312, Phase 8 builds), A-8, B-3, C-2 to C-6, D-1, B-6 and D-3, D-6 | P9-304 to P9-314 |
| Low | A-1, A-3 to A-7, A-9 to A-15, B-2 (answered: K309 (6) is GM-only), B-4, B-5, C-7, D-2, D-4, D-9, D-7 | P9-300, P9-301, P9-315 to P9-333 |
| No row | D-8: the unmerged answers on `phase-4/re` are merged (c2dd35a32) and their rows marked | — |

Merged: A-2 with D-5 (one row, P9-304), B-6 with D-3 (one row, P9-313). Settled in this change: B-2 (K309 (6) is GM-only by the question asked, P9-300), A-15 (P9-180 corrected), D-7 (this section, section 6 and the acceptance report). Every other row has an owner and a carried line P4-C40 to P4-C70 (section 8): Phase 5 T1 for item, skill and ground code, Phase 5 T20 for play rows, Phase 6 T10, T12, T18 for the clan discount and the awakening's log row, Phase 7 T24 for the level of an instance, Phase 8 T17, T19, T27, T33 for the scrolls, the shop, the economy log and the register marks.
