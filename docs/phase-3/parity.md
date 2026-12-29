# Phase 3 — parity test results (Task 34)

The results of the pre-registered parity tests of `observation-protocol.md` §8 (K134; corrected by K161 for P-DMG's two fitted parameters, amended by K167 for P-DROP's expected counts and read by K169 for the group slots, P-DMG's group and P-GOLD's `money`). The pre-registration stays frozen in the protocol (R-TEST-5, pre-flight m3); this document holds only what the tests compared and computed, and the readings Task 34 needed to run them. Rules: K33, K134, K141, K142, K160, K161, K162, K167, K169, R-TEST-3/4/5, spec §18.3.

**Tests.** Two binaries share `tests/support/{registered,recorded,samples,profiles,ports,model,stats,drop}.rs`; both read the stored `npc_stat` rows of Task 35 and the mechanic settings from a migrated test database:
- `crates/ro-game/tests/parity.rs` (binary `ro-game::parity`, category `db`, every routine gate): the tests that pass on today's recordings (`tests/parity/{lower_bounds,death}.rs`) and the unit tests of the support modules (`tests/parity/unit_{stats,model,drop,samples,profiles}.rs`).
- `crates/ro-game/tests/parity_acceptance.rs` (binary `ro-game::parity_acceptance`, category **`parity`**, ruling on Task 34): the tests whose registered sample is not recorded yet (`tests/parity/{damage,progression,loot}.rs`) and the §8.11 guard. They are not ignored and never skip: whenever the category runs (`ci.ps1 -Scope parity`, at the phase acceptance, Task 42) each fails at its vacuum guard after checking every sample that exists (R-TEST-2, R-TEST-3), and no routine gate (`all`, `affected`, `full`) runs them (`docs/tools/ci.md`). None passes on a short sample.

