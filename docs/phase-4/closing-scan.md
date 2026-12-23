# Phase 4 closing scan (K215 (3))

Scanned on 2026-12-23 on `phase-4-item` e20a6f876, with the branches that were still waiting for their tests at that moment: 4-A `phase-4/effects-review`, 4-B `phase-4/batch-items`, 4-C `phase-4/batch-skills`, 4-D `phase-4/build-17-login`, the skill matrix `phase-4/p4-skills`. By reading only: nothing was built or run. "Closed" repeats what the row, the code's report or a green job says; it was not proven again.

**Rule:** a row is done, or it stands in the plan of the phase that owns it. Carried lines have an id `P4-C<n>` and stand under "Carried by the Phase 4 closing scan" in the plans of Phases 5 to 8.

## 1. Result

| Source | Rows looked at | Outcome |
|---|---|---|
| Protocol matrix, phase 4 | 117 | 115 implemented and tested, 2 without code (section 2) |
| Gap lists (`phase-0`, `phase-1`, `phase-3`) | every row without a closing mark, by script | the open Phase 4 rows were in a later plan already, but for the ones in section 3 |
| Skills (Task 38b) | 1,891 skills | section 4 |
| Plan boxes | Tasks 1 to 41 | section 5 |
| Task reports: "Open", "Not built", "Concerns", questions | all in the ledger folder of this phase | section 6 |
| Guessed values | `docs/phase-3/guessed-values.md` holds Phase 4's too | not carried row by row: Phase 8 T28 observes, T33 shows the whole register to the user |

## 2. The protocol matrix

- `ClinetSendWebShop`: built in batch 4-B; done with its merge.
- `ServerPremiumReloadShop`: no code, and no page of ours calls it. Phase 8 T27 refuses it (P4-C25). **Before `closed_phase` becomes 4 its `phase` must be 8**, else the test `closed_phase_records_are_implemented_and_tested` fails.
- 79 rows of this phase say "to check again (17.0.0)": they follow the switch to the new client (P4-C1, Phase 5 T1c).

## 3. Gap rows no plan named

| Row | Outcome |
|---|---|
| G-Q-28 to G-Q-76, the open ones (code quality) | new Phase 8 T36 (P4-C21) |
| G-P4-180, G-P4-181 | built in batches 4-B and 4-A; what is left of the first is P4-C30 |
| G-P4-190, G-P4-196, G-P4-197 | Phase 8 T28 (P4-C26) |
| G-P4-195 | Phase 8 T27 (P4-C25) |
| G-P2-17, G-P2-33, G-P3-132, G-P4-22, G-X-09 | settled by their own text; only the mark is missing. Phase 8 T33 strikes them |
| G-P2-11, G-P2-15, G-P3-12, G-P3-13, G-X-07 | index rows of an older list, continued by later rows |

## 4. Skills

Every skill has a verdict of Task 38b, entered in `data/skill-matrix/reviews/` on `phase-4/p4-skills`, so nothing of it stands only in a report.

| Group | Outcome |
|---|---|
| Text against data | the server follows the data (K241 (2)); the matrix marks the row "text differs"; a recording that shows otherwise corrects it |
| Built in batch 4-C | slow on monsters, chances of slow and stun, flat damage, HP return, finisher, the warriors' passives, critical chance, charge triggers, Camouflage, Slide, reflecting shields, MP regeneration, twenty more kinds of buff, item levels, monsters' skills, the stun's record |
| Party skills | Phase 6 T7b (P4-C10 to C13) |
| Food for gathering | Phase 5 T15b (P4-C2) |
| Quest skills, runes | Phase 5 T8, T16, T3 (P4-C3, C4) |
| Procs of worn sets | no task had them: new Phase 7 T38 (P4-C15) |
| Monsters' held turns, marks on the ground, proposals | Phase 7 T13 (P4-C16 to C18) |
| Placed actors | Phase 8 T28, T26c (P4-C23) |
| The rest | Phase 8 T26c takes every row that is still `none` or `stub` (P4-C24) |

After the batches the matrix is written anew; its rows with `none` or `stub` are the list, not this page.

## 5. Plan boxes that stay open

| Box | State |
|---|---|
| T3, three refactors | not started; Phase 8 T36 if they do not land before the merge (P4-C21) |
| T13 pets, T39 | batches 4-A, 4-B, 4-C; the pet is done when the user has seen it |
| T15 (E2E-B, E2E-C), T17 (parity samples) | Phase 8 T28, T32, T33 (P4-C22) |
| T16, T40 (drop chances, official values) | batch 4-A; further recordings P4-C31 |
| T18 (official captures) | Phase 8 T28 |
| T37 | batch 4-A |
| T38a, 38c, 38d | after the batches; 38d is the user's |
| T41 (client 17.0.0) | the layer is batch 4-D; snapshot, import and switch Phase 5 T1c (P4-C1) |
| T19 | the play list of the morning; what it does not reach: next lines |
| T19, set and rune bonuses, bag to bag, last chest of a stack | Phase 5 T20, steps 18 to 20 |
| T19, monsters that join a fight (K205) | Phase 7 T11b, T32 |

**Phase 3's acceptance was never run** (`docs/phase-3/acceptance-report.md` is a placeholder); the phase was closed by K181 with open items. Phase 8 T33 runs the scripts of every phase on the final code (P4-C22).

## 6. Loose ends of the reports

All entered as P4-C5 to C9 (Phase 5), C12 and C14 (Phase 6), C19 and C20 (Phase 7), C27 to C31 (Phase 8). The questions to the reverse-engineering session stand in its one queue.

**Questions for the user that no decision answers yet:**
1. Spider Queen's stun may come back to back (P4-C18).
2. The guessed values of this phase that K213 (3) did not cover (ground height, bags, bank, upgrade, item services, premium, cart and gifts): listed in Turkish for the user on 2026-12-22, unanswered; they stay `guessed`.
3. K218 (rows moved by the controller): never confirmed one by one.
