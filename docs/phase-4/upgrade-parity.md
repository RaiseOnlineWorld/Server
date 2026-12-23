# Upgrade parity: pre-registered protocol (Phase 4, Task 11a)

Status: written 2026-12-19, **before any upgrade was recorded** (R-TEST-5). Approved by the user as written (K188, 2026-12-20); the user runs it later. After the first attempt no number of sections 2 to 4 changes; an amendment is added with its date and only for data that does not exist yet. The rules for capturing are those of [`observation-protocol.md`](../phase-3/observation-protocol.md) §2.

## 1. What is tested, and what it costs

| | |
|---|---|
| **Question** | Does the official server upgrade a common item from **+6 to +7** with the chance in our table, **75 %**, and from +1 to +6 always? |
| **Item** | any common armor at +1 for 480 gold, for example `Warrior Leather Bracers (+1)` (201004001), sold by Marcus and Draga |
| **Scroll** | `Common Upgrade Scroll` (379221000), 30,000 gold, sold by Shael, the scroll merchant |
| **Expected length** | **25** attempts at +6 if the table is right (24.4 on average; 9 times out of 10 at most 38) |
| **Longest possible** | **45** attempts at +6 |
| **Gold, expected** | **5.0 million** (150 scrolls, 25 armor pieces) |
| **Gold, at most** | **9.0 million** (270 scrolls, 45 armor pieces) |

**Cost of one attempt at +6.** The item has to climb from +1 first: 6 scrolls (180,000), the fees 800 + 1,200 + 1,600 + 2,400 + 4,800 + 8,000 = 18,800, and the item (480). Together **199,280 gold** without a premium discount. If the table is wrong at a low grade, the test ends much earlier and cheaper.

**Why this cell is the cheapest.** A chance near the middle needs few attempts; a chance near 0 or 100 % needs many. Among the cells with a middle chance, the common class is the cheapest by far:

| Cell (guessed chance) | Scrolls per attempt, climb included | Gold per attempt |
|---|---|---:|
| **common, +6 (75 %)** | 6 x 30,000 | **199,280** |
| rare, +6 (60 %) | 6 x 120,000 | about 814,000, not counting the items lost on the way |
| epic, +2 (79.2 %) | 2 x 1,400,000 | about 2,820,000 |
| epic, +3 (52.8 %) | 3 x 1,400,000 | about 4,240,000, not counting the items lost at +2 |

The five steps below +6 have to be paid anyway, so they are tested for free.

## 2. Hypothesis and error levels

- **H0:** the chances of class 1 with scroll 379221000 are the proposed ones: 10000 at +1..+5 and **p0 = 7500** at +6 (`upgrade_rate.md` §7a). These are `guessed` values; the test is allowed to prove them wrong.
- **Alternatives the test must notice:** p = 0.50 or less, or p = 0.95 or more, at +6.
- **α = 0.01** for rejecting a true table, as every test of Phase 3. Exactly 0.0093 with the rule below.
- **Power:** 0.81 at p = 0.50, 0.84 at p = 0.95, 0.99 at p = 0.40, 1 at p = 1. Between 0.60 and 0.90 the test mostly cannot tell (it accepts 0.60 in 67 % and 0.85 in 89 % of cases). That is the price of the low cost; section 7 says what follows from it.
- The roll is read as in the client's one complete upgrade executor (0..10000, both included, success if chance >= roll), so 7500 is 0.7501. That changes none of the numbers above.

## 3. Decision rule

A sequential test (two probability ratio tests, p0 against 0.50 and p0 against 0.95) stops as soon as the result is clear. A fixed sample with the same error levels needs all 45 attempts every time.

**Rule A, steps +1 to +5.** A single failure means the table is wrong at that grade: **stop, "rejected"**. Under H0 a failure cannot happen, so this rule costs no error.

**Rule B, step +6.** After every attempt at +6 count the successes **S** and the failures **F**, over all items. Find the row of F:

