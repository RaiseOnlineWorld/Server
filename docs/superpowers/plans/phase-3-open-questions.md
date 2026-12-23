# Phase 3 (Combat) — open questions for the user

These are the decisions of the Phase 3 plan (`docs/superpowers/plans/2026-12-11-phase-3-combat.md`) that belong to the user (K43). For every question the **first option is the recommendation**, with one line of why. Technical choices with a sensible default are decided in the plan itself (its section "Decided in this plan", D-1 … D-10) and are not asked here.

## Answers (2026-12-11, decision K132)

The user answered all twelve; the plan follows the answers.

| Q | Answer |
|---|---|
| Q1 | A: PvE plus basic PvP (damage, kills, death and revive where the zone allows PvP; class reduction, loyalty on a kill); anger gauge, rankings, wars in Phase 7 |
| Q2 | A: the bank is Phase 4 with trade |
| Q3 | A: sessions A (~60 min), B (~45 min), C (~300 kills of one monster type, several sittings) |
| Q4 | **Changed:** the user's **Priest** is the only official observation character. The existing official captures already hold monster kills with the basic attack (R) and with skills; plan Task 4 mines them first. Formula terms the Priest cannot separate for the other classes stay guessed |
| Q5 | A: monsters of the spawners in the served zones; observed values where captured, a written level rule otherwise, all guesses listed |
| Q6 | A: deterministic part exact, every hit inside our range, a pre-registered distribution test |
| Q7 | A: first half sets the chances, held-out half tested with chi-square at α = 0.01 (fixed seed) |
| Q8 | A: one death of the low-level official character |
| Q9 | A: GM content editors in Phase 8 |
| Q10 | A: items first (E2E-A shop, inventory, equipment) |
| Q11 | A, with a stop: documentation, RE and observation start now; when Phase 2's code and these tasks are done, Phase 2 is reported and Phase 3 stops; no Phase 3 code before the Phase 2 acceptance |
| Q12 | A: towers and time bosses in Phase 7 with the events; HDKO's implementation is studied as a Phase 7 input (plan Task 7a, inspiration only) |

## Batch 1 — scope

### Q1. Player-versus-player combat in Phase 3

- **A (recommended):** PvE plus PvP damage, kills, death and revive between players in zones whose rules allow PvP (class reduction from `content.class_reduce`, loyalty on a kill as observed or registered as guessed); the anger gauge, rankings and wars stay in Phase 7. *Why: combat is written once for every `Unit`, Death Valley is already a served zone, and leaving PvP out would mean a second pass over the same code.*
- **B:** PvE only; every player-versus-player path waits for Phase 7.
- **C:** Full PvP now, including the anger gauge and the rankings.

Changes if not A: Tasks 8 (rows `SendClinetLoyaltyChange`, `ClinetUpdateAngerGauge`), 24, 26, 40.

### Q2. The bank (account storage and bank gold)

- **A (recommended):** Phase 4, together with trade. *Why: K129 names inventory, equipment, shop and drop; the bank is shared by all characters of an account (K57), so it is a cross-owner exchange like trade, and the Phase 3 item core is built to take it later.*
- **B:** Phase 3, on the new inventory core (adds the bank RPCs and the bank-gold transfer to the item tasks).

Changes if B: Tasks 1, 8, 15, 19 and one more E2E step.

### Q3. Official observation budget (K33)

- **A (recommended):** three kinds of official session: A combat and progression (about 60 minutes), B items and economy (about 45 minutes), C a drop sample of about 300 kills of one monster type, in several sittings. *Why: these give every value the exit criteria need (damage, experience, shop prices, item effects, regeneration, drop parity) with one monster type as the parity anchor.*
- **B:** Only sessions A and B; drop chances stay guessed and the drop parity exit criterion is deferred (this changes a roadmap exit criterion).
- **C:** A larger programme: also a second monster type for drops (about 600 kills in total) and a second level range for the formulas.

Changes if not A: Tasks 5, 12, 34, 36 and the spec criterion 8.

### Q4. Official characters used for observation

- **A (recommended):** one melee character (Warrior or Rogue) and one caster (Mage or Priest), each near the level of the chosen monster. *Why: two classes give two independent data points for every formula fit (damage, regeneration, experience), which one class cannot separate.*
- **B:** One character only; the formulas are fitted on its class and stay guessed for the others.
- **C:** All four classes.

