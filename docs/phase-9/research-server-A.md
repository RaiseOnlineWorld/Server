# Server research, group A: open Phase 9 rows of phases 1-4 that wait for a recording or a measurement

Date: 2026-12-25. Client: 17.0.0 (build snapshot `data/builds/2026-12-17`). Rows: `.superpowers/sdd/plans/SERVER-RESEARCH-A.md` (33 rows).

Order of work (user, 2026-12-25): the graph and our own data first (client texts in the build snapshot, DataTables), then RE (only written down for the RE peer, never done here), then public web sources, and last a question for the user. Nothing here comes from `docs/research/local` or `docs/research/riserehberi`. Web pages were read on 2026-12-25; the official site and forum were read with `curl --resolve` against a public DNS answer (`*.riseonlineworld.com` resolves to our own server on this machine).

## Confidence marks

| Mark | Meaning |
|---|---|
| **client text** | a description or note shipped in the client data states the value |
| **client data** | a column of the client data states it (no description needed) |
| **official** | a patch note, an announcement or a guide thread written by the publisher's staff |
| **online-guessed** | a player's report or a fan page; stays `guessed` (R-PROTO-10) |
| **still open** | none of the sources settles it |

## Summary

| Row | Answer in short | Confidence | Next step |
|---|---|---|---|
| P9-134 | No research answer; new fact: patch **17.0.1** was published on 2026-12-23 and changes the client (new fishing window) | still open; 17.0.1 official | user question 1 |
| P9-136 | – | still open | recording (step 21) |
| P9-138 | – | still open | RE peer R1, recording |
| P9-139 | Timed runes are the 13.0.0 "Arcstones": random 30/60/90 days from the moment of application; at the end the effect stops | official (duration), online-guessed (end) | RE peer R2 for the record |
| P9-148 | – | still open | RE peer R3, recording |
| P9-150 | – | still open | RE peer R4, recording |
| P9-151 | Players report that a character that logs out dead comes back dead where it fell (2022) | online-guessed | keep `death::dead_entry`; recording confirms |
| P9-161 | – | still open | recording |
| P9-168 | – | still open | RE peer (already queued as P9-168) |
| P9-172 | Durations and the boss rule are client text: skill Sleep / Lullaby 20 s, the potions 60 s, "Doesn't work on bosses" | client text (durations); record still open | RE peer R5 |
| P9-173 | What the actors do is client text (e.g. Shocking Footsteps: 3 s stun); the record is not | client text (effect); record still open | RE peer R6 |
| P9-174 | The sigil spawns "a random boss" (PN 10.0.6); kings get 10 every 15 days and must use them as events (PN 12.0.0); no list anywhere. `Mark the Weakling` is described in full by its client text | official (what it is), client text (Mark the Weakling); pool still open | user question 2 |
| P9-176 | – | still open | recording |
| P9-179 | Every emote the shop sells lasts 30 days; no source for one without an end | official (shop); rest still open | RE peer R7; keep the current choice |
| P9-183 | The official guide repeats the limits we use (18 h, 6 h, 10 h drop limit, 45 m, premium but not Elite); a running helper's records stay uncaptured | official (rules); records still open | recording |
| P9-184 | Both texts are official: the guide (written by a Game Master) lists "Auto Attack Disabled" (channel) and "Auto Attack Wait Minutes" (no time) as the errors a player sees | official | mark the texts official; the wire carrying them stays as built |
| P9-186 | – | still open | RE peer R8, recording |
| P9-258 | – | still open | recording (step 18) |
| P9-259 | – | still open | recording |
| P9-260 | – | still open | recording |
| P9-261 | The 17.0.0 data does **not** correct the copied rows: the holes are the same as in 2026-12-04; the dragon texts say "Stuns the target" without a time | client data, client text | keep K241 (4), K242 (3), K244 (1) as `guessed` |
| P9-262 | Nothing new beyond `docs/research/web/2026-12-22-chest-chances.md` | still open | recording (steps 6, 20) |
| P9-263 | Data and text agree with K258 (2): the pin row only sets the speed to 1 %; text "pin the enemy to the ground", "Doesn't work on monsters" | client data, client text (movement); casting still open | RE peer R9 |
| P9-269 | No public source for the 60 s or for the split | still open | recording (step 8) |
| P9-297 | Official class guides call the first weapons "quest weapons"; no list of the creation gift | still open | recording |
| P9-121 | – | still open | recording (step 18) |
| P9-122 | as P9-262 | still open | recording |
| P9-142 | The Death Valley town points carry no rotation of their own; the client data does not settle it | still open | RE peer R10, recording |
| P9-155 | The client text gives no cooldown; `ReCastTime` 0.5 s | still open | timing session |
| P9-160 | Official: the awake level rises only at `Rise[Master]` ("Upgrade Awakening Level"), and needs 100 % experience at level 85 | official | keep: experience never raises the awake level; the counter stops at the level-85 maximum |
| P9-170 | – | still open | recording |
| P9-180 | No public source and no client text about a dismount on damage | still open | RE peer R11, recording |
| P9-182 | – | still open | recording |
| P9-301 | Not a research row (register rows); the client enum contradicts the catalog note | client data (enum) | RE peer R12; Phase 5 T1 |