| Failures F | Stop, **rejected** (chance is lower) | Stop, **accepted** | Stop, **rejected** (chance is higher) |
|---:|---|---|---|
| 0 | — | — | S = 22 |
| 1 | — | — | S = 29 |
| 2 | — | — | S = 36 |
| 3 | — | — | S = 42 |
| 4 | — | S = 13 or more | — |
| 5 | — | S = 15 | — |
| 6 | — | S = 16 | — |
| 7 | — | S = 18 | — |
| 8 | S = 0 | S = 20 | — |
| 9 | S = 2 or less | S = 22 | — |
| 10 | S = 4 or less | S = 23 | — |
| 11 | S = 5 or less | S = 25 | — |
| 12 | S = 7 or less | S = 26 | — |
| 13 | S = 9 or less | S = 26 | — |
| 14 | S = 11 or less | S = 26 | — |
| 15 | S = 12 or less | S = 26 | — |
| 16 | S = 14 or less | S = 26 | — |
| 17 | S = 16 or less | S = 26 | — |
| 18 | S = 17 or less | S = 26 | — |
| 19 | S = 19 or less | S = 26 | — |
| 20 | always | — | — |

Otherwise go on. The 45th attempt always ends the test.

**How it is computed.** An attempt changes two sums: against 0.50 a success adds ln(0.75 / 0.50) and a failure ln(0.25 / 0.50); against 0.95 a success adds ln(0.75 / 0.95) and a failure ln(0.25 / 0.05). Reject when one sum is at most ln(0.005 / 0.9); accept when both are at least ln(0.995 / 0.1). At 45 attempts, the last one: reject at S <= 25 or S >= 42 (the exact two-sided binomial limits for n = 45, at most 0.005 on each side), else accept. A state from which only one result is still possible ends the test at once; that is already in the table and changes no result. The error levels of section 2 were computed exactly over all paths, not simulated. The parity test of Task 11b recomputes the table from these constants and compares it with this one.

## 4. Exact checks on the same attempts

They cost nothing extra and have no tolerance.

| Check | Pass |
|---|---|
| **P-UPG-COST** | the gold drop of every attempt equals `upgrade_cost`, less the premium discount noted in step 0 |
| **P-UPG-SCROLL** | every attempt takes exactly one scroll, on success and on failure |
| **P-UPG-RESULT** | every success gives `item_id + 1` |
| **P-UPG-FAIL** | every failure removes the item |
| **P-UPG-BONUS** | the upgrade bonus of the character (0x13/0x02, attribute 31) is 0 or absent for the whole session |

## 5. Procedure for the user

Preparation:

- Our server is stopped, the official client is untouched, and the capture runs (observation-protocol §2, points 1 to 5). **Nothing is injected.**
- About 9 million gold on the character. Buy in portions if you like: 10 armor pieces and 60 scrolls at a time.
- No macro, no auto-clicker. If a captcha appears, solve it and go on.

| Step | Say | Do | Note |
|---|---|---|---|
| 0 | `#u0` | Take off every Nyra of level 31 or higher (it adds 1 % to upgrades). Put nothing else in the anvil than item and scroll: **no** Arcana Scroll, **no** paid booster. | premium yes/no and its name; gold |
| 1 | `#u1` | Dorion, Marcus or Draga: buy the +1 common armor pieces. Shael: buy Common Upgrade Scrolls. | gold before and after |
| 2 | `#u2` | Anvil (Vintair, the blacksmith): lay in one +1 piece and one scroll. **Only look.** | **the "Total Chance" the window shows** and the "Total Cost" |
| 3 | `#u3` | Move the paid booster slider to about half and to the maximum, then back to **zero**. Pay nothing. | price and percent at both positions |
| 4 | `#u4` | Press **Preview** once. Wait 5 seconds. | which item the preview shows |
| 5 | `#u5` | Press **Confirm** once (first real upgrade, +1 to +2). Wait 5 seconds. | success or failure |
| 6 | `#u6` | Go on with the same piece up to +7, one attempt at a time, about 5 seconds apart. When it fails, or when it has reached +7, take the next +1 piece. | a tally sheet: piece number, and per attempt the grade and S or F |
| 7 | — | After every attempt **at +6** look at the table of section 3. Stop when the table says so. A failure below +6 also ends the test. | S, F, the last row |
| 8 | `#u8` | Final gold. Stop the capture. | gold |

**If step 2 shows a chance other than 0.00 %, stop after step 5 and tell the controller.** Our data says the official client shows 0.00 %, because its table is empty. A real number on the screen would give every chance for free, and no sample is needed.

**Breaks** are allowed. The tally goes on in the next sitting; nothing is thrown away.

Optional, free of charge, only looking: lay an Elite Upgrade Scroll on an epic item and note the cost; lay an Intelligence enchant scroll on an armor piece and note whether it is taken; lay a relic in the relic window and note whether it is accepted.

## 6. What the capture has to show