**The model is the port** (K141, formula amendment F16). Every test runs the production code on the session's inputs: the recalc (Task 22) for the priest's profile, `GetDamage` with `GetMagicDamage` and `GetACDamage` (Task 24) for a basic hit, the type-1 leg of `Superior Impact` (Task 25), HDKO's F7 and the HP change's class passive for a monster's hit (Task 24, `guessed (HDKO)`), `HPTimeChange` (Task 29), the experience of a kill (Task 27), K142's death loss (Task 26), the gold of mode 3 and the drop generator (Task 30). The only fitted values are the stored rows of Task 35 (K161: Mountain Harpie's defence 343, poison resistance 233, experience 4692, money 1613, attack term 1806). Nothing of a body is refitted (R-TEST-4).

## 1. Summary (2026-12-15)

| Test (§) | Test function (binary) | Samples compared / registered | Result |
|---|---|---|---|
| P-DMG (§8.3) | `p_dmg_damage_dealt_passes_the_registered_test` (acceptance) | 3 R / N1 = 100; 26 `Superior Impact` / N2 = 30 (plus 1 + 1 lethal) | **pending**: checks 1 and 2 hold on every recorded hit; check 3 waits for N1 and N2 |
| P-HIT (§8.4) | `p_hit_damage_taken_passes_the_registered_test` (acceptance) | 0 / N3 = 60 (the session holds 118 of the tested group) | **pending**: the priest's defence under `Shelter` from the production buff path is the recorded 641 (also `shelter_gives_the_recorded_defence_through_the_buff_path`, db); no fixture of the hits taken yet (§4) |
| P-EXP (§8.5), kills | `p_exp_experience_is_exact_per_kill` (acceptance) | 18 kills / K1 = 20 | **pending**: kills 2 … 18 exact (17 of 17) |
| P-EXP (§8.5), death | `p_exp_death_loss_is_exact` (`parity`, db) | 1 / 1 | **pass** (not independent of K142) |
| P-REG (§8.6) | `p_reg_sitting_ticks_are_exact` (acceptance) | 4 HP and 4 MP / R1 = 10 each; no stand-up | **pending**: every compared tick exact, HP and MP each on its own |
| P-DROP (§8.7, K167) | `p_drop_held_out_half_passes_the_simulated_test` (acceptance) | 0 / 150 held-out kills | **pending**: no drop sample (Task 12a/12b), no approved chances (Task 36) |
| P-GOLD (§8.8) | `p_gold_amounts_pass_the_registered_test` (acceptance) | 0 / the gold amounts of K2 = 300 kills | **pending**: no drop sample |
| P-LB (§8.9) | `p_lb_lethal_hits_respect_the_lower_bounds` (`parity`, db) | 12 / 12 existing bounds, and 2 of session A | **pass** |
| §8.11 | `parity_compares_at_least_the_registered_samples` (acceptance) | the counts above | **pending** (fails: N1, N2, N3, K1, R1, held-out kills short) |

**What runs on today's recordings:** P-LB and the death check of P-EXP pass (binary `ro-game::parity`); every exact check of P-DMG, P-EXP and P-REG passes on every sample recorded so far. **What each acceptance test waits for** (binary `ro-game::parity_acceptance`, category `parity`):

| Test | Waits for |
|---|---|
| `p_dmg_damage_dealt_passes_the_registered_test` | 97 more R hits and 4 more `Superior Impact` hits of the unbuffed group (N1 = 100, N2 = 30): protocol `#a2`/`#a3` with the level-82 priest on Mountain Harpie, no buff; or the drop sample's hits of that group cut into the fixture |
| `p_hit_damage_taken_passes_the_registered_test` | a fixture of the 118 hits taken of 2026-12-12 (defence 641), which needs an `ro-pcap convert-combat` rule for the montage record s2c 0x26 (§4) |
| `p_exp_experience_is_exact_per_kill` | 2 more Mountain Harpie kills with experience (K1 = 20): any kill of Task 12a |
| `p_reg_sitting_ticks_are_exact` | 6 more HP and MP sitting ticks and a stand-up (R1 = 10 + 10): protocol `#a7` |
| `p_drop_held_out_half_passes_the_simulated_test` | the drop sample (Task 12a/12b, K2 = 300 complete kills) and M2's drop table with Task 36's approved chances in the migrated test database (the mapping of K167 and K169 (1) of the real fit half, which the test checks before the statistic) |
| `p_gold_amounts_pass_the_registered_test` | the drop sample (Task 12a/12b) and M2's `money` fitted by Task 36 as the middle of the values that hold every K2 gold amount (K169 (3)) |
| `parity_compares_at_least_the_registered_samples` | every sample above |

In short:
- **Task 12a/12b (the drop sample on Mountain Harpie, K2 = 300 kills, A-5):** P-DROP and P-GOLD entirely; P-EXP's last two kills (each of those kills gives experience); P-DROP also needs Task 36's approved chances and mapping (§5).
- **A protocol-shaped top-up of session A** (the level-82 priest, `Earthshaker (+7)`, no buff, on Mountain Harpie): 97 more R hits and 4 more `Superior Impact` hits (P-DMG, §8.3; protocol `#a2`/`#a3`), 6 more HP and MP sitting ticks and a stand-up (P-REG, `#a7`). Kills of the drop sample with R and `Superior Impact` and no buff count toward N1 and N2 if their hits are cut into the fixture (the same group, §8.2).
- **A fixture of the hits taken** (P-HIT): the 2026-12-12 session holds the sample (§4).

## 2. The samples

| Fixture | Content | Tests |
|---|---|---|
| `existing/combat-{d6b,s3}.jsonl` (Task 15a) | the 12 one-hit kills of `observation-offline.md` §1.2: P57 R on Chicken ×10, P82 R on Chicken ×1, P82 `Superior Impact` on Manki ×1 | P-LB |
| `official/combat-m1.jsonl` (Task 34, `manifest-m1.toml`) | every landed hit of the tested P-DMG group on 2026-12-12: 3 fights, 135 records (4 R hits, 27 `Superior Impact` hits, their attack, cast and MP records); attacker placeholder, character ids replaced (K125, K156) | P-DMG, P-LB |
| `official/udp-progression.jsonl` (Task 27) | the 19 experience changes of kills and the death of 2026-12-12 | P-EXP |
| `official/combat-sit.jsonl` (Task 29) | the sit of 2026-12-12: the sit request, its echo, 5 HP and 5 MP ticks | P-REG |
| `drop-sample/drop-sample.jsonl` (Task 12b, not recorded) | one record per complete kill: `{"kill": n, "items": [item numbers], "gold": amount or null, "source_ref": …}` | P-DROP, P-GOLD |

The tested P-DMG group was cut from the capture with the walker's records (`ro-pcap walk-tcp`, local, deleted) by these rules: the priest's 0x13/0x02 shows attack 1332 (no `Strength of the Beast`, no `Aarvad's Myth`), the target is a Mountain Harpie without `Torture` (`MAGIC_TYPE4` 0x23 of skill 30157024 on it), and each HP message 0x15/0x02 of the target is paired with the priest's attack record: the attack event 0x06 of its frame, or the latest `Superior Impact` hit 0x19 on the target before it (in 8 of the 27 casts the HP message completes in a later TCP frame than the skill hit). The counts equal those of `official-session-mining.md` §2, §3 (3 + 1 R, 26 + 1 `Superior Impact`).

## 3. P-DMG (§8.3)

**Group** (the unbuffed one, by the ruling recorded in the protocol's §8.2 note, confirmed by K169 (2)): the level-82 priest (class 112), attack 1332, defence 341, `Earthshaker (+7)` (kind 42, `Damage` 156, `PoisonDamage` 70), no buff, on Mountain Harpie (level 60, 16,480 HP) without `Torture`. The buffed `Superior Impact` group (displayed attack 2176) is not tested: its damage term is open (mining §5). Non-lethal hits: R 499, 499, 508; `Superior Impact` 1432 … 1498 (26). Lethal: R 63, `Superior Impact` 665.

**Check 1:**
- Profile: the production recalc of P82 gives attack 1332, defence 341, maximum HP 4154 and MP 3336, the 0x13/0x02 of every login of 2026-12-12 (mining §1): **exact**.
- MP cost: each cast's own MP record is the MP record before it less 280, the port's cost of the release (`FlySkillConsume`, `Msp` 280): **exact** (27 of 27).
- HP bookkeeping: 28 consecutive hit pairs of a fight; each HP after equals the previous HP after, raised by whole regeneration ticks of the port (K160: `trunc(5 % × 16,480)` = 824, capped at the maximum), minus the hit: **exact** (28 of 28; 5 pairs needed one tick each, one of them capped at 16,480).
- The model has a random term for both kinds, so check 3 applies.

**Check 2:** Θ = 819 (defence, poison resistance) pairs, defences 335 … 352, under which every non-lethal hit of both kinds lies in our landed range and both lethal hits are at most our maximum; its middle (K161: the lower middle defence, then the middle resistance at it) is **(343, 233), the stored row**. Θ was searched in defences 0 … 2000 × resistances 0 … 5000 and does not reach the box. R and `Superior Impact` share it, and the `hit` column (290) of `Superior Impact` against a monster is the body's: **holds**.

**Since K267** (2026-12-23, the flat 50 of `Superior Impact`, K224) the stored row is the middle of Θ over all six recorded groups, (377, 147), not this group's middle; `p_dmg_damage_dealt_passes_the_registered_test` now asks that this group's Θ holds the stored row and runs check 3 at it, and `p_hit_damage_taken_passes_the_registered_test` asks that the stored attack term (1812 since content 9001, K238) lies among its fitting terms (P9-149, 2026-12-29).

**The deterministic checks on their own** (P9-149, K407 (2), 2026-12-29): `deterministic_damage_matches_the_official_session_of_2026_12_12` (binary `ro-game::parity`, db, every routine gate) runs check 1 (the profile, the 27 MP costs, the 28 bookkeeping pairs at the session's maximum HP 16,480; the stored row holds 17.0.1's 21,200 since K362) and checks every recorded hit against the port's landed range at the stored row, now K267's (377, 147), so it passes on today's recording without waiting for N1 and N2. The parity content's `Superior Impact` carries the client's `AddDamage` 50 (`support/profiles.rs`; the shared port-test row of `magic/rows.rs` leaves it at 0): without it the port's range at the stored row is 1374 … 1449, 50 below the recorded 1432 … 1498 (first red of BATCH14, frame 36650: 1458), which is K224's finding that no monster explains the hits without the flat part. The recording of 2026-12-26 gives no such sample: its panel stats carry no level or weapon and its hits exist only as monster values solved backwards (`docs/phase-9/re-k357-monster-combat-measured.md`).

**Check 3:** not computed: 3 R hits < N1 = 100, 26 < N2 = 30 (vacuum guard). When it runs: k = 13 equal-probability runs per kind of the port's landed distribution at the stored θ, bin j of both kinds one cell, 13 − 1 − 2 = 10 degrees of freedom (K161), p ≥ 0.01.

**Reported, not tested (§8.2):** the port's miss share at the stored row: R 8.0 % (the hit roll's band 4 at the rate `68.65 / 238 + 1`; the evade rate 238 is `guessed`, Task 35 rule r7), `Superior Impact` 0 % (`Hitrate` 100, the fixed roll). The session's 30 R swings of 2026-12-12 (all monsters) had no miss; at 8 % that has a chance of 0.92³⁰ ≈ 0.08. A port miss still deals the weapon's elemental term (`fsd` §4.7), so the model's landed distribution (check 3) is the spread's.

## 4. P-HIT (§8.4)

The tested group (Mountain Harpie on the priest under `Shelter`, defence 641; the first group that reached N3, Task 35 §4) has 118 hits in the session. They are not a fixture yet: a hit taken is an HP message about the priest, attributed to its monster by the monster's preceding montage record s2c 0x26 (mining §6, a heuristic with several attackers), and `ro-pcap convert-combat` has no rule for s2c 0x26 (it refuses a record it has no rule for, G-Q-32). The test is written to its registered form and reads `official/combat-taken`:
- **Check 1, the profile:** `Shelter` (`MAGIC_TYPE4` row 30157003: `BuffType` 2, `AC` 300, `ACPct` 100, 900 s) is cast on the priest through the production buff path: the buff of the row on the victim (`buff::plan::victim`, its column set and amounts), landed in the buff set as the instance lands it, then the recalc, which reads the set's terms. It gives defence **641**, the 0x13/0x02 of its casts on 2026-12-12 (mining §5), with attack 1332 and the maxima unchanged: **exact** (db test `shelter_gives_the_recorded_defence_through_the_buff_path`; without the buff the same priest has 341). Nothing is set by hand.
- **Check 1, the HP bookkeeping:** within a fight each HP record of the priest follows the one before by its own change: a loss gives exactly the previous HP less the loss (0 at the least); a heal or potion at most its amount (the maximum cuts it); between them the port regenerates no HP for a standing priest (`HPTimeChange` standing: HP 0, `fpl` §4).
- **The hits taken** (`recorded::taken`): the priest's HP records that take HP with a melee hit's armour wear (s2c 0x34 on a worn armour slot) in the same frame. The priest is the fight's attacker: the attacker of its own attack records (s2c 0x06, 0x19), whose actor id the converter replaced by a placeholder (`ro_pcap::PLACEHOLDER_ACTOR_BASE` and up, K125); every HP record counted must name that placeholder (a monster's attack record keeps the monster's id; another player's placeholder is not the priest's). Unit test `hits_taken_are_the_placeholder_priests_melee_losses`.
- **Checks 2 and 3:** the stored attack term 1806 is the middle of the fitting terms; k = 6 runs, 6 − 1 − 1 = 4 degrees of freedom.

## 5. P-EXP (§8.5)

- **Kills:** the 18 Mountain Harpie kills of 2026-12-12 (the 19 experience changes less the Cunning Harpie kill of frame 109321, mining §8). Kill 1 gives 4692 = the stored `experience` (the fit, K161); kills 2 … 18 each give exactly our `exp::for_kill` of the stored row: **17 of 17**; every total follows its change. K1 = 20 is not reached.
- **Death:** the death of 2026-12-12 at level 82 without a premium: recorded −221,315,968 (4,133,322,085 → 3,912,006,117); ours (K142, `DeathExpLossPercent` 4 of the stored settings × `LEVEL_UP[82]` 5,532,899,200) 221,315,968: **exact**. K142's base rate was read from this same death, so the check passes by construction and is **not independent evidence**; a second death at another level would be, and is not pre-registered.
- **The chat line** (§8.5: "the chat line on screen matches the wire value where both exist"): no screen data of 2026-12-12 exists, so it is not compared.

## 6. P-REG (§8.6)

The reader (`samples::sits`) splits each sit at its **stand-up**: the first record that takes the sitter's state flag away from the sit value, either a c2s 0x18 other than the sit request or an s2c 0x18 echo for the sitter (the actor of the sit's echo) whose flag is not 2 (`posture::SIT_FLAG`). The HP and the MP records before it are the sitting ones, those after it the standing ones; each resource is kept on its own (unit tests `a_sit_is_split_at_its_stand_up_and_keeps_hp_and_mp_apart`, `a_sit_without_a_stand_up_stays_sitting`).

