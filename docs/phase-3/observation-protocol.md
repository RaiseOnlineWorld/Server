# Phase 3 — observation protocol: official sessions A, B, C and the pre-registered parity tests (Task 5)

Phase 3 plan Task 5 (`docs/superpowers/plans/2026-12-11-phase-3-combat.md`, "Observation capture plan", Tasks 10, 11, 12, 34). Rules K33, K125, K126, K132 Q3/Q4/Q6/Q7/Q8, R-TEST-3/4/5, R-SEC-1, R-PROC-6, spec §18.3. Main input: `docs/phase-3/observation-offline.md` (Task 4, cited as "offline §n").

This document holds what the plan calls `observation-plan.md` (the sessions) and the pre-registered half of `parity.md` (the tests, §8). Task 34 records its results against §8.

**Status: draft for approval, written 2026-12-11.** Approval: pending (Task 5 step 2, AskUserQuestion). The approval date and K-number go here.

**Lock (R-TEST-5).** After approval and before the first official step, nothing in §8 changes: not a sample size, not a bin rule, not a threshold, not a seed. A change needs a new approval before more data is collected, and data collected before the change is not reused for the changed test. A failing test is fixed in the formula or the data, never by changing §8 (R-TEST-4).

**Names.** The two observation characters are **Priest L57** and **Priest L82** (Task 4's P57 and P82; both `EPlayerClass` 112). No character name, account, key, token or server address appears in this document, in the screen notes or in a marker.


> **Approved with the user's answers (K134, 2026-12-11).** The user records with their own observation Priest and chooses the monsters and skills while recording; the analysis reads the character's level, the monsters and the skills from the recordings. The monster, character and skill choices below are suggestions. The sample sizes and thresholds of §8 are approved as fixed numbers and do not change after collecting starts (R-TEST-5).

## 1. What Task 4 already settled, and how that trims the sessions

| Finding (offline §) | Consequence here |
|---|---|
| 12 kills, all one-hit kills: each shows only the HP the target had, a lower bound of the damage (§1.4) | 0 existing samples count toward N1, N2, N3. The 12 kills stay as lower-bound checks (§8.9). M1 must survive several hits |
| Priest L57 (attack 511) one-shots a Chicken (20 HP) (§1.2) | Monsters with at most a few hundred HP (Chicken 20, Manki 210, Monkster 280) cannot be M1 for damage (§4.1) |
| No experience message after 12 kills; the client sends `Server_SetDisableXPGain` at every login, value not readable (§1.5) | 0 existing samples count toward K1. XP gain is set ON and checked on screen before every session |
| MP standing regeneration fits the KO 2369 term at two levels; no HP while standing; tick about 5 s (§7.3) | `#a7` drops the 60 s of standing: only sitting and the stand-up remain |
| 0x23 fields settled for 48 skills; the buff end is 0x11 sub 4 (§5) | `#a8` is cut to the speed check and one heal |
| Armour → defence, weapon → attack (club) and max HP formulas fit (§7.1) | `#b4` does each equip and unequip once, for the max MP formula, the unarmed term and a non-club weapon |
| Weapon wear −1 per landed R hit (§7.2) | Kept as a re-check only; `#a3`, `#a4` and `#b7` look at skill wear and armour wear |
| Reason 2 of 0x38 = the 3.0 s town-return re-use window (Phase 2) | `#a6` separates "damage taken" from "damage dealt" and checks reason 1 (HP too low) |

## 2. Capture setup (every session, every sitting)

This is the setup of the Phase 2 official session (`docs/phase-2/official-session.md`, header) and of the prototype's verified procedure (`C:\riseonlinepoc\docs\full-proxy-capture-and-key-extraction.md`, section "2026-12-06 UPDATE"; capture script `C:\riseonlinepoc\scripts\start-official-capture.ps1`). Addresses and keys are in those files and are not repeated here.

1. **Our Rust server is stopped.** The prototype runs only as the official-session proxy, never at the same time as our server (R-PROC-6; plan "Global Constraints").
2. **The official client runs unchanged:** original EOS and EAC. **Nothing is injected and no memory reader is attached to the official client** (no UE5CEDumper, no Cheat Engine; spec §18.3). The only evidence is the proxy capture plus what the user reads off the screen.
3. HTTP goes through the local proxy (hosts file); the zone traffic passes through to the official zone server; the raw capture runs on **all interfaces** (the capture script), and the proxy writes the plaintext Socket.IO records.
4. **Check that the capture is recording:** one minute after the login, the capture file must be growing (one 2026-12-06 capture was 392 bytes because only one interface was recorded).
5. **Markers.** At the start of each step, type the step's marker in **Say** chat, for example `#a3`. Sub-steps have a letter: `#a6a`, `#a6b`. The proxy records the chat line with its time; that time aligns the step with the zone frames. A marker is only the code: no name, no comment.
6. **Screen notes.** Keep a local text file or paper sheet with the values each step asks for (§5–§7, "Note"). Write "Priest L57" or "Priest L82", never a character name. The notes are handed to the controller; they are never committed as they are.
7. **Screen recording (optional, recommended for session A).** A local screen recording (for example the Windows Game Bar) is a backup for damage numbers in case a hit value is not on the wire. It stays on the machine: it shows other players' names (R-SEC-1).
8. **If EAC ends a sitting:** stop the capture, start a new capture file, log in, type the marker of the next unfinished step and go on. Samples already taken are kept; a step is never restarted from zero because of a break.
9. **After the session:** give the controller the capture file names and the notes. The controller decrypts locally (K125; the session-key files are never copied), walks the captures and writes facts only (Tasks 10–12).

## 3. Characters

| | Priest L57 | Priest L82 |
|---|---|---|
| Profile (offline §1.1) | Level 57; attack 511; defence 184 with cap, vest, gloves, pants and boots; max HP 766, max MP 1914; weapon `Paladin Club` (974190236, `Damage` 88, kind 42) | Level 82; attack 1332; defence 341; max HP 4154, max MP 3336; weapon `Earthshaker (+7)` (146110047, `Damage` 156, kind 42) |
| Last seen in | Lunaskar Kingdom 1 (every 2026-12-10 session) | Dorion 1 |

**Recommendation:**
- **Session A: Priest L57.** The Beast (M1) survives several of its hits, but only about 3–4 of Priest L82's (estimate, §4.1). Q8 wants the death at low level. Its attack, max HP and MP regeneration are already fitted (offline §7), so session A completes one profile.
- **Session B: Priest L82.** It survives anything in Dorion while wearing the cheap test gear of `#b4`/`#b7`, and its unarmed attack gives the second data point for the register row "Unarmed attack: `Damage` 1" (§9). It gives a second level for the sitting regeneration (`#b11`).
- **Session C: Priest L82.** One hit per Manki, no risk, fastest.

**Alternative:** everything on Priest L57. That works too, but `#b7` with a `Damage` 14 mace becomes slow and risky (attack about 150 by the club formula of offline §7.1), and session C gets slower.

The same character stays in its session from start to end. Session C uses one character for all its sittings.

## 4. Monsters and the skill

Known stats come from the wire (offline §3); the spawn data comes from the client's spawner slots (`data/builds/2026-12-04/data/levels/level-actors.jsonl`, `BP_SpawnerSlot_C` → `SIDSlotAIList`: npc id, count, `RegTime`; the unit of `RegTime` is not yet resolved). Damage estimates use the KO 2369 damage form with an assumed monster defence. They are **guessed** estimates (K40 inspiration), used only to choose; the on-screen check of each step decides.

### 4.1 M1 — damage, experience, hits taken, death

| Option | Stats | Where, how many | For Priest L57 | Verdict |
|---|---|---|---|---|
| **Beast** (npc 40021) | level 38, max HP 2226, max MP 2824 (D6A-L) | Lunaskar Kingdom: 3 spawner slots of 5 Beasts (15; the same slots repeat in `L_LunaskarKingdomNew`), `RegTime` 35; world map Beast marker (slot `Beast3_13`, POI verified, `poi-cross-check.md`) | about 7–12 R hits per Beast (estimate); the AI attacks a player within about 5 m (`npc_ai_trigger` sample row; unit open, G-P3-02) | **Recommended** |
| Big / Medium / Small Training Dummy (npc 505052 / 505051 / 505050) | not on the wire yet: level and HP come from their 0x03/0x05 entry | Dorion: 8 slots each, `RegTime` 5 | no counter-attack, no risk | Alternative for `#a2`/`#a3` only: it probably gives no experience, no hits taken and no death, so the Beast is still needed for `#a4`, `#a5`, `#a11` |
| A Lunaskar monster near level 57 | unknown until seen | the larger Lunaskar spawn groups (15–20 per map file): Beholder, Mad Pig, Treant, Awful Beast, Angry Crab, Elder Troll, Giant Hornet, Megantereon, Oracle, Soothsayer, Troll Chieftain | unknown | Fallback only (rules below) |
| Chicken (55006), Manki (52009), Monkster (52010) | level 4 / 10 / 13, HP 20 / 210 / 280 | — | one or two hits (Chicken and Manki died in one hit in offline §1.2; Monkster by its HP) | Rejected for damage |

**Decision rules, fixed now:**
- **M1 check (`#a2`, first Beast).** If the first Beast dies in fewer than 5 R hits, M1 becomes the first monster of the fallback list, in the order above, whose target frame shows a level between 45 and 62 and that takes at least 5 R hits. Type `#a2` again and start over with it.
- **XP check (`#a2`, first three kills).** XP gain is ON (checked in §5). If no experience line appears after the first three M1 kills, the experience kills of `#a5` use the fallback rule above (the "XP monster"); damage samples stay on M1. The cause (level difference or a server rule) is what R3-09 and Task 27 then resolve.

### 4.2 M2 — the drop sample (session C)

| Option | Stats | Where, how many | Client drop list (`RATE_INFO_MONSTER` rows) | Speed for 300 kills | Verdict |
|---|---|---|---|---|---|
| **Manki** (52009) | level 10, HP 210 (S3-D) | Dorion: 39 slots, `RegTime` 5 | 3 rows: pool 2, item 614200000 `Aarvad Essence`, pool 67001; the fan guide's list for a cross-check: local file `docs/research/local/guide-tables/_original/observation-protocol.md` | one hit each by either Priest; about 15 s per kill with the loot → about 75 min | **Recommended** |
| Beast (40021), M2 = M1 | as above | Lunaskar: 15, `RegTime` 35 | 5 rows: pools 6, 67002, 11002, 9001, item 379205000 `Upgrade Scroll (Middle Class item)`; the fan guide's list: same local file | 3–4 hits by Priest L82 → about 2 h | Alternative: one monster with every value (the plan's default), but slow |
| Chicken (55006) | level 4, HP 20 | Lunaskar: 14 slots, 42, `RegTime` 120 | 4 rows (55006, 650006320, 650006280 twice); S3-L had 8 kills and 8 `DropBox_C` opens (counts only) | slow respawn, spread slots → about 2 h | Alternative: small table, so few pooled cells |

