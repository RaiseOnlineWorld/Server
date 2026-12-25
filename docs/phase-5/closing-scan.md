# Phase 5 closing scan (K215 (3))

Scanned on 2026-12-25 on `phase-5-ahead` b50c353d5. This scan only reads files. Nothing was built or run. Every number below was counted from the repository at that commit; each section says how. "Closed" repeats what a row, a commit or a green job says. It was not proven again.

Phase 5 closes by K317 once its batches are green, without waiting for the play test (T20). The closing run `p5-close` (`-Scope all,full`, K314, job 20261225104727166) is green but for one stale assertion (fixed in 7c21e2115) and two environment reds of the 17.0.1 client update (Phase 8); K333 closes Phase 5 on it. Its result stands in the [gate report](acceptance-report.md). The close audit of K317 runs after it, read-only, on b50c353d5; its findings become Phase 9 rows and a section of this scan when it reports.

**Rule:** each row is either done, or it stands in the plan of the phase that owns it. A row that no later task owns goes into the Phase 9 list (K277). Carried lines have an id `P5-C<n>` (section 8). They are entered under "Carried by the Phase 5 closing scan" in the plans that own them, starting with the first task of Phase 6 (K215 (3)). That entry is not made by this scan.

## 1. Result

| Source | Rows looked at | Outcome |
|---|---|---|
| Protocol matrix, phase 5 | 48 | 45 implemented, 3 `none` (never sent on purpose), all 48 with a test marker; `closed_phase` stays 4 (section 2) |
| Gap rows of Phase 5 (`G-P5-*`) | 10 | none carries a closing mark; 7 belong to Phase 5, 2 to Phase 7, 1 is Narun Tower's rest (section 3) |
| Older gap rows that Phase 5 took | 12 | Phase 5 built code for 10 of them (not for G-P1-25, answered, and G-P4-24); no row carries a Phase 5 closing mark (section 3) |
| Skill matrix (pages of e5880252c) | 1,891 skills, 144 kinds | section 4 |
| Plan boxes | 93 boxes, none ticked | section 5 |
| Carried lines of Phase 4 | P4-C1 to P4-C9, C32, C33, C37, C41 to C69 | section 6 |
| Phase 9 list | 24 rows of phase 5 | 13 open, 11 answered (section 7) |
| Carried lines of this scan | P5-C1 to P5-C8 | section 8 |
| Branches of this phase not merged | 0 of 29 | section 9 |
| Questions | 3 for the user | section 10 |
| Decisions K260 to K319 that concern Phase 5 | 25 | section 11 |
| Guessed values | 94 rows in the three Phase 5 sections of `docs/phase-3/guessed-values.md` (quests 70, maps 15, profession foods 9) | no decision approves them as a whole yet (question Q2) |

## 2. The protocol matrix

Counted from the generated `docs/protocol/implementation-matrix.md` at b50c353d5: its totals table, and the rows whose `phase` column is 5 (awk over the table rows).

- Phase 5 has **48 rows**: 45 `implemented`, 3 `none`, 0 `stub`. All 48 carry a coverage marker of a registered test binary; 45 are implemented and tested.
- The plan counts 46 rows. The two more are `ModularPlayerCharacter_C.AddInfoLogWindow` (the official line of a refused turn-in, taken back to phase 5 in 7df7f51ea) and `ModularPlayerCharacter_C.Client_CraftingProcessSpeedChange` (K269, moved from phase 4 in d247d12c9).
- **The three `none` rows** are `ClientFlushLevelStreaming`, `ClientUpdateLevelStreamingStatus` and `ClientUpdateMultipleLevelsStreamingStatus` of `MMOPlayerController_C`. Their catalog text says why: every sublevel of Narun Tower is always loaded and the level streams by the client's own volumes, so the server never sends them on purpose (`docs/phase-5/narun-tower.md` section 2). They are to be marked with the catalog key `never_sent`. That key is built by Phase 8 Task 2 and exists only on `phase-8-ahead` (`tools/ro-codegen/src/gen/refusals.rs`). Until then `catalog/implementation-matrix.toml` keeps `closed_phase = 4`: raised to 5, the test `closed_phase_records_are_implemented_and_tested` would fail on these three rows (P5-C1).
- Three rows are built and never sent, as the plan's acceptance asks: `ClinetCoplateAcceptQuest`, `ClinetPartyInviteUI` and `OpenClinetPlayerSkillQuest` (the last two in b3a22149e).
- Client 17.0.0 states of the 48 rows: 14 `verified (17.0.0)`, 34 `to check again (17.0.0)`. Nine rows keep the catalog status `guessed`: six party rows of tcp 0x27 (leave, accept, decline, disband, kick, change leader) and the three rune socket rows of tcp 0x40. The rows to check again stay marked (K254, K256), as T1c allows.
- The generated pages still name catalog build 2026-12-04 in their header: the repository has not moved to 17.0.0 (section 5, K272 (2)).