| Record | Question it settles |
|---|---|
| c2s `ServerUprageItemBp` of steps 4 and 5 | **`Type`:** the client's Blueprint sends 2 on Preview and 1 on Confirm, against the labels of `EUpgradeType` (1 = AccessoryUpgrade) and `EUpgradeRequestType` (1 = PreviewNextItem). One of each, with the markers `#u4` and `#u5`, decides it. Expected: step 4 carries 2 and is answered by `ClinetUprageItemPreview` alone; step 5 carries 1 |
| the same record | `itemslot`, `SlotScrollArray`, `PriceType`, `PriceValue`, `ExBoosterPercentage` without a booster |
| `GetUpgradeRequiredDatas_Server`, `Client_ResultUpgradeRequiredDatas` (step 2) | whether the server sends fee and materials, and whether they equal our tables |
| `Client_UpgradeResultCallback`, `ClinetUprageItemSonuc`, `ShowAnvilFx`, the inventory and gold records (steps 5 and 6) | the order of the records for a success and for a failure; the byte goldens of 11b |

`ShowAnvilFx` is also sent for other players at the same anvil (4 in the capture of 2026-12-12). Only the attempts with the user's own request count.

## 7. After the test

| Result | What follows |
|---|---|
| **Accepted** | The values of class 1 at +1..+6 become `observed`. The others stay `guessed`: the test says nothing about them. |
| **Rejected** | The sample gives new values: per grade `successes / attempts x 10000`, rounded half up. They go to the user for approval. The same sample can **not** also confirm them (it would agree with itself), so a new run follows, with the rule of section 3 recomputed for the new p0 and written down here before it starts. |
| **Stopped at step 2** | The shown chances are read off for every scroll and class and become `observed`. |

**The limits of this test, stated openly.** It checks one cell of 888 and the five steps below it. The steps +1 to +5 are checked weakly: 17 climbs without a failure, the shortest accepted run, only exclude a failure chance above 16 % (25 climbs: above 11 %), at 95 % confidence. A true chance of 97 % at one of them passes 17 climbs in 60 % and 25 climbs in 47 % of cases. It separates 75 % from 50 % and from 95 %, not from 65 %. A finer answer gets expensive quickly: separating 75 % from 65 % at the same error levels takes 258 attempts with a fixed sample, about 51 million gold.

## 8. What the parity test of Task 11b requires

**Amended 2026-12-20, before any attempt was made** (review of Task 11a, I-2). The first version also passed on a rejected sequence. Sections 2 to 4 are unchanged.

The test reads the recorded outcome and passes on exactly one of two paths.

**Path A, a sample was taken.** `upgrade_parity_accepts_the_chances_of_the_table` passes only if all of this holds:

1. The chances the sequence is judged by are the ones **`content.upgrade_rate` holds now** for class 1, scroll 379221000, at +1 to +6. They are read from the table, not written into the test.
2. The sequence is replayed in order through section 3 and ends in **"accepted"**. A failure at +1 to +5, "rejected", and a sequence that ends without a stop are red.
3. It has at least 17 attempts at +6 (the shortest way to "accepted": F = 4, S = 13), at least 17 at each of +1 to +5, one preview and one real upgrade.
4. Our production roll gives the same chance exactly: the number of the 10,001 roll values that succeed, not a sample.

A rejected sequence therefore stays red until new values are approved **and** a new run, judged by the rule computed for them, accepts them. The rejected sequence stays in the repository and is not reused.

**Path B, the window showed the chances (step 2).** No sample exists and section 3 does not apply. `upgrade_parity_equals_the_shown_chances` passes only if:

1. the recorded reading names scroll, class, grade and the shown percentage for at least +1 to +6 of class 1 with scroll 379221000, each with the frame or the screenshot time it comes from;
2. every reading equals the value in `content.upgrade_rate` exactly (percent x 100), and the rows read are `observed`;
3. point 4 of path A holds.

**Neither path:** with no recorded outcome the test fails ("no official sample"); it is never skipped. If both exist, both must pass.

**Where it is (Task 11b).** Both tests are in `crates/ro-game/tests/upgrade_parity.rs`, category `parity` (`docs/tools/ci.md`): they are red until an outcome is recorded, so they run at the phase acceptance only, as the pre-registered tests of Phase 3 do. The outcome goes into `tests/golden/2026-12-04/phase4/official/upgrade-parity.json`; `crates/ro-game/tests/support/upgrade_parity.rs` names its form. The table of section 3 is recomputed from its constants and compared state by state in `ro-game::upgrade` (`parity::the_written_table_is_the_computed_rule`), which runs in every gate.