Settled or advanced by this research: P9-139 (duration part), P9-151 (online-guessed), P9-160, P9-172 (durations), P9-173 (effects), P9-174 (what the item is), P9-179 (shop part), P9-184, P9-261 (data check), P9-263 (movement part). The others need a recording, a measurement or the RE peer.

## Rows

### P9-134: matrix rows "to check again" on 17.0.0

- **Answer.** A row needs a trial in the game or a recording (K254, K256 (2)); research cannot replace that. One new fact touches the rule itself: the publisher posted **patch notes 17.0.1 on 2026-12-23** (forum thread "Güncelleme Notları - 17.0.1", `https://forum.riseonlineworld.com/konular/guncelleme-notlari-17-0-1.31236/`). It adds a client window ("Balık tutulan bölgelere detaylı arayüz eklendi", a fishing-area window with the catch chances), fixes ROW Assistant stalls, adds the level-75 quest "Holy Weapons 1", replaces the quest "Defeat Cyclops" by "Defeat Lizard Dragon" and resets the gear score of quest jewellery. So the live client is newer than our snapshot 2026-12-17.
- **Confidence.** Still open (the rows); official (that 17.0.1 exists and changes the client).
- **Server.** Nothing until the user decides whether 17.0.1 counts as a new version under K254 (question 1).

### P9-136: a death with a skill buff and a scroll buff; logouts with buffs

- **Answer.** No client text, no web source. The two official deaths differ (G-P4-196); only a recording of step 21 can tell the rule.
- **Confidence.** Still open.
- **Server.** As built (0x11 for every buff).

### P9-138: the cape-slot s2c 0x29/0x02 after an arrival (G-P2-29)

- **Answer.** No client text names it; no web source. It is the server's own push; what triggers it is a question for the RE peer (R1) and for a recording.
- **Confidence.** Still open.
- **Server.** Not coded (R-PROTO-1).

### P9-139: the record of an expired timed rune (G-P4-25)

- **Answer.**
  - Timed runes are the **Arcstones** of patch 13.0.0: "imprinted Arcstones are time-limited", "The duration begins once the Arcstone has been applied to an item", "A random duration is assigned within the range of 30/60/90 days" (PN 13.0.0, `https://www.riseonlineworld.com/en/patch-notes/13-0-0-patch-notes`, 18 Jun 2026). The official forum post of the same day adds that time-limited Arcstones work only on gear worn in the right hand (`https://forum.riseonlineworld.com/konular/rise-online-world-portal-arcstone.30863/`, written by a Game Master).
  - At the end: a fan guide says the stone loses its effect ("Süre dolduğunda ArcStone etkisini yitirir", `https://riselabtr.com/one-cikanlar-portal-arcstone`). It does not say whether the stone stays in the socket, becomes reforgeable or is removed. Removal by hand is the item `Arcstone Removal` (PN 13.0.0).
  - The client ships a `*_Expirated` copy of every rune value table (`RuneSystem/*/DT_*RuneValue_Expirated`, `data/builds/2026-12-17/data/database/pak_mmo_datatables.jsonl`); who reads them is for the RE peer (R2).
- **Confidence.** Official (duration, start, right hand); online-guessed (the effect ends); the record still open.
- **Server.** Keep `ro_game::item::rune_expiry` (flag to `Reforgable`, out of the recalc) as `guessed`; check that the stamp is set at the application and drawn from 30, 60 or 90 days, and that a timed rune counts only on the right-hand item (if not built, it is a new register row).

### P9-148: shop refusals on the wire (G-P3-56)