## 3. Gap rows

**The rows of Phase 5.** Counted in `docs/phase-0/gap-list.md` (rows `G-P5-*`; no other gap list holds one). None of them carries a closing mark.

| Row | State | Owner |
|---|---|---|
| G-P5-01 progress encoding | built by T1, T8, T9a with the rules of their tasks; what an observation of one quest (accept, finish, cancel, repeat) would confirm stays open | Phase 9 list (P5-C6) |
| G-P5-02 daily reset, wheel | built by T13, T14 (K227); the official reset list is not observed | Phase 9 list (P5-C6) |
| G-P5-03 kill credit | built by T10 with guessed rules (register "Quests (Phase 5)"); `IsParty`, `IsOnlySolo` and the damage share are not observed | Phase 9 list (P5-C6) |
| G-P5-04 units and flags | built by T11; the Kurian rewards and the cooldown unit are not observed | Phase 9 list (P5-C6) |
| G-P5-05 slot positions | T18 built the slot teleport as recorded (798dc39d5); the names without any slot stay | Phase 9 list (P5-C6) |
| G-P5-06 disabled hashes | T9a checks the list; what fills it needs a capture | Phase 9 list (P5-C6) |
| G-P5-07 data errors | T2 names the known errors in one constant table; T19 runs every quest | Phase 9 list (P5-C6) |
| G-P5-20 stats of dungeon, wave and event-room monsters | Phase 7 Task 11a | Phase 7 (named in the row) |
| G-P5-21 closed zones | (3) answered by K271; (1) and (2) are Phase 7 Tasks 11c, 15 to 18 | Phase 7 (named in the row) |
| G-P5-22 Narun Tower's rest | the spawn ground check now covers the tower (b931a778d); the floor gates are still a seed of content 0280, not an import (level export v7); no recording of the tower (P9-123); the three streaming rows are P5-C1 | P5-C1; Phase 9 P9-123 |

The plan also names **G-P5-08** (who opens a skill quest: the book, no NPC) as closed by T16. No gap list has that row.