### 4.3 M3 — second target profile (optional, `#a12`)

The first monster type met in Lunaskar, not the Beast, whose level differs from 38 and that takes at least 5 R hits of Priest L57. It gives a second defence value for the damage formula. If none is in reach, `#a12` is skipped.

### 4.4 S1 — the skill of `#a3`

One Type-1 attack skill of Priest L57 is used for all of `#a3`. Fixed preference order (the first one on Priest L57's skill bar is used; the user confirms it at approval):

| Order | Skill (MAGIC_TABLE / MAGIC_TYPE1) | `hit` / `sHitForPriests` / `AddDamage` | `Msp` | Why |
|---|---|---|---|---|
| 1 | `Superior Impact` 30156912 (page 1128, `SkillLevel` 10) | 290 / **300** / 50; the description says "%350" | 280 | It separates the generic `hit` column from the class column, and Priest L82 already used it (K12). While M1 needs at least 5 R hits (§4.1), one opener (about 3 × an R hit + 50) stays below the Beast's 2226 HP, so it is not a lethal (censored) hit |
| 2 | `Greater Impact` 30156664 / 30156977 / 30157013 (level 50) | 200 / 200 / 50 | 150 | hit ratio and an added term |
| 3 | `Impact` 30156609 / 30156988 / 30157022 (level 40) | 150 / 150 / 50; the description says "200%" | 125 | the cheapest with an added term |

None of the three has a Type-2 or Type-4 part (`Type2` 0), so the R hits that follow it on the same Beast stay in the same R group.

## 5. Session A — combat and progression (Priest L57, Lunaskar Kingdom 1, M1 = Beast; about 65 min)

### 5.1 Preconditions (check before the capture starts)

- **Character:** Priest L57, alone (no party), no pet or summon out, no mount, no auto-hunt helper.
- **XP gain ON:** in the game options, the setting that stops experience gain (the client reports it with `Server_SetDisableXPGain` at login) is **off**. Set it before the capture, then log out. The login made with the capture running carries the value. Note the option's label and state.
- **No buff active:** no scroll, food, potion or skill buff icon (the captures show many scroll and food buffs; they change attack and defence). Do not use any during the session.
- **Gear:** the set of the 2026-12-10 session (defence 184): `Paladin Club` 974190236, cap, vest, gloves, pants and boots. Nothing is equipped or unequipped during the session. Every item has durability left.
- **Skill bar:** S1 (§4.4), the heal skill (`Healing Spring`, MAGIC_TYPE3 `FirstDamage` 1000, `Msp` 90, was seen in the captures; Priest L57's own heal if it differs), `Sprint` 30156120 (speed buff), health potions, mana potions.
- **Consumables, bought before the capture:** mana potions for about 2,000 MP (S1 = `Superior Impact`: 30 casts × 280 MP = 8,400 MP; a full bar plus standing regeneration over the session covers most of it; for example 2 `Great mana potion`, 10,000 gold each in list 253), and 5 health potions as a backup to the heal. With S1 = `Impact` no mana potion is needed.
- **Gold:** nothing to buy during session A. Note the gold at `#a1`.
- **Experience:** note the experience bar (percent and, if the window shows it, the exact value). If the bar is within a few percent of the next level, tell the controller first: a level-up changes the attack and splits the damage group (§8.2).

### 5.2 Order of the steps

`#a1` → walk to the Beasts → `#a2` → `#a3` → (`#a5` only if needed) → `#a4` → `#a7` → `#a9` → `#a10` → `#a6` → `#a8` → walk back to the Beasts → `#a12` (optional) → `#a11`.

The marker numbers are the plan's, so that Task 4 and the register can keep citing them; the order is changed so that the step ending in town (`#a6c`) and the death come late, and the channel change (EAC risk, Phase 2) comes after the main samples.

### 5.3 Steps

| Marker | Do on screen | Note from the screen | Time |
|---|---|---|---|
| `#a1` Baseline | Log in with the capture running. Open the character window and the skill window. Stand where you are. | Level; experience bar; HP, MP; attack, defence; STR, STA, DEX, INT, CHA; gold; the XP option state; "no buff icons" (yes/no); the skill chosen as S1 and its MP cost | 3 min |
| (walk) | Walk to the Beast area (world map Beast marker). Do not fight on the way. | — | 3 min |
| `#a2` Basic attacks (R) | For each Beast: target it, attack **only with R** until it dies. **8 Beasts.** No skill, no potion, no buff, no loot. | For the **first** Beast: its level and HP on the target frame, and how many R hits it took. For the first three kills: the experience line in chat (value) or "none". Any "miss" text | 5 min |
| `#a3` Skill opener | For each **fresh** Beast (full HP): cast **S1 once** as the first hit, then finish it **with R**. **30 Beasts.** Wait out S1's cooldown. Drink a mana potion when MP is below S1's cost (a potion does not change damage). No loot. | Weapon durability (tooltip) before the first and after the last cast; MP before and after the first cast; any refusal message of S1 | 15 min |
| `#a5` Experience top-up (only if needed) | Only if `#a2`+`#a3` gave fewer than 20 kills with an experience line (for example after a level-up, or under the XP rule of §4.1): kill Beasts (or the XP monster) with R until 20 such kills are reached. | The experience line of each kill | 0–8 min |
| `#a4` Being hit | Walk up to a fresh Beast and **let it attack you; do not attack**. Cast the heal skill when HP falls below half; drink a health potion if HP falls below a third. Go on for **about 70 Beast attacks** (about 4 min). At the end, stop healing at about half HP and kill the Beast **with S1** (this spends MP for `#a7`). | Durability of the five armour pieces (tooltips) before and after; HP before and after each heal; any miss or dodge text; any special Beast attack (another animation) | 6 min |
| `#a7` Sitting | Walk at least 30 m away from any Beast spawn. HP and MP should both be below 60 % (if MP is higher, cast S1 on a Beast first). Wait 10 s without fighting, **sit 90 s**, stand up and **stand still 20 s**. | HP and MP when you sit, every 15 s while sitting, and when you stand up | 3 min |
| `#a9` Channel change | `#a9a`: let a Beast hit you once and **within 1–2 s** open the channel window and change channel. `#a9b`: kill or leave the Beast, wait **at least 20 s** without fighting, change channel again; it should work. If the zone shows only one channel, skip `#a9` and note it. | The message text of `#a9a`; the channel name before and after `#a9b` | 4 min |
| `#a10` Spawn protection | Right after arriving on the new channel (the character blinks), **attack the nearest Beast with R at once**, while still blinking. If no Beast is in reach during the blink, note "no target"; the step can be repeated after any later login (for example after an EAC break). | Does the hit land (damage number)? Does the blinking stop at the hit? Does the Beast attack you? | 2 min |
| `#a6` Town-return refusals | Each try is **one single press** of the town key; after a refused press, wait at least 10 s before the next try. `#a6a` damage **taken**: let a Beast hit you, press town at once (within 1–2 s); **3 tries**. `#a6b` damage **dealt**: hit a fresh Beast once with R and press town at once, before it hits back; **3 tries**. `#a6d` low HP: with HP below a third and no fight for at least 10 s, press town once. `#a6c` control: heal to above 60 % HP, no fight for at least 10 s, press town once; you should go to town. | The text and number of each refusal message; whether `#a6c` worked | 8 min |
| `#a8` Speed buff and heal | In town, on a straight flat road: cast `Sprint`, run straight for 10 s; wait until its icon is gone; run straight for 10 s again. If HP is below full, cast the heal skill once on yourself. | The buff icon's time; HP before and after the heal (a 1000-point heal fills Priest L57's 766 HP, so these sessions see only capped heals; the uncapped value stays a register line) | 3 min |
| (walk) | Walk back to the Beasts. | — | 3 min |
| `#a12` Second monster (optional) | On M3 (§4.3): 20 R hits on it (kill it as needed), then let one hit you 20 times (heal as in `#a4`). | M3's name, level and HP on the target frame | 5 min |
| `#a11` Death (Q8) | Note the experience. Stand next to a Beast and let it attack; **do not heal and do not drink**. When you die, stay **10 s** on the death screen, then choose the **town** revive. | Experience before the death and after the revive (percent and exact value if shown); the death screen's buttons, texts and any timer; HP and MP after the revive; where you revived; durability tooltips before and after | 4 min |

Stop the capture after `#a11`.

## 6. Session B — items and economy (Priest L82, Dorion 1, M2 = Manki; about 45 min)

### 6.1 Preconditions

- **Character:** Priest L82, alone, no pet, no mount, XP gain ON (as in §5.1), in Dorion 1 town.
- **Gold:** at least **20,000** (the purchases below cost 5,520 by the client's prices; repairs and a margin come on top). Note the exact gold at `#b1`.
- **Inventory:** at least 8 free slots.
- **Premium:** note whether the account has premium (it changes the sell price, `npc_shop_item.md` §2d).
- **Gear:** your usual gear; note it at `#b1`.

Shops seen in the Dorion captures (`npc_shop_item.md` §2a): potions (list 253) Althea, Grishka; supplies (255) Sylas, Ruknar, Jaden; weapons (201) Adrian, Groth; armour (202) Marcus, Draga.

### 6.2 Order of the steps

`#b1` → `#b2` → `#b4` → `#b7` → `#b6` → `#b3` → `#b5` → `#b8` → `#b9` → `#b10` (optional) → `#b11` (optional).

`#b3` (sell) moves behind `#b4` and `#b7`, because the bought weapon and cap are worn first and are sold only after their repair (a worn item could sell for less, which would mix two questions).

### 6.3 Steps

| Marker | Do on screen | Note from the screen | Time |
|---|---|---|---|
| `#b1` Gold baseline | Log in, open the inventory. | Gold; weight; free slots; worn gear | 1 min |
| `#b2` Buying | Five purchases, one by one: `#b2a` 1 `Small health potion` (253; client price 200); `#b2b` 100 `Arrow` (255; 2 each; only the price is observed); `#b2c` 1 `Cyclops Mace (+1)` 140450041 (201; 2,520; class Priest, weapon kind 181); `#b2d` 1 `Priest Leather Cap (+1)` 281003001 (202; 600; `Ac` 16); `#b2e` 10 `Small health potion` in **one** purchase (2,000). | Gold after each purchase; any message | 6 min |
| `#b4` Equip effects | Open the character window after each change: `#b4a` unequip your weapon (unarmed); `#b4b` equip the Cyclops Mace; `#b4c` unequip your cap; `#b4d` equip the bought cap; `#b4e` if you wear an item with a max-MP bonus, unequip it and equip it again. Keep the mace and the bought cap on for `#b7`. | After each change: attack, defence, max HP, max MP, weight | 5 min |
| `#b7` Durability and repair | With the mace and the bought cap on: `#b7a` 3 min killing Manki **with R**, plus **5 casts of an attack skill** on Manki (`Superior Impact` if Priest L82 has it on its bar); `#b7b` 2 min standing still and letting a Manki hit you (no attack, no heal); `#b7c` repair the mace and the cap at a repair NPC. Then put your own weapon and cap back on. | Durability tooltips of the mace and the cap before `#b7a`, after `#b7a`, after `#b7b`; the repair cost of each item | 8 min |
| `#b6` Potions | With HP below full (after `#b7b`; if full, let a Manki hit you once): drink one `Small health potion` from the **bag**, then one from the **skill bar**. | HP before and after each potion | 3 min |
| `#b3` Selling | Sell back, one sale each: the Cyclops Mace, the bought cap, 5 `Small health potion`. | Gold after each sale | 4 min |
| `#b5` Inventory | Move the potion stack to an empty slot; swap two items; split 2 potions off the stack; merge them back; press sort; destroy the 100 arrows. | Any message | 5 min |
| `#b8` Shop distance | Open the potion shop. Walk straight away from the NPC about 3 m at a time and try to buy 1 potion after each step, until a purchase is refused or 25 m is reached. | The refusal message; whether the shop window stays open | 3 min |
| `#b9` Loot | Kill 3 Manki. For each: open its box, take **each item one by one, then the gold**. Kill a 4th Manki and **leave its box**; watch it until it disappears. | Items and gold of each box; the time the 4th box disappears, counted from the kill | 6 min |
| `#b10` Weight (optional) | Buy potions until the weight warning appears, then try one more purchase. | The warning text and weight values | 3 min |
| `#b11` Sitting at level 82 (optional) | Cast an attack skill on Manki until MP is below 60 %; walk 30 m from any Manki, wait 10 s, sit 60 s, stand still 20 s. | MP (and HP if below full) at sit, every 15 s, at stand-up | 3 min |
| `#b12` Gate, then town (optional) | Only if you use a gate anyway: right after arriving, press town once within 3 s. | The message | 1 min |

## 7. Session C — drop sample (Priest L82, Dorion 1, M2 = Manki; 300 kills in 2–3 sittings)

### 7.1 Preconditions (every sitting)

- **Character:** Priest L82 in all sittings, alone, no pet, no mount, XP gain ON (the experience of each kill is extra data for the level-difference rule; not a parity test).
- **Same gear in all sittings.** Same premium state in all sittings; note it at the start of each sitting.
- **No drop or gold event:** check the game's event notices before each sitting. If such an event is active, do not start the sitting (decided before the first kill of the sitting, never afterwards).
- **Inventory:** at least 20 free slots at the start. Selling or storing items between sittings is fine.
- Dorion 1, the Manki area.

### 7.2 Steps

| Marker | Do on screen | Note | Time |
|---|---|---|---|
| `#c<n>` | Start of sitting n (`#c1`, `#c2`, …). | Kill count so far; premium state; free slots | — |
| (kills) | Kill a Manki (with R). Open its box. Take **everything**: "take all" if the window has it, else item by item, then the gold. Never leave anything in a box. Kill nothing but Manki; if something else attacks, walk away rather than kill it. | Keep a running tally of kills | about 15 s per kill |
| `#k<total>` | Every 50 kills, type the running total (`#k50`, `#k100`, …). | — | — |
| (incomplete) | If a box cannot be fully looted (inventory full, box gone, an error), note the kill number and "incomplete". | — | — |
| `#c<n>e` | End of sitting n. Stop when free slots drop below 5, or after about 45 min. | Kill count | — |

Session C ends at **300 complete kills** (§8.7). Each sitting is walked the same day (Task 12).

## 8. Pre-registered statistics (R-TEST-5; Q6, Q7)

### 8.1 Fixed numbers

| Name | Value | What it counts | Session, step |
|---|---|---|---|
| **N1** | **100** | landed, non-lethal basic-attack (R) hits of Priest L57 on M1 | A `#a2`, `#a3` (R hits after the opener) |
| **N2** | **30** | landed, non-lethal S1 hits of Priest L57 on M1 | A `#a3` |
| **N3** | **60** | landed hits of M1 on Priest L57 | A `#a4` |
| **K1** | **20** | M1 kills by Priest L57 with XP gain ON and one attacker profile | A `#a2`, `#a3`, `#a5` |
| **R1** | **10** | sitting regeneration ticks that do not reach the maximum, counted separately for HP and for MP | A `#a7` |
| **K2** | **300** | complete M2 kills (§8.7), split into kills 1–150 (fit half) and 151–300 (held-out half) | C |
| α | **0.01** | every statistical test below | — |
| Seed E | **20261211** | our server's drop roll when it computes the expected counts of §8.7 | Task 34 |
| Seed B | **20261212** | the bootstrap of §8.7 | Task 34 |
| S | **1,000,000** | simulated M2 kills for the expected counts | Task 34 |
| B | **10,000** | bootstrap replicates | Task 34 |

**Samples from the existing captures:** none of the 12 kills counts toward N1, N2, N3, K1 or K2 (offline §1.4, §1.5): they are lethal (censored) and carry no experience. They enter only the lower-bound check P-LB (§8.9). **Samples from the new sessions:** everything else. Kills of M2 in sessions A and B do not count toward K2.

### 8.2 Common rules

- **Group.** A damage sample belongs to the group (attacker profile, attack kind, target type). The attacker profile is the last 0x13/0x02 the attacker received (attack, defence, stats, level) plus its worn items and active buffs. A level-up, a gear change or a buff starts a new group. **The tested group is the first group that reaches its N.** Samples of other groups are reported but not tested.
- **Landed, non-lethal.** A hit counts toward N1, N2 or N3 only if it did damage and did not kill. A lethal hit gives a lower bound only (P-LB). A miss counts toward nothing; the miss rate is reported and registered, not parity-tested.
- **Hit value.** The damage of a hit is the target's HP loss that the wire attributes to that hit: the 0x15/0x02 `attached_value`, or the difference of two consecutive HP records of the target, whichever session A shows. If neither carries per-hit values, the step is reported as not settled and the screen recording is the fallback source.
- **Order and top-ups.** Samples are taken in time order. The first N1 (N2, N3, K1, R1) samples of the tested group are the test sample; later samples are used only for the range checks (more samples only make a range check stricter). If a session ends below N, a later sitting with the same profile tops it up; nothing is ever dropped except by the rules written here.
- **Expected counts at least 5.** Bins or cells whose expected count is below 5 are merged, using the expected counts only, never the observed ones.
- **Multiple tests.** Four statistical tests run at α = 0.01 each (P-DMG, P-HIT, P-DROP, P-GOLD). The chance that at least one fails by chance alone is at most about 4 %. A failure is investigated and fixed in the formula or the data (R-TEST-4).
- **Note (2026-12-15, ruling on Task 34; recorded before any further sample).** For P-DMG the tested group is the **unbuffed** one: the level-82 priest at attack 1332, no buff, `Earthshaker (+7)`, on Mountain Harpie without `Torture` (the group of Task 35's fit, K161). On 2026-12-12 the first `Superior Impact` group to reach N2 was the priest under `Strength of the Beast` and `Aarvad's Myth` (displayed attack 2176); how that buff enters the damage is open (`official-session-mining.md` §5: the effective attack 2111 … 2148 is not the displayed one), so that group cannot share θ with an R group of the port. Task 12a and any top-up of session A are recorded without buffs. No number of §8 changes. Confirmed by **K169 (2)**, which adds the drop sample and every top-up to the samples recorded without buffs.

### 8.3 P-DMG — damage dealt by Priest L57 to M1 (Q6)

- **Input:** the N1 R hits and the N2 S1 hits of the tested group; attacker values from 0x13/0x02; weapon and skill rows from the client tables.
- **Fitted parameter (p = 1):** M1's defence term θ (not on the wire; offline §3). Θ is the set of θ values for which **every** recorded landed non-lethal hit of the group (R and S1, all of them, not only the first N) lies inside our computed [minimum, maximum] for its attack kind, and every lethal hit's lower bound is at most our maximum. The approved value (Task 35) is the middle element of Θ (the lower middle one when Θ has an even count).
- **Check 1, deterministic part, exact:**
  - our attack and defence of Priest L57 equal the 0x13/0x02 values at every profile seen;
  - S1's MP cost equals the MP drop of the cast (0x08/0x01);
  - the target's HP after each hit equals its HP before the hit minus the hit value;
  - if our model has no random term for an attack kind, every hit of that kind equals our value exactly.
- **Check 2, every hit in our range:** Θ is not empty. Because R and S1 share θ, this also decides which skill column applies (`hit` 290 or `sHitForPriests` 300 for `Superior Impact`).
- **Check 3, distribution:** Pearson chi-square on the first N1 R hits plus the first N2 S1 hits (n = 130).
  - **Bins:** for each attack kind, our model's damage distribution at θ is cut into k = 13 runs of consecutive damage values whose model probabilities are as equal as possible. A hit falls in bin j of its own kind. The expected count of bin j is the sum, over the 130 hits, of the model probability of bin j for that hit's kind.
  - **Degrees of freedom:** k − 1 − p = 11 (fewer if bins are merged). Critical value at α = 0.01 and 11 degrees of freedom: 24.725.
  - If our model has no random term, check 3 is replaced by check 1's exact equality.
- **Pass:** checks 1 and 2 hold and the chi-square p-value is at least 0.01.
- **Correction (K161, 2026-12-15).** With the ported bodies (K141) a weapon with an elemental amount adds a term that depends on the target's resistance of that element (`GetMagicDamage`, `fsd` §4.3), so for the tested group (the level-82 priest's mace, `PoisonDamage` 70) θ is two parameters: the monster's defence and its poison resistance. Θ is the set of such pairs; "the middle element of Θ" is read as the middle defence among the defences that admit at least one resistance, then the middle resistance among those that fit at that defence (in both steps the lower one of an even count). Check 3 counts **p = 2**: k − 1 − 2 = **10** degrees of freedom, critical value **23.209** at α = 0.01 (instead of 11 and 24.725); α stays the 0.01 of §8.1 (the value at α = 0.05, 18.307, is not used). Every other number of this section is unchanged. First application: Mountain Harpie, defence 335 … 352 → 343, poison resistance 198 … 269 at 343 → 233 (Task 35, content 0035). Θ was scanned in full by the approval's analytic mirror of the ported bodies (defences 0 … 1499 × poison resistances −249 … 1499: 819 pairs inside 335 … 352 × 174 … 325) and confirmed by the port's sweep of 330 … 357 × 160 … 340 (`ro-game::npc_spawn_real`; `npc_stat.md` §7).

### 8.4 P-HIT — damage taken by Priest L57 from M1 (Q6)

As P-DMG, with:
- **input:** the N3 = 60 M1 hits on Priest L57;
- **fitted parameter (p = 1):** M1's attack term;
- **deterministic checks:** Priest L57's defence equals 0x13/0x02, and the HP bookkeeping holds;
- **distribution:** k = 6 bins, degrees of freedom 6 − 1 − 1 = 4, critical value 13.277 at α = 0.01.

### 8.5 P-EXP — experience (exact)

- **Input:** the first K1 = 20 M1 kills with XP gain ON in the tested group (or the XP monster's, §4.1).
- **Fitted parameter:** M1's experience value (not on the wire), taken from kill 1 only.
- **Pass:** kills 2–20 each give exactly our computed experience; the chat line on screen matches the wire value where both exist.
- **Death (Q8), one sample:** our experience loss for the `#a11` death equals the recorded loss exactly.

### 8.6 P-REG — sitting regeneration (exact)

- **Input:** the first R1 = 10 sitting ticks of `#a7` that do not reach the maximum, for HP and for MP separately; the standing ticks after the stand-up.
- **Pass:**
  - every counted sitting tick equals our per-tick value exactly;
  - after the stand-up, MP ticks equal the standing term again and HP does not regenerate (re-check of the register rows, §9).
- The tick interval is a fitted constant (registered), not a parity test.
- `#b11` (level 82) is a second level for the formula fit, not a parity sample.

### 8.7 P-DROP — drop chances (Q7)

- **Complete kill:** an M2 kill by the session C character whose box was fully looted, or which dropped no box. Kills marked "incomplete" do not count; the user goes on until 300 complete kills.
- **Kill order:** the order of the kills' 0x15/0x02 records (HP 0, name Manki, npc 52009), sitting after sitting.
- **Halves:** kills 1–150 are the fit half; Task 36 uses only these. Kills 151–300 are the held-out half; Task 34 uses them, and Task 36 never does.
- **Cells:**
  - one cell per item number received, the upgrade grade included (+1 and +2 are different numbers), counting occurrences per kill (a stack counts once);
  - one cell "gold received";
  - one cell "nothing received" (no box, or an empty box).
- **Expected counts E:** our server's drop roll (production code, with the chances approved in Task 36) is run with seed E for S = 1,000,000 kills; E of a cell = 150 × its occurrences ÷ S. Cells with E < 5 are pooled into one "rare" cell.
- **Statistic:** X² = Σ (O − E)² / E over the cells, where O are the counts of the held-out half.
- **p-value by simulation:** a box can hold several items, so the cells are not one multinomial, and the chances are fitted from the first half. The reference distribution therefore comes from our own server, not from the chi-square table. With seed B, each of the B = 10,000 replicates:
  - draws a 150-kill fit half and a 150-kill test half from our server;
  - refits the chances from the replicate's fit half with Task 36's mapping (count ÷ 150, then Task 36's rounding to the rate scale);
  - recomputes E and X² for the replicate's test half.

  p = (1 + number of replicates with X² ≥ the observed X²) ÷ (B + 1).
- **Pass:** p ≥ 0.01.
- **Stack amounts** of stackable items are reported and modelled, not tested here.
- **Amendment (K167, 2026-12-15; recorded before the drop sample exists, R-TEST-5).** The expected counts E are computed **exactly from the generator's structure** with the approved chances, not by simulating S = 1,000,000 kills: the slots roll independently (a slot fires with the share of the roll's outcomes at most its chance), a group slot holds one lottery (a member with its share of the 10,000 cells), at most 12 entries per kill. Each of the B = 10,000 replicates draws only its 150 + 150 kills from our server, refits the chances from its fit half and recomputes E the same exact way. Task 36's mapping rounds `count / 150 × 10000` to the **nearest integer, half up**; an item never received keeps chance **0**. Seed E and S are no longer used; seed B, B, α, the cells, the pooling and the p-value are unchanged. **Group slots (K169 (1)):** a group slot's chance maps the group's received members together (`count / 150 × 10000`, `count` the fit-half kills that received any member), and each member's lottery cells are its share of the group's drops × 10000, both half up; Task 36's approval table uses the same mapping. Seed B drives the named generator SplitMix64 (Task 34, review m-5; **approved by the user as the seed generator of the pre-registered parity tests, K171 (4)**, recorded before the drop sample exists), which seeds every replicate's monster and looter streams.

### 8.8 P-GOLD — gold amount per kill

- **Input:** the gold amount of every complete K2 kill that dropped gold (n_gold).
- **Treatment:** as P-DMG, not as P-DROP. A gold amount is a value with a spread, like a hit; the halves of Q7 apply to chances.
- **Fitted parameters (p):** those of Task 36's gold rule, expected 1 or 2. The set of parameter values for which every amount lies inside our range must not be empty (check 2).
- **Distribution:** chi-square with k = min(20, ⌊n_gold / 10⌋) equal-probability bins and k − 1 − p degrees of freedom.
- **Pass:** check 2 holds and p ≥ 0.01. Whether gold drops at all is the "gold received" cell of P-DROP.
- **Note (K169 (3), 2026-12-15; recorded before the drop sample exists).** `money` is fitted as this section says, as P-DMG: the middle element of the values for which every amount of the K2 kills lies inside our range (the lower one of an even count). The plan's "fitted from the first half" for Task 36 is void for `money`; the halves apply to the chances of §8.7 only. No number of §8 changes.

### 8.9 P-LB — lower bounds from lethal hits

Every lethal hit gives a lower bound: from the existing captures (offline §1.4: Priest L57 R on Chicken ≥ 20, 10 samples; Priest L82 R on Chicken ≥ 20, 1; Priest L82 `Superior Impact` on Manki ≥ 210, 1) and from sessions A and C. **Pass:** our computed maximum for the hit's group, with the approved `npc_stat` row of the target (Task 35), is at least the bound, for every lethal hit.

### 8.10 Why these numbers

- **N1 = 100, N2 = 30 (n = 130, 13 bins of about 10 expected hits).** R hits are cheap: about 8 Beasts in `#a2` plus the R hits after the 30 openers of `#a3` give well over 100. A simulation done for this document (4,000 runs; the tool is not committed) gives these chances of detecting a wrong spread shape:
  - a triangular spread where ours is uniform: about 0.99 at n = 130 (about 0.83 at the plan's default of 50 hits);
  - a spread 17 % narrower than ours with the same centre: about 1.0 at n = 130.

  N2 is bounded by MP (30 × 280 = 8,400 MP for `Superior Impact`). The skill's main test is check 2, which pins its range to the R range through the shared θ.
- **N3 = 60 (6 bins of 10).** Each hit taken costs HP on a character with 766 maximum HP, so N3 stays small. It detects the triangular-versus-uniform difference with a chance of about 0.9.
- **K1 = 20.** Experience is deterministic, so one kill fits and 19 are checked. A random part or a bonus that appears in at least 15 % of kills shows up with a chance of 1 − 0.85¹⁹ ≈ 0.95.
- **R1 = 10 per resource.** The values are deterministic. A rule that differs on at least a quarter of the ticks (for example alternating HP and MP ticks) shows with a chance of 1 − 0.75¹⁰ ≈ 0.94. 90 s of sitting gives about 18 ticks, enough even when some reach the maximum.
- **K2 = 300 (Q3).** An item with a true 10 % chance appears about 15 times per half; its fitted chance then has a standard error of about 2.4 percentage points (√(0.1 × 0.9 / 150)). Items below about 3.3 % have E < 5 in 150 kills and are pooled. Rarer items keep `guessed` chances in the register.
- **α = 0.01** is K132 Q6/Q7's threshold. Ten expected samples per bin keep the chi-square approximation sound (at least 5 per bin).

### 8.11 Minimum compared samples (vacuum guard for Task 34)

`parity_compares_at_least_the_registered_samples` fails if fewer than N1 = 100 R and N2 = 30 S1 hits (P-DMG), N3 = 60 (P-HIT), K1 = 20 kills (P-EXP), R1 = 10 HP and 10 MP ticks (P-REG), 150 held-out kills (P-DROP) or the 12 existing lower bounds (P-LB) are compared. The correction of §8.3 (K161: two fitted parameters for P-DMG) changes none of these minimums.

## 9. What each step settles

"Register" means a row of `docs/phase-3/guessed-values.md` (P3) or `docs/phase-2/guessed-values.md` (P2); "R3-xx" a point of `docs/phase-3/blockers.md`; "G-…" a carried gap of the plan.

| Step | K33 item | Register rows | R3 points and gaps | Used by tasks |
|---|---|---|---|---|
| `#a1` | attacker profile of every group | P3 "Unarmed attack: `Damage` 1" (input only) | R3-09 `Server_SetDisableXPGain` (screen value vs the login RPC) | 24, 27, 34 |
| `#a2` | damage dealt (R); M1 stats (level, HP, defence) | P3 "s2c 0x15/0x02 for a non-lethal hit"; P3 "Weapon wear −1 per landed R hit" (re-check, misses) | R3-06 (attack carrier: c2s 0x06 target select, 0x18/0x01, 0x06 `is_random`), R3-05 (monster spawn, HP and death on TCP and UDP, the `BP_NPC_Base_C` close after a kill, R3-08), G-P3-06, G-P3-08, G-P3-09, G-P3-11, G-P3-21 | 20, 24, 34, 35 |
| `#a3` | damage dealt (skill); skill wear | P3 "Weapon wear … skills follow the same −1" (K12 showed −3) | R3-06 (c2s 0x19 cast mode 1 targeted, the T4 catalog gap; 0x19, 0x20, 0x14), G-P3-07 (damage formula, `hit` vs `sHitForPriests`, the description's percent) | 16, 24, 25, 34 |
| `#a5` | experience | — (new rows by Task 27) | R3-09 (`ChangeExpClinet` / `UpdateExpClinet`, the integer experience, level difference), D-4 kill credit | 27, 34, 35 |
| `#a4` | damage taken; M1 attack and interval; heal value; armour wear when hit | P3 "Weapon wear … armour wear" | R3-05 (monster attack on the wire: 0x26 montage, `NPC_C` multicasts), R3-10 (HP to the owner), G-P3-07 (heal, Type 3) | 21, 22, 24, 25, 34, 35 |
| `#a7` | regeneration (sitting) | P3 "MP regeneration while standing" (re-check), P3 "No HP regeneration while standing" (re-check), P3 "Regeneration tick interval 5 s" (more ticks) | R3-10 (sit carrier: c2s 0x11 or `NativeSitSate`, what observers get) | 29, 34, 37 |
| `#a9` | channel change in combat | P2 "Channel change refusals … no combat check until Phase 3" | K121 U-8; `official-session.md` S2 (the channel-2 0x35 card that EAC cut off) | 26 |
| `#a10` | spawn protection vs attack | — | G-P3-13, K111, R3-08 (does an attack end the blink) | 24, 26 |
| `#a6` | 0x38 reasons 1, 2, 3 | P2 "Town return checks Phase 2 leaves out … reasons 2 and 3"; P2 "town return re-use window" (what else starts it) | K126; R3-08 (what tells reasons 2 and 3 apart; `Client_TeleportBlockStatusRep`) | 26 |
| `#a8` | buff speed effect; heal | P3 "A buff ends 0.05–0.63 s after its `Duration`" (more samples) | G-P3-12, G-P3-14 (speed from MAGIC_TYPE4 `Speed` 150), K96, R3-07 (speed combine) | 28 |
| `#a12` | second target profile | — | G-P3-08 (defence term separated from the attacker's terms) | 24, 35 |
| `#a11` | death and revive; experience loss | — | R3-08 (`DeathNotify`, `ClinetDeatNotice`, `RespawnClient`, revive requests, `TownForce` = P2 blockers R-12, 0x84 `actor_res_hp_type_update`) | 26, 27, 34 |
| `#b1` | — | — | R3-03 (`ChangeGoldClinetSend` fields) | 23 |
| `#b2` | shop prices (deducted) | — | R3-03 (`BuyingPacket`, `BuyingError`), G-P4-03, G-P4-13, `npc_shop_item.md` Q1 | 23, 37 |
| `#b4` | item stat effects | P3 "Unarmed attack: `Damage` 1" (second data point at level 82) | R3-02 (0x29 results, 0x13/0x02 deltas), G-P4-16 (mace kind 181 coefficient), the max MP formula (offline §7.1), R3-01 (0x12 weight) | 22 |
| `#b7` | durability; repair cost | P3 "Weapon wear … armour wear" | R3-02 (0x34, `EquipItemRepair` / `InventoryRepair` cost inputs), G-P4-03 | 22 |
| `#b6` | consumable use | — | R3-01 (use from the bag and the skill bar) | 19 |
| `#b3` | sell price | — | R3-03 (`SellingPacket`, `SellingError`), `npc_shop_item.md` §2d (`BuyPrice` / 5 and premium) | 23 |
| `#b5` | inventory actions | — | R3-01 (0x30 records, `UpdateInventory`, `MoveItemFailed`, sort, destroy), G-P4-07 | 19 |
| `#b8` | shop distance | — | R3-03 (`NpcMesafeError`, which distance) | 23 |
| `#b9` | loot sequence, box life | — | R3-04 (loot box actor, `TryToLootBox`, `OpenLootContainer`, `ClientReceiveLoot`, gold carrier), G-P3-19 | 30 |
| `#b10` | weight limit | — | R3-01 (0x12, `InventoryFullError`) | 19 |
| `#b11` | sitting at a second level | — | R3-10 | 29 |
| `#b12` | town re-use window after a gate | P2 "town return re-use window" | K126 | 26 |
| C | drop chances, gold drops, box rate | — (new rows by Task 36) | G-P4-01, G-P4-05, R3-04 | 30, 34, 36 |

## 10. Not covered by the Priest: stays `guessed`

Only Priest-line characters are observed (Q4). These terms get a register line each (Tasks 24–31, 41), with the observation that would settle them later:

| Term | Would be settled by |
|---|---|
| Attack coefficients of weapon kinds other than club (42) and mace (181, `#b4`): swords, axes, spears, bows, daggers, staves | `#b4` with a warrior, rogue or mage |
| The `sHitFor<Class>` / `sAddFor<Class>` columns of the other classes | a skill hit by a character of that class |
| Other classes' skills (all magic types) and their regeneration terms (standing MP, sitting HP and MP) | sessions A `#a3` and `#a7` with that class |
| Class reduction (`CLASS_REDUCE`) and loyalty in PvP | a PvP session with two characters |
| Party experience split; kill credit with several attackers (D-4) | a party session |
| The experience level-difference rule beyond the observed gaps (57 vs 38, 57 vs M3, 82 vs 10) | kills at other gaps |
| Drop dependence on the killer's level, premium drop bonus, party | drop samples under those conditions |
| Monster stats other than M1, M2, M3 (Q5 level rule) | the same steps on each monster |
| Death experience loss at other levels; PvP death | a death at another level |
| Combo skills (`ComboCount` > 1), critical-hit rules beyond what the M1 spread shows | a combo skill and a larger sample |

## 11. Changes to the plan's capture plan, with reasons

| Plan text | Here | Reason |
|---|---|---|
| N1 = 50, N2 = 30, N3 = 50, K1 = 20, K2 = 300 | N1 = 100, N2 = 30, N3 = 60, K1 = 20, K2 = 300, plus R1 = 10 | R hits are cheap and raise the power (§8.10); N3 = 60 gives six bins of 10; R1 makes the regeneration sample explicit |
| Task 4's samples count toward N1, N2, K1 when they match | they count toward none | all 12 are censored and carry no experience (offline §1.4, §1.5) |
| `#a1` stands 30 s; `#a7` stands 60 s, then sits | no standing; sit 90 s and stand 20 s | MP standing and "no HP standing" are settled (offline §7.3) |
| `#a2` N1 R hits, then `#a3` N2 casts as separate fights | `#a3` opens each fresh Beast with S1 and finishes with R | the opener is never lethal (§4.4), so every cast is an uncensored sample, and the R finish adds R samples |
| `#a5` K1 kills in a row | the kills of `#a2`/`#a3` count; `#a5` only tops up | same monster, same profile, XP ON |
| `#a6` (a), (b), (c) | adds (d) "HP below a third" and 3 tries each of (a) and (b) | K126 reason 1 is "HP too low"; one try per case cannot show consistency |
| `#a11` before `#a12` | `#a12` before `#a11`; the steps run in the order of §5.2 | the death ends in town; `#a6c` ends in town too, and the channel change carries the EAC risk |
| `#b3` sell before `#b4` equip | sell after `#b4` and `#b7` | the bought items are worn first; selling after repair keeps durability out of the sell price |
| `#b7` fights M1 | fights Manki next to the Dorion shops | session B stays in Dorion with Priest L82; wear is per hit |
| `#b9` kills M1 | kills Manki (M2) | it rehearses session C's looting on the same monster |
| — | `#b11`, `#b12` optional | a second level for sitting; the re-use window after a gate (P2 register) |
| Plan files `observation-plan.md` and `parity.md` | this one document | the controller may split it at approval; Task 34 records results against §8 |

## Addendum 2026-12-12 (K141)

K141 (2026-12-12): every combat formula whose body the client holds is copied one to one. Three port specifications were read from the client's own code: `formulas-attack-defence.md` (`fad`), `formulas-skill-damage.md` (`fsd`) and `formulas-progression-loot.md` (`fpl`). This changes what the sessions are for, not how they are judged: **no number of §8 changes** (K134, R-TEST-5). N1, N2, N3, K1, R1, K2, α, the seeds E and B, S, B, the bins, the degrees of freedom and the thresholds stay as approved. This addendum says who the tested character is (A-1), which quantities the sessions now only confirm (A-2) and which they alone deliver (A-3), what the session of 2026-12-12 delivered (A-4), what makes a valid drop monster (A-5), and how each §8 test reads after K141 (A-6). It adds no statistical test: a quantity without a body that §8 does not test becomes an `observed` value with its register line, not a parity test.

### A-1 The tested character

The character and monster choices of §3 and §4 are suggestions (K134); the analysis identifies level, monsters and skills from the recordings. Sessions A and B were recorded on 2026-12-12 in one sitting with the **level-82 Priest** (class 112). Where §5 and §8 write "Priest L57", the tested group is the recorded character's: the first group that reaches its N (§8.2). The level-82 Priest kills a Beast (level 38, 2226 HP) in about 3–4 R hits (§4.1, estimate), so the 8 Beasts of `#a2` give far fewer than N1 = 100 landed non-lethal R hits; a top-up sitting with the same character and gear (§8.2) is likely, and the mining decides. Whether a Beast gives the level-82 Priest experience depends on the Beast's `maximum_experience_drop_level` (`fpl` §1.2); the XP check of §4.1 applies unchanged.

### A-2 What the sessions now only confirm (a client body exists)

For these the session is a confirmation, not a source: our port is run on the recorded inputs, and a mismatch is a finding, never a refit (R-TEST-4).

| Quantity | Body | What the session shows | §8 |
|---|---|---|---|
| Attack and defence of the character | `fad` §1 (`0x1457C1070`) | the 0x13/0x02 of every profile | P-DMG check 1 |
| Maximum HP and MP | `blockers.md` step 1 group 2 (`0x1457BE520`, `0x1457BE870`) | the 0x13/0x02 of every profile | P-DMG check 1 |
| Damage of an R hit given the target's defence (the spread 0.85 … 0.91 × `hitB`, the weapon's elemental add-on, the weapon-kind mitigation) | `fad` §2, §3; `fsd` §4 (`0x1457A79E0`) | every landed R hit inside our range; the distribution | P-DMG checks 2, 3 |
| Damage of a type-1 skill (`Superior Impact` against a monster takes the `hit` column) | `fsd` §6.2 | the N2 hits | P-DMG checks 2, 3 |
| Hit roll and its bands | `fad` §4 | the miss rate | reported (§8.2) |
| Swing interval (1.49 s for the captured clubs) | `fad` §6 | the spacing of the c2s 0x06 | reported |
| Durability wear (`trunc(sqrt(dmg × 0.05))` after the clamp to the target's HP) | `fsd` §8 | the wear of each HP change | reported |
| Regeneration amounts, standing and sitting | `fpl` §4 (`0x145794D80`) | every tick | P-REG |
| Sell, buy and repair prices | `fpl` §6 | every gold change of session B | reported |
| Gold of a kill (mode 3: `money × RandRange(70, 100) / 100`, `+ RandRange(1, 9)` above 10, cap 32,500, no gold more than 30 levels above the monster) | `fpl` §5.3 (`0x1457921B0`) | every gold amount | P-GOLD |
| Drop mechanics (one roll per slot on 1..10000, the 10,000-cell group lottery, the caps, at most 12 entries) | `fpl` §5.3 | the per-kill contents | P-DROP |
| Free stat and skill points, the experience records | `fpl` §3, §1.4 | a level-up, if one is recorded | reported |
| Compiled tunables (the spread factor 0.2, the gold mode 3, …) | `fad` §0.4, `fsd` §11, `fpl` §0.4 | confirmed when P-DMG and P-GOLD pass | — |

### A-3 What only the sessions deliver (no client body)

| Quantity | Step that settles it |
|---|---|
| Type-3 direct damage | `Holy Shock II` ×10 and `Holy Shock III` ×5 on a target that survives |
| Heal and heal over time (amount, step, amount per tick) | each heal and heal-over-time ×3 below full HP |
| Type-4 buff amounts and which client field a column changes | every buff once (0x23 and the 0x13/0x02 before and after); hits with and without the attack buff and the defence break |
| Rider rolls (slow, stun) | not observable with the Priest; stays `guessed (HDKO)` |
| Type 5 (cure, resurrection) | a cure of the Priest's own debuff (kind 7), the self-revive scroll after a death (kind 4); kind 3 needs a second character |
| A monster's hit on a player, the monster's attack term | `#a4`, N3 (P-HIT) |
| A monster's defence θ and its other values | P-DMG; Task 35 |
| Experience of a kill (and its float → integer step) | K1 kills (P-EXP); the shares between several damagers need two characters (K140 U-2) |
| Death experience loss | the death step: 4.00 % of the level's `maximum_experience` (K142); a premium's reduction needs a death with a premium; other levels and a death by a player are not recorded |
| Regeneration tick interval | the 90 s of sitting (a fitted constant, §8.6) |
| Box life rule, the owner's right, a box for an empty list | one box left untouched; the right needs two characters (K140 U-2) |
| Drop chances and group weights | session C (K2); no capture holds them, because the drop-info RPC is sent only by the GM panel (`blockers.md` R3-04) |
| The monster's `money` | P-GOLD's one parameter |
| Unit of `CastTime` | the cast-bar casts |
| Never-captured records (a non-lethal 0x15/0x02, a monster's swing, the projectile leg) | `#a2`, `#a4`; other players' archer casts |

### A-4 What the session of 2026-12-12 delivered

From `docs/phase-3/official-sessions.md` (the user's report; the counts are the findings of Tasks 10b and 11b, not claimed here):

- **Recorded:** sessions A and B in one sitting of about 40 minutes with the level-82 Priest; one capture with three zone-TCP streams (the first holds the login burst with the 0x03/0x01 self record and the 0x13/0x02 stats), the UDP traffic and the marker log. The local proxy stopped after about 38 minutes; the zone capture is complete, the social records end there (§8 needs none of them).
- **Done:** 8 Beasts with R only; about 70 Beast hits taken; `Holy Shock II` ×10 and `Holy Shock III` ×5 on surviving targets; heals and heals over time ×3 below full HP; every Priest buff once; 90 s sitting; the town-return refusals; the channel change in combat; the death step (221,315,968 experience lost = 4.00 % of 5,532,899,200, K142); session B's shop purchases and sales, equip and unequip with the character window read, durability and repair, consumables, inventory operations and the shop distance; loot from 10–20 box-dropping monsters, because the low-level Beasts gave this character no box, with one box left untouched. Also recorded: other players' skill casts (archers among them), hits with and without the attack buff, and the defence break on and off.
- **Not delivered or still to check:** the §8.1 counts (N1 is likely short, A-1; K1 depends on whether the kills granted experience); a level-up (the level-up records and whether HP and MP are refilled stay open, `fpl` O3); the drop sample (session C, A-5); a death with a premium; a type-5 cast; a second character (K140 U-2); drop chances (the drop-info RPC is expected to be absent, `blockers.md` R3-04: the mining counts it).

### A-5 A valid drop monster (M2 of session C)

§4.2 and §7 suggest Manki (level 10). **With the level-82 Priest it cannot work:** the client's generator gives no gold entry to a looter more than 30 levels above the monster (`looter level ≤ monster level + 30`, `fpl` §5.3), so P-GOLD would have no sample and P-DROP's "gold received" cell would always be empty; on 2026-12-12 the low-level Beasts gave that character no box at all. The +30 gate of the body is a gold gate: the item slots have no level gate of their own (only a group member's level range), so a low monster can still give an item without gold, and such a monster still fails condition 3 below.

A valid M2:

1. its level is at least the character's level − 30 (52 or higher for the level-82 Priest; 27 or higher for the level-57 Priest, for whom the Beast, level 38, qualifies);
2. its family is not 180, 181 or 252 (these never drop a box, `fpl` §5.1);
3. its first kills show a box with a gold entry: its `money` is above 0, its box mode is not "no drops" and its `maximum_gold_drop_level` does not exclude the character; none of these is in the client, so the first kills check them;
4. it dies fast enough for 300 kills in 2–3 sittings and respawns close by (many spawner slots, a short `RegTime`);
5. the same monster and the same character for all 300 kills.

The box-dropping monsters of 2026-12-12 are the first candidates (Task 11b names them, with their levels and gold). The user chooses (K134). Where §8.7 writes "name Manki, npc 52009" it means the chosen M2. If Task 11b finds no untouched box, one box of M2 is left until it disappears.

Two preconditions join those of §7.1 for every sitting of session C (written here; §7.1's text stays), because the body shows how they change a chance; they change no number of §8: **no premium** in any sitting (a premium adds its `DropPercent` to every slot chance, `fpl` §5.3; the account had none on 2026-12-12, K142), and **no gear with a drop-rate bonus** (it adds to every chance; §7.1 already asks for the same gear in all sittings).

### A-6 How each §8 test reads after K141

- **P-DMG (§8.3):** the model is the port of `GetDamage` with the recalc; the one fitted parameter stays θ (p = 1; corrected by K161: θ is the pair of defence and poison resistance, p = 2, §8.3). Check 2's column question is answered by the body (`hit`, 290 for `Superior Impact`, against a monster), and the test confirms it. A pass of check 3 also confirms the compiled spread factor 0.2 and the reading that the weapon's elemental amounts are its item bytes (`fsd` O-1).
- **P-HIT (§8.4):** unchanged; a monster's hit on a player has no body.
- **P-EXP (§8.5):** kill 1 fits M1's experience, kills 2–20 are exact. The death check passes by construction, because K142's base rate was read from that death; Task 34 reports it as not independent evidence.
- **P-REG (§8.6):** every counted tick must equal the port exactly; nothing is fitted but the interval, which is not a parity test.
- **P-DROP (§8.7):** the rate scale of the mapping is the body's 1..10000 (verified); the weights of a group are cells of 10,000.
- **P-GOLD (§8.8):** the gold rule is the body's mode 3; the one fitted parameter is the monster's `money` (p = 1, inside "expected 1 or 2").
- **P-LB (§8.9):** unchanged.