Changes if not A: Tasks 5, 10, 34.

## Batch 2 — data and parity

### Q5. Which monsters get statistics and spawn in Phase 3

- **A (recommended):** the monsters of the spawners in the zones Phase 2 serves; observed values where the sessions capture them, the rest filled by a level-based guessed rule (written down, every value marked guessed and listed at acceptance). *Why: the served zones are populated and playable, and every guess stays visible and replaceable (K33, R-PROTO-10).*
- **B:** Only the monsters observed in the official sessions; every other spawner stays empty.
- **C:** As A, plus one levelling field zone that you name (its spawners and monsters added to the served set).

Changes if not A: Tasks 14, 18, 35, 36.

### Q6. Damage parity if the official damage has a random spread

- **A (recommended):** the deterministic part (attack, defence, factors) must match exactly, every recorded hit must fall inside our computed range, and the distribution of hits must pass a statistical test whose sample size and threshold are written down before collecting. *Why: a random spread cannot match hit by hit, and this is the strictest test that is still possible (R-TEST-5).*
- **B:** Bounds only: every recorded hit inside our computed range, no distribution test.
- **C:** Strict one-to-one per hit (only possible if the official damage turns out to have no random part).

Changes if not A: Tasks 5, 24, 34 and the spec criterion 8.

### Q7. Drop parity method

- **A (recommended):** the first half of the drop sample sets the chances; our server, with a fixed seed, is tested against the held-out second half with a chi-square test at α = 0.01. *Why: it checks both the drop model (independent slots or one pick) and the values on data the chances were not fitted to.*
- **B:** The whole sample sets the chances, and parity only checks the model.
- **C:** Chances stay guessed (HDKO-like) and drop parity moves to Phase 8.

Changes if not A: Tasks 5, 12, 34, 36.

### Q8. A death on the official character to observe death and revive

- **A (recommended):** yes, one death of the low-level official character in session A, with a revive in town. *Why: the death messages, the revive choices and the experience lost are not in any capture, and the cost is one low-level death.*
- **B:** No; the death penalty and the revive sequence use HDKO's rules as guessed values until a later observation.

Changes if B: Tasks 10, 26 (more guessed values in the register).

## Batch 3 — tooling, order, start

### Q9. In-game GM content editors

The client has GM RPCs that edit content at run time: the skill editor (`Server_UpdateSkillMain`, `Server_UpdateSkillType1` … `9`, `18` and their client replies), the magic-trigger editor, and the item, set-item and drop-info editors.

- **A (recommended):** Phase 8, with the operator tooling (the admin API edits the override tables there). *Why: they are operator tools, not gameplay, and a run-time content edit needs the override and reload design of K52 done once for all tables.*
- **B:** Phase 3, writing the K52 override tables from the GM RPCs.
- **C:** Phase 3 answers the read requests (the GM sees the current values); the writes wait for Phase 8.

Changes if not A: Tasks 8, 32.

### Q10. Which real-client checkpoint comes first

- **A (recommended):** items first: E2E-A (shop, inventory, equipment) is the first session, combat follows. *Why: it is the shortest path to a playable checkpoint and K129's own reason ("no attack without items").*
- **B:** Combat first: monsters and basic attacks before the shop.
- **C:** No preference; the three implementers take the tasks in the plan's wave order.

Changes if not A: the order in which the controller hands out the ready tasks of waves 3–5.

### Q11. Early start while Phase 2 closes

- **A (recommended):** the documentation, RE and observation tasks of Phase 3 (enum review, offline capture mining, peer requests, the observation plan, then the official sessions) start now; code starts after the Phase 2 acceptance. *Why: RE and observation are the long lead items and do not touch the Phase 2 code.*
- **B:** Nothing of Phase 3 starts before the Phase 2 acceptance.

Changes if B: the execution setup only.

### Q12. Death Valley towers and the time bosses

- **A (recommended):** Phase 7, with the events they belong to (the towers are server-only event actors; the time bosses are daily events, K64 D3). *Why: their behaviour is event state (ownership, windows, rewards), not normal spawning.*
- **B:** Phase 3, spawned as normal monsters with guessed values.

Changes if B: Tasks 14, 18, 35.