- **Answer.** No client text in the snapshot names the codes of `BuyingError` / `SellingError`; no web source. RE peer R3 (the client's code-to-text map), then a recording for the server's choice.
- **Confidence.** Still open.
- **Server.** As built (register rows of Task 23).

### P9-150: town return reason 3 (G-P3-90)

- **Answer.** No web source on a town-return refusal after a dealt hit. The client has two 3.0 s thresholds; which kinds of damage each one reads is for the RE peer (R4).
- **Confidence.** Still open.
- **Server.** As built (`guessed`).

### P9-151: a character saved dead (G-P3-95)

- **Answer.** Players of the official server report that a character which relogs while dead is still dead and must wait for a resurrection; they ask for it to appear in town instead, and the moderator answers that it is a suggestion (`https://forum.riseonlineworld.com/konular/olunce-towna-dusme.15008/`, 28 Sep 2022). This fits what we built (enter dead).
- **Confidence.** Online-guessed (players, 2022).
- **Server.** Keep `death::dead_entry`; add this source to its register row. A recording of a logout while dead confirms it.

### P9-161: loyalty from monster kills (G-P3-106)

- **Answer.** No web source says monsters give loyalty; the official notes name battle points and action points for party kills only (PN 12.0.0: they "only activate when party members are within close range"). No capture shows `SendClinetLoyaltyChange` after a kill.
- **Confidence.** Still open.
- **Server.** As built (not given, logged as `unwired`).

### P9-168: where the attack buff enters the attack (G-P3-111)

- **Answer.** No client text helps; the RE peer already holds it (P9-168 in `re-recordings-retriage-2026-12-25.md`, the type-4 handler `FUN_14568b450`).
- **Confidence.** Still open.
- **Server.** As built (`guessed`).

### P9-172: a monster's sleep (G-P3-133)

- **Answer.** The client data settles the durations and the target rule:
  - type-7 rows (`data/builds/2026-12-17/dump_ram_MAGIC_TYPE7.jsonl`): `Sleep` 30155949 / 30156933 / 30321613 / 30322213 "a monster to sleep for 20 seconds", `shDuration` 20, radius 0; `Lullaby` 30155864 / 30156976 / 30321656 / 30322640 20 s, `byRadius` 1200; `Sleeping Potion` 30029282 60 s; `Lullaby Potion` 30029283 60 s, radius 1200.
  - the potions' text (`dump_ram_MAGIC.jsonl`): "Puts a monster to sleep for 60s. Doesn't work on bosses."
  - Unchanged from 2026-12-04.
  What the client shows for a sleeping monster (the replicated property) is not in the data: RE peer R5.
- **Confidence.** Client text and client data (durations, radius, bosses excluded); the record still open.
- **Server.** Check that the type-7 landing uses `shDuration` and `byRadius` and refuses bosses (the potions say so; for the skills it is the same type, `guessed`). The lock stays server-side without a record.

### P9-173: placed skill actors (G-P3-135)

- **Answer.** What the actors do is client text, e.g. `Shocking Footsteps` 30154870: "if an enemy touches them gets stunned for 3 sec. CD: 90"; its actor rows `Actor Shocking Footsteps` carry the same text. SK-1 has built the effects. The spawn record (s2c 0x03 of a skill actor, its class from `DT_SkillActorInfo`) is not in any text: RE peer R6.
- **Confidence.** Client text (effects); the record still open.
- **Server.** Keep the gate-0 refusal until the record is known.

### P9-174: the monster summon (G-P3-136)

- **Answer.**
  - `Sigil of Monster Summon` (item 800028000, `Effect1` 30076814; type-18 row `skillType` 10, `skillID` 1): item text "Summons random boss monsters.", level 60 or more.
  - PN 10.0.6: "With Sigil of Monster Summon, you can Spawn a Random Boss in the game", only from the Lucky Draw (`https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes`).
  - PN 12.0.0: a king receives 10 every 15 days and "must use monster summons as events for players" (`https://www.riseonlineworld.com/en/patch-notes/12-0-0-patch-notes`, 25 Dec 2025).
  - No source names the bosses; the client holds no list (`re-p9-static-dec24-batch2.md`).
  - `Mark the Weakling` (30161359 / 30326639, type-18 `skillType` 255): its text says it in full: "Detects the player with the lowest physical defense in 20m radius and marks the player. Party members can see the marked player." Its `skillID` 108816 is the skill's own icon number (`MagicIcon` 108816).
- **Confidence.** Official (what the sigil does, who gets it); client text (Mark the Weakling); the boss pool still open.
- **Server.** The boss pool needs a user decision (question 2). `Mark the Weakling` can be built from its text (20 m, lowest physical defence, party sees the mark) once the record of a mark is known (RE peer R6 covers the type-18 records).

### P9-176: ranged montage lists (G-P3-145)

- **Answer.** No client text; the per-behaviour list is server data (`re-recordings-retriage-recalibration.md`).
- **Confidence.** Still open.
- **Server.** As built.

### P9-179: emote items of `Kind` 223 (G-P4-85)

- **Answer.** The 100 items hold no duration of their own (`dump_ram_ITEMEXT_*.jsonl`: `Duration` 1 like any item, no end). Every emote of the official shop says "Lasts 30 days" (`docs/research/shop/products/general.md`, e.g. "Cheer (#228)"). No source tells how long an emote without an end lasts.
- **Confidence.** Official (30 days for the shop's emotes); the rest still open.
- **Server.** Keep the current choice (kept without an end); RE peer R7.

### P9-183: a running ROW Assistant (G-P4-130)

- **Answer.** The official guide (`https://forum.riseonlineworld.com/konular/r-o-w-assistant-guide.14051/`, written by a Game Master, updated after 14.0.0) repeats our rules: Magic Puppet 18 hours and Power Up 6 hours a day; no gold or drops after 10 hours, and a party gets none while its top damager is over the limit; premium needed, "Elite Premium cannot use ROWA"; attack range up to 45 m. Patch 17.0.1 fixed stalls of the assistant. Nothing public shows the records of a running helper.
- **Confidence.** Official (rules); the records still open.
- **Server.** As built; recording with a premium.

### P9-184: the two refusal texts (G-P4-131)

- **Answer.** The same official guide lists them under "Possible Errors & Answers": "Auto Attack Disabled" means ROWA cannot run on the current channel; "Auto Attack Wait Minutes" means the daily time is used up, and also comes when the time items were used after the 22:00 reset and are not active yet. The client holds no such string (`re-recordings-retriage-recalibration.md`), so the server sends the text.
- **Confidence.** Official (the texts and when each comes).
- **Server.** Mark the two texts `official (guide F 14051)` in `guessed-values.md` "Player helper"; keep the order premium, channel, time as `guessed`. Check that time bought after 22:00 is refused with "Auto Attack Wait Minutes" until the next reset (if not built, a register row).

### P9-186: observers of a new name, nation, race or class (G-P4-154)

- **Answer.** No web source. Whether the client updates a seen character without a new spawn is for the RE peer (R8).
- **Confidence.** Still open.
- **Server.** As built.

### P9-258, P9-259, P9-121: bosses (casting pace, stat formula, wait columns)

- **Answer.** No public table of boss stats or casting pace (see `docs/research/web/2026-12-22-open-rules.md` section 10: the few official boss HP numbers are from 2023 and changed in 10.0.0). The 17.0.0 data did not change the boss rows read here.
- **Confidence.** Still open.
- **Server.** As built (K243 (2), K245 (4)); recording of step 18.

### P9-260: attack and defence of never-measured monsters

- **Answer.** No public source; the K244 (3) fit stands until more hits are recorded.
- **Confidence.** Still open.
- **Server.** As built.

### P9-261: copied effect rows

- **Answer.** The 17.0.0 data leaves the same holes as 2026-12-04 (type-3 and type-4 tables: 665 and 740 rows in both builds; type 3 unchanged; type 4 changed only for four XP and attack boosters):
  - Thunder Shock: 30154928 and 30320592 have `SuccessRate` 5 and a type-4 row (`BuffType` 47, 3 s); 30162008 has the type-4 row but `SuccessRate` 100; 30319608 (`Type2` 4) has neither a type-3 nor a type-4 row. The text says only "Perform a quick lightning spell to shock the enemy." (no stun, no number).
  - Hatred 30249182 still has no type-3 row.
  - The dungeon dragon's 12 skills (`solod1..4` `Fly Kilitlemeli`, `Fly Kilitlemeli2`, `AlanSkili Kitlemeli`, `Type2` 4) still have no type-4 row; their open-world twins 29951066-68 have `BuffType` 47, 3 s. The texts say "Stuns the target" / "stuns the players nearby", without a time.
- **Confidence.** Client data (the holes remain), client text (a stun is meant, no number).
- **Server.** Keep the copies `guessed` (K241 (4), K242 (3), K244 (1), (2)); the 17.0.0 data gives no correction, so only a recording can.

### P9-262, P9-122: placeholder drop chances

- **Answer.** No new source beyond `docs/research/web/2026-12-22-chest-chances.md` (the publisher keeps chest chances secret, F 13214; four chests have official numbers). Patch 17.0.1 shows fishing chances in the client, which does not touch these rows.
- **Confidence.** Still open.
- **Server.** As built (K239 (2), (3), K266 (2)).

### P9-263: a pinned target (`BuffType` 40)

- **Answer.** `Skewer` 30159341 / 30324493: text "It has a chance to pin the enemy to the ground. Doesn't work on monsters."; its type-4 row has `BuffType` 40, 7 s, `Speed` 1 and every other stat at 100 (`dump_ram_MAGIC_TYPE4.jsonl`). The official class page says "nailing to the ground" (`https://www.riseonlineworld.com/en/classes`). Nothing says that casting stops; whether the client blocks a cast under `BuffType` 40 is RE peer R9.
- **Confidence.** Client data and client text (movement only, players only); casting still open.
- **Server.** Keep K258 (2). Check that the pin is refused on monsters ("Doesn't work on monsters"); if not built, it is a fix.

### P9-269: a lost party member keeps the place 60 s; party experience split

- **Answer.** No public source for either (also not in `2026-12-22-open-rules.md` section 2). Official facts nearby: party drop bonus is the average of the members' (PN 12.0.0); battle and action points only reach members in close range (PN 12.0.0).
- **Confidence.** Still open.
- **Server.** As built (K223 (3), K231 (4)).

### P9-297: the gift of a new character

- **Answer.** The official beginner guides (forum threads 18353, 18355, 18357) speak of "görev armorları ve silahı" (quest armour and weapon) as the first gear; none lists what a new character holds at creation. The character-creation tables show the final armour sets only (`DT_CharacterSelectionSkinArmorInfoDB`).
- **Confidence.** Still open.
- **Server.** As built (K284, `guessed`).

### P9-142: Death Valley arrival rotation (G-P2-32)

- **Answer.** The gate table has no rotation (`DT_TeleportGateInfoDB` row `DeathValley`, level 6000). The town points of `L_IsleOfConquest_Revize` (`PlayerTown_C`: `CzHumanGate`, `CzKarusTown`, `EdinVillageTown_0..3`, `TarronCamp_0..3`, `level-actors.jsonl`) carry a nation, a level number and a `RandomRadius`, but no rotation property of their own; the yaw of their root component was not read reliably here (RE peer R10).
- **Confidence.** Still open.
- **Server.** As built (first town point).

### P9-155: `Superior Impact` re-use window (G-P3-86)

- **Answer.** The text gives only the damage ("Perform an attack that deals %350 damage."); `ReCastTime` 0.5. No public source on a global skill delay.
- **Confidence.** Still open.
- **Server.** As built; timing session.

### P9-160: experience at the level cap (G-P3-105)

- **Answer.** Official (PN 10.0.6, `https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes`, and the announcement `https://forum.riseonlineworld.com/konular/awake-seviye-sistemi.21489/`): "In order to benefit from the Awakening level system, you must have 100% XP at level 85"; then the player uses "Upgrade Awakening Level" at `Rise[Master]` in Dorion. Each step costs gold, action points and skill books (85/0 to 85/1: 50,000,000 gold, 250 action points, 1 skill book, up to 85/4 to 85/5: 150,000,000, 500, 5); experience is not named as a cost. So experience never raises the awake level by itself, and a full level-85 counter must be kept (it stops at the maximum, level 85 `MaxExp` 7,987,211,031 in `dump_ram_LEVEL_UP.jsonl`).
- **Confidence.** Official. Still open: whether the counter is emptied at an upgrade, and a message at the cap.
- **Server.** Keep the current rule (counter stops at the cap's maximum, the rest is discarded, no awake rise by experience); the awake upgrade belongs to the NPC flow.

### P9-170: monster regeneration interval (G-P3-131)

- **Answer.** No public source.
- **Confidence.** Still open.
- **Server.** As built (K160).

### P9-180: a dismount on damage (G-P4-86)

- **Answer.** No item or skill text of the build mentions a dismount; no patch note found. The nearest official rule cancels the 5-second exit countdown on damage (PN 4.3.0), which is not about mounts. RE peer R11.
- **Confidence.** Still open.
- **Server.** As built (no dismount).

### P9-182: the `PawnAtack` trigger (G-P4-80)

- **Answer.** No public source; the client scan is a stub, so only a recording tells.
- **Confidence.** Still open.
- **Server.** As built (K205).

### P9-301: register rows for c2s 0x33 and `ServerUprageItemBp.TypeValue`

- **Answer.** Not a research row: the two register rows are Phase 5 T1's work. One fact for it: the client's own enum `EUpgradeRequestType` (`crates/ro-protocol/src/generated/enums/group_13.rs:6695`) names 0 `None`, 1 `PreviewNextItem`, 2 `UpgradeItem`, which is the opposite of the catalog's 1 Confirm, 2 Preview. RE peer R12.
- **Confidence.** Client data (the enum).
- **Server.** Do not move `TypeValue` 1 to `verified (play)` until R12 says which value the anvil's upgrade button sends.

## For the RE peer

| Id | Row | Question |
|---|---|---|
| R1 | P9-138 | Does the client send any c2s request a few seconds after its own spawn or a remote spawn (appearance or cape) that the official 0x29/0x02 slot-22 push could answer? |
| R2 | P9-139 | Who reads `RuneSystem/*/DT_*RuneValue_Expirated`? Which record refreshes a socket after an Arcstone ends (the client's item loop `0x1457BF640` does not test the stamp)? Is a timed rune counted only on the right-hand item, as the official post says? |
| R3 | P9-148 | The client's map from `BuyingError` / `SellingError` codes to texts. |
| R4 | P9-150 | Which damage each of the two 3.0 s thresholds (`0x14BEEB554`, `0x14BEEB558`) reads: dealt, taken from a player, taken from a monster. |
| R5 | P9-172 | What the client shows for a sleeping monster: which property or record (`IsNpcSleep`, a buff record) the type-7 sleep sets. |
| R6 | P9-173, P9-174 | The s2c 0x03 spawn of a skill actor (class from `DT_SkillActorInfo`, actor kind), and the record of `Mark the Weakling`'s mark (who receives it: the party). |
| R7 | P9-179 | How the client shows an emote entry without an end (permanent, or a fixed default time). |
| R8 | P9-186 | Does the client update a seen player's name, nation, race or class without a new spawn (is the name in the PlayerState replicated to observers)? |
| R9 | P9-263 | Does the client's cast gate refuse a cast while `BuffType` 40 is active? |
| R10 | P9-142 | The yaw of the root component of each `PlayerTown_C` in `L_IsleOfConquest_Revize`. |
| R11 | P9-180 | Does any mount Blueprint dismount on damage taken (a `TakeDamage` or `OnHit` path to the dismount)? |
| R12 | P9-301 | Which `EUpgradeRequestType` value the anvil window sends with `ServerUprageItemBp` for the upgrade button and for the preview. |

## Questions for the user

The controller asks them in Turkish through AskUserQuestion (K43).

1. **17.0.1 (P9-134, K254).** The official server published patch 17.0.1 on 2026-12-23 (a new fishing window, quest changes); our snapshot is 2026-12-17 (17.0.0). Options: (a) 17.0.1 counts as a new version: take the new client packages, diff them, and rows whose data, layout and code did not change stay `verified` by K256 (2); (b) treat it as a server-side patch, the matrix stays on 17.0.0; (c) wait for the next major patch. **Recommendation: (a)**, since the patch adds a client window.
2. **Sigil of Monster Summon (P9-174).** The official notes say only "a random boss", with no list; a king receives 10 every 15 days. Options: (a) a random pick from the open-world bosses of the data (our list, `guessed`); (b) the user gives a list; (c) keep refusing it until the king system (Phase 7). **Recommendation: (c)** for now, and offer list (a) for approval with the king system.

## Still open after this research

P9-134 (per row), P9-136, P9-138, P9-148, P9-150, P9-161, P9-168, P9-176, P9-182, P9-183 (records), P9-186, P9-258, P9-259, P9-260, P9-262, P9-269, P9-297, P9-121, P9-122, P9-142, P9-155, P9-170, P9-180, and the open halves of P9-139 (the record), P9-172 (the record), P9-173 (the record), P9-174 (the pool), P9-179 (no end), P9-263 (casting), P9-160 (the counter at an upgrade).

## Side findings (not rows of this group)

- 17.0.0 changed four type-4 rows against 2026-12-04: `Legendary XP Boost` 30028684 `ExpPct` 15 to 30, `Unique XP Boost` 30028685 20 to 40, `Epic XP Boost` 30028686 30 to 50, `Attack booster` 30029194 `Attack` 102 to 105.
- A Game Master posted an official list of the rewards of every event on 2026-12-24 (`https://forum.riseonlineworld.com/konular/rise-online-world-tum-etkinliklerin-odul-listesi.31238/`); useful for Phase 7.