**Older rows that Phase 5 took** (the plan's "Gap rows" table; looked up in `docs/phase-0/gap-list.md`, `docs/phase-1/gap-list.md` and `docs/phase-3/gap-list.md`). None carries a Phase 5 closing mark:

| Row | State | Owner |
|---|---|---|
| G-P1-25 server time | answered for the wire (P9-073 answered); the mark is missing | Phase 8 T33 strikes it (P5-C7) |
| G-P3-140 Death Valley's monsters | spawns on since content 0111 (K219 (1)); the values stay `guessed` (P9-171) | P5-C7; Phase 9 P9-171 |
| G-P4-04, gathering half | K265 (1) is in the row's text; the gathering units stay open | Phase 9 P9-124 |
| G-P4-06 item 120110001 | T2's constant table; `Buy_a_weapon` stays off (K228 (4), P9-246) | P5-C7 |
| G-P4-14, G-P4-15 | T15b built the gathering; the units and the official drops are not observed | Phase 9 P9-124 |
| G-P4-24 appearance on a nation transfer | not settled by Phase 5; RE | Phase 9 P9-071 |
| G-P4-112 gathering not served | `Server_PossesObject` is implemented (matrix); the row's text still says "not served" (P9-088 answered) | P5-C7 |
| G-P4-151, G-P4-153 skill transfer, skills at a nation change | settled in T16 by K232 (the Skill Recovery Scroll moves the quest skills; a change of nation keeps them closed) | P5-C7 |
| G-P4-152 refusal 4 at a nation change | built (K252 (2)), as the row says; refusal 2 (clans) is Phase 6 | P5-C7 (its quest half); Phase 6 |
| G-P4-171 rune bonus roll | T3 reads the weights as relative; a recording of insertions would settle it | Phase 9 P9-188 |

## 4. The skill matrix

Counted from `docs/protocol/skill-matrix.md` as the heavy run of p5-batch12 wrote it (e5880252c; generated by `ro-skill-matrix`, K224). The matrix of Phase 4 Task 38a came in with the merge of `phase-4/p4-skills` (1c386749a, P4-C32), ported to the engine of Phases 4 and 5.

| Who uses it | Skills | none | stub | implemented | tested | verified | text differs | played |
|---|---|---|---|---|---|---|---|---|
| class skills | 1,255 | 49 | 124 | 184 | 898 | 0 | 129 | 4 |
| item skills | 437 | 52 | 0 | 144 | 241 | 0 | 9 | 0 |
| monster skills | 128 | 23 | 4 | 2 | 99 | 0 | 27 | 0 |
| no user found | 71 | 71 | 0 | 0 | 0 | 0 | 6 | 0 |
| **all** | **1,891** | **195** | **128** | **330** | **1,238** | **0** | **171** | **4** |

`none` means the cast is refused, nobody casts the skill, or no code exists.

**Kinds of effects** (the table "Kinds of effects": 144 kinds; summed by awk over its columns `built`, `inert` and `not done`): 2,445 parts, of them 2,177 built, 228 inert and 40 not done. 104 kinds are fully built. By the phase column:

| Phase of the kind | Kinds | Inert or not done parts | What |
|---|---|---|---|
| 3 | 35 | 0 | — |
| 4 | 67 | 92 | 16 kinds: the missing rows (Otto's 26, the monster stuns' 13), the passives nothing reads (11), resistances down (11), placed actors still refused (11), and smaller ones. K318 builds the inert kinds on `phase-6-ahead` (`buffs/k318-code`, merged there in c85fdd571; not in `phase-5-ahead`) |
| 5 | 15 | 0 | the 15 kinds of the gathering foods and scrolls are all built (P4-C2, 3c23cc567) |
| 6 | 9 | 150 | party casts (129 parts of `party-members`) and the party warps: Phase 6 |
| 7 | 18 | 26 | the set procs and the event kinds: Phase 7 |

The 140 quest skills carry "needs its skill quest", and the five skills closed without a skill quest have a line of their own (dc7047c1a, T16 step 3). The `played` column holds 4 skills: the 17.0.0 play marks and the new verdicts of P4-C53 are still open (P9-314, P5-C4).

## 5. Plan boxes that stay open

None of the 93 boxes of `docs/superpowers/plans/2026-12-22-phase-5-quest.md` is ticked (`grep -c "^- \[ \]"` gives 93, `^- \[x\]` gives 0). The work done is listed per task, with its evidence, in the [gate report](acceptance-report.md). These stay open:

| Box | State | Target |
|---|---|---|
| T20, E2E on the real client | not run. K317: Phase 5 closes without it; the play test runs later on the development server and what it finds becomes Phase 9 rows | P5-C3 |
| T21 step 1, three independent reviewers | no such review wave is in the history of `phase-5-ahead`. The close audit of K317 (read-only, after the closing run) is the review that follows | the close audit; question Q3 |
| T21 step 2, the acceptance list line by line | the [gate report](acceptance-report.md) | — |
| T22, closing scan and gate report | this scan and the gate report. Step 1: the protocol and skill matrices were generated by the batches (a146fd090, e5880252c); `graphify-out/` is local and is updated in the main checkout. Step 3: the P5-C lines are not yet entered in the Phase 6 plan. Step 4: K317 replaces the wait for the user's approval | P5-C lines into the owner plans |
| T1c box 2, the old/new comparison shown to the user | the page is written (`docs/phase-5/build-17-comparison.md`, 6944c6dc4); it was not shown yet | P5-C8 |
| T1c box 5, the rows "to check again (17.0.0)" | 34 Phase 5 rows stay marked (section 2), as the box allows | — |
| K272 (2), the repository moves to client build 2026-12-17 | not done: `client_build = "2026-12-04"` in `config/development.toml` and `config/production.toml`, the generated pages name build 2026-12-04, the 17.0.0 migrations stay in `migrations/build-2026-12-17`. The seven steps are written in `docs/tools/switch-build.md` section 5 | P5-C2; question Q1 |
| R-RUST-12, files of about 500 lines | 31 handwritten Rust files that Phase 5 added are longer than 500 lines: 14 source files (the longest `crates/ro-game/src/item/rune.rs` 867, `quest/log.rs` 727, `ro-content/src/rune.rs` 725, `ro-db/src/repo/quest.rs` 674; `tools/ro-skill-matrix/src/model.rs` 1,005 came with the Phase 4 matrix) and 17 test files. Counted: the `.rs` files under `crates/` and `tools/` present at b50c353d5 and absent on `phase-4-item` (`git diff --diff-filter=A`), without generated files | P5-C5 |
| The plan text | U7 and U8 stand as open, but K298 (2) and (1) answer them; `content.zone_map.landing_level_number` stands as "not approved yet", but K270 (1) approves it | corrected when the plan's boxes are ticked |

## 6. Carried lines of Phase 4

Taken from the plan's table "Carried by the Phase 4 closing scan" and checked against the commits named there (`git cat-file -t`, and `git merge-base --is-ancestor` into `phase-5-ahead`).

| Lines | State |
|---|---|
| P4-C2, P4-C7, P4-C8, P4-C9, P4-C37 | closed, with the commits the plan names (3c23cc567, fa2ca98db, 91f31f040, 636cce66b, 7bf09e460) |
| P4-C32 | closed: `phase-4/p4-skills` merged (1c386749a) and regenerated (e5880252c) |
| P4-C1 | partly: the server serves 17.0.0 (switch-17, e15f31f96), the comparison page is written (6944c6dc4), the old drop slots are deleted at the switch (K308 (2), b707e3848: 524 slots); the repository move of K272 (2) is open (P5-C2) |
| P4-C3 | built: the Skill Recovery Scroll and the Tome of Destruction leave the list of items without an effect (1c3d72913); the skill book's right-click follows K293 (2) (1e9205f2c) |
| P4-C4 | built by T8 and T16 |
| P4-C5 | the official values ran again on this branch (official-values-k268, 90629faf6) |
| P4-C6 | the Death Valley bosses keep their guessed values; step 15 of the in-game list (T20, P5-C3) |
| P4-C33 | open: the Phase 4 play rows; with T20 (P5-C3) |
| P4-C41 to P4-C69 (23 lines that name Phase 5) | 20 closed by the audit merges `phase-5/audit-g1` to `g4` (f7ba83674, ac556130e, 9304050ca, 6cb3abdc7). P4-C51 and P4-C69: their tests and list are closed, their play part stays with T20 (P9-312, P9-330). **P4-C53 is open** (P9-314, P5-C4) |

## 7. The Phase 9 list

Counted in `docs/phase-9/open-list.md` by its own rule: a row is answered when its text says "answered", in any case (awk over the table rows, by the column "Phase").

- **Phase 5 has 24 rows: 13 open, 11 answered.** This agrees with the list's own count table (column P5: 13).
- Answered: P9-008, -035, -036, -073, -088 (RE static), P9-108, -110 (RE live), P9-125 (recordings), P9-195, -196 (questions, K298 (1), (2)), P9-294 (settings, 6d45a7e9b).
- Open:
  - left out on purpose: P9-243 (ZONE_BONUS off, K265 (2)), P9-244 (sponsor quests off), P9-245 (quests not offered), P9-246 (`Buy_a_weapon` off), P9-247 (Santa's New Year quests off until Phase 7), P9-248 (Narun Tower's 34 quests on, K271 (4));
  - guessed values that need a measurement: P9-123 (Narun Tower), P9-124 (gathering), P9-188 (rune bonus roll), P9-264 (gathering tool bonus), P9-265 (fishing columns), P9-266 (Sevenfold's level 88);
  - other gaps: P9-334 (zone 15000's level `Bdv_MapV001` not exported yet; the selection takes it since 1729ece0f, Z1).
- Phase 4 rows that Phase 5 took: of P9-301 to P9-328, the 22 rows of the P4-C lines above are answered except **P9-312** and **P9-314**; P9-330 stays open for its play part.
- Not yet in the list: the observation parts of G-P5-01 to G-P5-07 (P5-C6), and the findings of the close audit.

## 8. Carried lines of this scan

| Id | What is carried | Target |
|---|---|---|
| P5-C1 | The three streaming rows of Narun Tower get the catalog key `never_sent`; then `closed_phase` rises to 5 | Phase 8 Task 2 (the key is on `phase-8-ahead`), after Phase 5 is merged there (K317) |
| P5-C2 | K272 (2): the repository moves to client build 2026-12-17, in the seven steps of `docs/tools/switch-build.md` section 5 (setting, generated code, sqlx data, test defaults, goldens, matrix, CI) | Phase 6 Task 1, unless the user decides otherwise (Q1) |
| P5-C3 | T20: the Phase 5 in-game list (23 steps) and the Phase 4 play rows of P4-C33, with the play parts of P4-C51 and P4-C69 (P9-312, P9-330); one accept, kill, turn-in and party round as goldens | the user, on the development server, after the close (K317); findings into the Phase 9 list |
| P5-C4 | P4-C53: the 17.0.0 play marks in the skill matrix, and the wrong and text-against-data verdicts judged again after the port | Phase 9 P9-314 |
| P5-C5 | R-RUST-12: split the 31 files of section 5 | Phase 8 T36, with the refactors of P4-C21 |
| P5-C6 | The observation parts of G-P5-01 to G-P5-07 as Phase 9 rows (K277) | the Phase 9 list |
| P5-C7 | Closing marks of the gap rows Phase 5 settled: G-P1-25, G-P3-140 (the spawns), G-P4-06, G-P4-112, G-P4-151, G-P4-152 (its quest half), G-P4-153 | Phase 8 T33, which strikes the rows (as P4-C70) |
| P5-C8 | The old/new comparison page shown to the user (T1c box 2) | the user, with this gate report |

## 9. Branches of this phase not merged

`git -C C:\rizeonline branch --list "phase-5/*" --no-merged phase-5-ahead` gives nothing. All 29 `phase-5/*` branches are merged; `phase-5/close-docs` is this change. The branches of the audit fixes (`phase-5/audit-g1` to `g4`), of the open items (`phase-5/open-a1` to `a5`) and of K313 (`phase-5/k313-wheel-chests`) no longer exist; their merges are in the history (section 6 and the gate report).

## 10. Questions

For the user (asked by the controller through AskUserQuestion):

- **Q1:** answered by K333 (2026-12-25): K272 (2), the three Narun Tower records, the four audit-fix branches `phase-5/audit-fix-a` to `-d` (P9-344 to P9-400), K330 (2) and the matrix rewrite move to Phase 6; the side branch `phase-5/k320-k326` (K272 (2), the three records to phase 8, K322, K326, phase-4-item merged) is joined by Phase 6.
- **Q2:** The 94 guessed values of Phase 5 (register sections "Quests (Phase 5)", "Maps (Phase 5 Tasks 5, 5b and 6, K219)" and "The foods and scrolls of the professions") are approved as a whole and stay `guessed` until measured, as K306 (1) did for Phase 4?
- **Q3:** T21 asked for three independent reviewers. Does the close audit of K317 stand for them?

What the user still holds: the play of T20 and of P4-C33 (P5-C3), the comparison page (P5-C8), the skill ticks (P9-314).

## 11. Decisions K260 to K319 that concern Phase 5

The decision log of this branch ends at K315. K317 to K319 are recorded on `phase-4-item` (K317 in 049cb66b1). There is no K283 and no K316.

| K | Subject | Phase 5 state |
|---|---|---|
| K260, K314, K315 | test tiers; incremental rounds; rounds test only the changed crates | the batches of the gate report ran by them; `-NoDependents` from p5-batch12 |
| K261 | the development server runs 17.0.0 | done; the repository move is K272 (2) |
| K263 | navigation meshes of 17.0.0; each castle belongs to one nation | Haddar 3000, Hagard 4000 (content 0110, 0171) |
| K264 | fishing tables of 17.0.0 | the columns the client does not show stay guessed (P9-265) |
| K265 | the client's game database: tool bonus on, ZONE_BONUS off | built (b3da34c47); P9-243, P9-264 |
| K266 (3) | the 18 Narun Tower quest-item chances re-keyed | done before the switch (Phase 4 side), used by the 17.0.0 quest run |
| K269 | profession foods and scrolls | built (3c23cc567, b3da34c47) |
| K270 | landing number of a zone; Sevenfold's level 88 | built in maps stage 2a (c3dc1957c); P9-266 |
| K271 | closed zones and their endpoints; Santa's quests off; Narun Tower's quests on | built in stage 2b (f377b92c2) and all-quests-17 (21edfaf21); P9-247, P9-248 |
| K272 | (1) shop texts of the experience scrolls; (2) the repository moves to 17.0.0 | (1) content 0176 (switch-17); (2) open (P5-C2) |
| K285, K288 | gathering points and respawns from the recordings, two tables | built (68e717959, content 0182 and 9007) |
| K287 (2), K293 (2) | the skill book's right-click does nothing; skills open in the skill window | built (1e9205f2c, T16) |
| K294, K295 | one item per chest; unlocked skills load | merged from Phase 4; new unlocks by T16 |
| K298 (1), (2) | rune fee from the client's table; gathering and quest items by a chance | answered U8 and U7 (P9-195, P9-196) |
| K306 (1) | ground heights from the maps | the spawn ground check covers the Phase 5 zones (b931a778d) |
| K308 (2) | the old drop slots beyond the 17.0.0 lists are deleted | built (b707e3848, merged 5cd08f246) |
| K313 | chests with wheel rows open only at the Fortune Teller | built (76acf90e1, 6af7eed7b; merged 9da616873) |
| K317 | a finished phase goes to `main` and into every later phase; Phase 5 closes without T20 | this close |
| K318 | the inert kinds of the skill matrix are built now | on `phase-6-ahead`; reaches Phase 5's tree with the later merges (section 4) |
| K319 | item recovery for players | Phase 8 |