The test compares the HP ticks and the MP ticks **each on its own** (R1 for each): a tick is the difference of two consecutive records of one resource; the port's sitting tick runs at the earlier record's state, the other resource at its latest record by then (the sitting amounts do not depend on it; the low-HP triggers do). After the stand-up every MP tick must equal the port's **standing** term, the port's standing HP amount must be 0 and no standing HP record may gain.

The sit of 2026-12-12 (level 82): the fixture holds 5 HP and 5 MP records after the sit; the HP before the first tick is not in it, so 4 HP and 4 MP ticks are compared: each equals the port's sitting tick exactly (+309 HP, +153 MP). R1 = 10 is not reached, and no stand-up was recorded (the sitting ended with a town return; the client's stand-up record is not captured, `posture.rs`), so the standing half of §8.6 has no sample. The tick interval stays a fitted constant (5.08 s, register), not a parity test.

## 7. P-DROP and P-GOLD (§8.7, §8.8)

No drop sample is recorded. The tests read Task 12b's fixture in the record format of §2 and are written to their registered form:
- **P-GOLD:** check 2 (the `money` values under which every amount lies in our range of gold mode 3 form an interval, found by two binary searches in 1 … 32,500 whose ends are checked first; the stored `money` must be its **middle**, the lower one of an even count: "as P-DMG", K169 (3), which voids the plan's "fitted from the first half" for `money`) and X² in k = min(20, ⌊n_gold / 10⌋) equal-probability runs of the port's distribution at the stored `money`, k − 1 − 1 degrees of freedom. The session of 2026-12-12 gave 17 Mountain Harpie amounts (1164 … 1573, mining §12): not K2 kills, so not a sample of P-GOLD (they fit `money` 1564 … 1662, the merged test `gold_amounts_of_session_b_fit_the_gold_model`).
- **P-DROP (§8.7 as amended by K167, `support/drop.rs`):**
  - *Expected counts, exactly from the generator's structure* with the approved chances (M2's stored table): the gold entry's gates (the production generator with no table) and the share of its amounts above 0 (the gold port); each slot with a chance fires with the exact share of the roll's 2²³ fractions whose `slot_roll` is at most `roll::chance(rate)` (both production functions); a direct slot gives its item, a group slot one lottery in which a member has its share of the 10,000 cells (`loot::group::fill`, the production fill, now a public function of the lottery); the 12-entry cap (the gold entry included) by an exact distribution over the number of entries so far. E of a cell = 150 × its expected occurrences per kill. A drop cap (`content.item_drop_limit`) of an item of M2's table would make E depend on server-wide counters: the model stops on one.
  - *The statistic:* cells with E < 5 pooled into one "rare" cell; X² over the cells.
  - *The p-value:* B = 10,000 replicates of seed B, each drawing only its 150 + 150 kills from the production generator (the monster's streams kept from kill to kill, the looter's reseed from the replicate's generator, as the instance does), refitting with Task 36's mapping and recomputing E exactly; p = (1 + #{X²_b ≥ X²}) / (B + 1).
  - *Task 36's mapping (K167, K169 (1)):* a direct slot's chance is `count / 150 × 10000` rounded half up (exact integer arithmetic), 0 for an item never received; a group slot's chance maps the group's received members together, and each member's cells are its share of the group's drops × 10,000 by the same rounding (K169 (1); Task 36's approval table uses the same mapping), filled by the production rule. An item in two places of the table stops the refit (the fit half cannot tell which slot gave it). Before the statistic the test checks that the stored table **is** this mapping of the real fit half (kills 1 … 150): the approved chances and the replicates' refit are one rule.
  - *Seed B's generator:* SplitMix64, the user's decision K171 (4) (`drop::SplitMix64`, the published `splitmix64.c`; unit test `seed_b_generator_is_the_reference_splitmix64` against its reference outputs), seeded with seed B = 20,261,212. Its outputs seed each replicate's monster streams and looter stream and the looter's reseed per kill, as the instance's injected generator does. A `rand` release cannot change it (`StdRng`'s algorithm is not fixed across releases).
  - *Checked against the production generator* (unit test `exact_expectations_match_the_production_generator`, a small table of two items and a two-member group, 50,000 kills of seed 20261215): every cell lies within its pre-registered bound of 5 standard deviations of the exact expectation; the 12-entry cap and the refit are checked on hand-computed cases.
  - *Runtime when it runs* (review m-9, measured 2026-12-15 in a debug build on the queue machine, 12 logical cores, the other queue slot busy): 3,000,000 generator calls, each fired group slot a lottery of 10,001 draws. The replicates are independent (each has its own SplitMix64, seeded in order from seed B's), so they run on every core; the result does not depend on the thread count (unit test `the_simulated_test_is_a_function_of_its_seed`). On a synthetic table of M2's shape (the client's list for 70002: six group slots of 20, 20, 2, 4, 7 and 3 members) with a synthetic 300-kill sample: chances 5000, 5000, 1000, 1000, 2000, 1000 (about 1.6 lotteries per kill): **B = 10,000 in 783 s (13.1 min)**; one thread: 0.45 s per replicate (75 min for B). All six slots at 10,000 (six lotteries every kill, the upper bound for M2's list): one thread 1.17 s per replicate (196 min for B); on every core it **passed the db tests' 40-minute limit** (killed at 2400 s with the other queue slot busy); run without a limit, **B = 10,000 took 3345 s (55.7 min)**, inside P-DROP's own limit. M2's real slots are far below the moderate case (its 17 looted boxes of 2026-12-12 held gold and no item, mining §12), but the time grows with the fire share, so P-DROP has its own limit of **2 hours** in the `parity` profile (`.config/nextest.toml`, `docs/tools/ci.md`). The `parity` category runs only at the acceptance.
- **The drop table:** the test content takes the stored drop tables and drop caps of the migrated test database (`profiles::content`), as it takes the `npc_stat` rows of Task 35. A migrated database holds no imported table, so M2's table with Task 36's chances must be stored by a migration (as content 0035 stores the `npc_stat` rows), or the `parity` category must move to the import's template databases (as `heavy`); until then the test stops on "M2 (70002) has no drop table with chances in the content (Task 36's approved table)".

## 8. P-LB (§8.9)

| Lethal hit | Bound (HP the target had) | Our maximum (stored row of the target) |
|---|---|---|
| K1, K2, K4 … K11: P57 R on Chicken (55006) | 20 | 432 |
| K3: P82 R on Chicken | 20 | 1112 |
| K12: P82 `Superior Impact` on Manki (52009) | 210 | 2947 |
| 2026-12-12, frame 128118: P82 R on Mountain Harpie | 63 | 517 |
| 2026-12-12, frame 39709: P82 `Superior Impact` on Mountain Harpie | 665 | 1505 |

**Pass:** every bound is at most our maximum. Session C's lethal hits join when Task 12b's fixture exists.

## 9. Readings Task 34 needed (no number of §8 changed)

| § | Text | Reading |
|---|---|---|
| §8.3, §8.4, §8.8 | "runs of consecutive damage values whose model probabilities are as equal as possible" | the cut into k runs with the least sum of squared deviations of the run probabilities from 1/k (exact dynamic programming; the earliest cut on a tie) |
| §8.2 | "bins whose expected count is below 5 are merged, using the expected counts only" | ordered bins: while a bin has E < 5, the bin of least E (the first of equal ones) joins its neighbour of smaller E (the left one on a tie); the degrees of freedom count the merged bins. P-DROP's cells: every cell with E < 5 into one "rare" cell (§8.7's own rule) |
| §8.3 | "our model's damage distribution" | the port's landed hits; each draw of the bodies is one uniform 23-bit fraction of the unit's stream, and a distribution is the exact share of the 2²³ fractions giving each value (the port's own `RandRange` truncation, not an idealised uniform) |
| §8.3 | Θ | defence and resistance ≥ 0; the searched box encloses Θ |
| §8.2, A-1 | "the tested group is the first group that reaches its N" | **ruled** (controller, 2026-12-15; protocol §8.2 note): for P-DMG the unbuffed group of the stored fit (Task 35, K161). No R group reached N1; the first `Superior Impact` group to reach N2 was the priest under `Strength of the Beast` and `Aarvad's Myth` (displayed attack 2176, 72 hits), whose damage term is open (mining §5: the effective attack 2111 … 2148 is not the displayed one), so it cannot share θ with an R group of the port. Task 12a, the drop sample and any top-up are recorded without buffs; confirmed by K169 (2) |
| §8.5 | M1's kills | the Mountain Harpie kills by the mining's attribution of each experience frame (the UDP records name no monster) |
| §8.6 | "the first R1 sitting ticks that do not reach the maximum" | a tick is the difference of two consecutive records of one resource (HP or MP) of a sit, counted per resource; a record whose value is the maximum is not counted; the port runs at the earlier record's state with the other resource at its latest record |
| §8.6 | "after the stand-up" | the first record that takes the sitter's state flag from the sit value: a c2s 0x18 other than the sit request, or the sitter's s2c 0x18 echo with a flag other than 2 (the client's stand-up record is not captured yet; any accepted action stands a sitter up on our server, `posture.rs`, so any such change ends the sitting) |
| §8.4 | the hits taken of the tested group | the HP records about the recording priest's placeholder actor (the attacker of the fight's own attack records) that take HP with a melee hit's armour wear in the same frame |
| §8.7 | the cells | an item number counts once per box entry (a stack once); "gold received" a kill with a gold entry above 0; "nothing received" a kill with neither |
| §8.7, K169 (1) | a group slot in Task 36's mapping | **ruled** (K169 (1)): the group's received members map the slot's chance together, each member's cells its share of the group's drops × 10,000, both half up |
| §8.8, K169 (3) | P-GOLD's fitted `money` | **ruled** (K169 (3)): the middle element of the values that hold every K2 amount, as P-DMG; not a fit from the first half |
| §8.7, K167 | a pooled cell's X² | a pooled cell with E = 0 and an observation is an infinitely bad fit (X² = ∞: a refit chance 0 meets a received item); one with neither adds nothing. "Gold received" keeps the structure's share (mode 3 gives gold whenever its gates pass); Task 36 refits `money`, not whether gold drops |

## 10. Not covered (protocol §10; stay `guessed` in the register)

No recorded sample exercises these terms, so no parity test claims them: the attack coefficients of weapon kinds other than the club and the mace; the `sHitFor<Class>` / `sAddFor<Class>` columns of the other classes (the observed `Superior Impact` hits are on monsters and take `hit`); other classes' skills and regeneration terms; class reduction and loyalty in PvP; the party experience split and kill credit with several attackers; the experience level-difference rule beyond the observed gaps; drop dependence on the killer's level, a premium or a party; the stats of monsters other than Mountain Harpie, Chicken and Manki (P-LB reads the stored rows of the last two, `guessed` by Task 35's rule); the death loss at other levels and a PvP death; combo skills; the monster-to-player formula itself (HDKO F7, P-HIT tests its fit, not a body); the effect of the attack buffs on damage (mining §5).
