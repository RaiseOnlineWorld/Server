# Phase 9 research, group D: phase-8 rows that wait for a recording or a measurement (2026-12-25)

Rows: `.superpowers/sdd/plans/SERVER-RESEARCH-D.md` (28 rows). Order of sources per the user's order of 2026-12-25: the graph and our own data first (the build snapshot `data/builds/2026-12-17`, `docs/data/tables`, the existing RE notes in `docs/phase-9/`), then the official site, forum and shop (read on 2026-12-25), then questions. No RE was done here; rows that need client code are listed for the RE peer.

Confidence marks: **client text** (a description or a DataTable of the client states the value), **official** (a patch note, an official forum post or the live shop), **online-guessed** (a public page that is not an official statement, or an official note too old or too indirect to settle the row), **still open**.

Source keys: `PN x.y.z` = official patch note `https://www.riseonlineworld.com/en/patch-notes/<slug>` (read 2026-12-25); `F n` = official forum thread `https://forum.riseonlineworld.com/konular/<slug>.n/` (read 2026-12-25); "snapshot" = `data/builds/2026-12-17/` (client 17.0.0).

## Summary

| Row | Answer in one line | Confidence |
|---|---|---|
| P9-133 | Already answered by RE (P9-067): engine-stock calls the server never sends | settled elsewhere |
| P9-137 | Needs the official HTTP bodies | still open (recording) |
| P9-143 | Zone numbers and level ranges per zone are in `DT_TeleportGateInfoDB`; only the 0x35 values need the wire | client text (partly) |
| P9-144 | Network drop and restart behaviour | still open (live test) |
| P9-146 | Monster HP by UDP; the 0x84 rows | still open (recording) |
| P9-149 | Session-A fixtures | still open (recording) |
| P9-152 | Two official "teleport block" features exist: the TP Block skill (BuffType 218, 10 s) and the party "Block teleport" option | official + client text (trigger candidates); the send stays open |
| P9-153 | Type 26: Poisonous Mushroom is a placed actor; type 51: "N % damage to all nearby enemies" (item-set triggers), N = `FirstDamage` | client text (numbers); the base of the percent is a question |
| P9-154 | Already answered from `MAGIC_TRIGGER`; the descriptions confirm the units and the 1/10000 scale | client text |
| P9-156 | Stun records | still open (recording) |
| P9-157, P9-158 | Shapes answered by RE (`re-p9-157-158-level-info-skillpoint.md`); the send trigger is the server's | settled elsewhere (shape) |
| P9-162, P9-165 | Answered by RE notes `re-p9-162-…`, `re-p9-165-…` | settled elsewhere |
| P9-164 | Special box contents | still open (recording) |
| P9-167 | Saved-magic calls | still open (recording) |
| P9-169 | Amount column per remaining type-4 kind, from the descriptions | client text |
| P9-175 | New HTTP capture | still open (recording) |
| P9-177 | Captcha after every 50 upgrades; the announcement on a successful upgrade of Epic and Unique items to +7 and higher | official |
| P9-178 | The live shop of 2026-12-25 still shows the same texts as the copy of 2026-12-20 | official (shop text unchanged); the game value stays open |
| P9-187 | Craft speed and craft XP come from premiums, Grandmaster titles, foods and potions (BuffType 209 and 225), and the kings' bonus events | official + client text |
| P9-190 | Hide-armour item 0 | still open (recording) |
| P9-191 | Official "1000x" and "3x" rewards of kind 255 are one item whose uses are the count | official + client data |
| P9-192 | Basic attack (R) works on a mount; area skills do not | online-guessed (official but old notes) |
| P9-193 | An official 2020 note: item ("H menu") buffs must not end at a death; fits the 2026-12-22 death | online-guessed |
| P9-194 | Shape and cause answered by RE; the assistant's own "go to town" behaviour is official | official + settled elsewhere |
| P9-274 | Our own measurements | still open (measurement) |
| P9-275 | The official server's clock is GMT+3 (K64 D5 already); local versus UTC on the wire stays open | official (zone); wire open |
| P9-276 | The official export guide lists no waiting time | official (no wait stated); still open |

## P9-133 — `PlayerMultiSetRotation`, `multiCastSetMovementMode`

**Answer:** already settled by the RE note cited in `docs/phase-9/re-recordings-retriage-2026-12-25.md` (row P9-133 = P9-067): both are engine-stock calls the official server never sends; a recording adds nothing.
**Confidence:** settled elsewhere (RE).
**Server:** nothing beyond K278's one-off GM trial.

## P9-137 — per-route official HTTP golden samples

**Answer:** none of our sources holds the official bodies; the routes' shapes are in `docs/phase-2/official-session.md` section 1.
**Confidence:** still open (an official login session through the proxy).
**Server:** unchanged; record at the next proxied official login (P2 plan Task 13 method).

## P9-143 — zones beyond the four

**Answer (client data):** `DT_TeleportGateInfoDB` (snapshot `data/database/pak_mmo_datatables.jsonl`) gives the zone number (`LevelNumber`) and the level range of every gate zone: Haddar 3000 and Hagard 4000 (both 59 to 85, "PvE, Lv59+"), Narungard 5000 (1 to 85), Arden Valley 3500 (50 to 65), Narun Tower 19000 (1 to 85), and `DarkValleyWAR` 17000 (50 to 85). This is already imported (`docs/data/tables/teleport_gate.md`, `zone_definition.md` section 7) and the RE re-triage says the same (P9-143 "partial"). What stays open is only the per-zone 0x35 rule values (flags, tariff, loyalty) of the zones not captured, and the Haddar/Hagard number conflict (`zone_definition.md` open question 1).
**Confidence:** client text for numbers and levels; still open for the 0x35 values.
**Server:** open the zones by config with the level defaults (`row_status` guessed), as `zone_definition.md` section 7 already does.

## P9-144 — network drop and server restart with two clients

**Answer:** a behaviour test on our own server with two clients (E2E-C step 3); no outside source applies.
**Confidence:** still open (the user's final session).

## P9-146 — 0x84 HP and MP rows for monsters

**Answer:** no new evidence. The official server carries a monster's HP by the UDP `hp` property (G-P3-47).
**Confidence:** still open (recording of a player, pet or party case).

## P9-149 — `deterministic_damage_matches_session_a`

**Answer:** needs the session-A fixtures.
**Confidence:** still open (recording).

## P9-152 — the teleport block is never sent

**Answer (official + client text):** two official features block teleports:

1. **The TP Block skill**, BuffType 218 (`dump_ram_MAGIC_TYPE4.jsonl`): `TP Block` (30156883 and 30322675, skill level 80) "Blocks players in the selected area from teleporting for a short time", duration 10; and the accessory chance `Red Dragon Breath` (30028737) "Chance to block enemies nearby from teleporting", duration 5. PN 6.0.0: "The active time of the TP Block Ability has been updated to 10 seconds." PN 6.1.0 and PN 10.0.6 fix Slide and Blink against a target hit by TP Block (Blink must fail).
2. **The party option "Block teleport"**: PN 4.3.0 "Party Teleport Block feature has been activated"; PN 10.0.0 fixes teleporting by Summoning Scroll while it is on; PN 11.0.0 fixes it staying on after leaving the party.

The 0-call result of every capture fits both: no capture had a TP Block cast or the party option turned on. Which of the two `Client_TeleportBlockStatusRep(bStatus)` reports is client code (for the RE peer).
**Confidence:** official + client text for the triggers; the send itself stays open.
**Server:** our type-4 kind 218 already refuses warps (`docs/phase-3/guessed-values.md` line about 218). Once the RE peer names the owner of the record, send `bStatus` true at the start and false at the end of that state (guessed until a recording).

## P9-153 — type-3 direct types without a model

**Answer (client text):** the snapshot has three skills of direct type 26 and three of 51 (`dump_ram_MAGIC_TYPE3.jsonl` joined with `dump_ram_MAGIC.jsonl`):

| Type | Skill | Description (short) | Row values |
|---|---|---|---|
| 26 | Arrow Shower (4 rows), Stunning Bolt (2 rows) | arrow area, built (the "six arrow-area skills") | — |
| 26 | Poisonous Mushroom (29951238) | places a mushroom; an enemy who steps on it is "poisoned for 10 seconds" | `TimeDamage` -500, `Duration` 20; a placed actor in `MAGIC_TYPE18` (`lifreTime` 10, `radious` 1); also a type-4 row (BuffType 40, `Speed` 50, duration 5); `Skill` 0, `Type1` 0, so no class learns it |
| 51 | Red Dragon Bonehook (30028743) | "Chance to inflict 10% damage to all nearby enemies" | `FirstDamage` -10, `Radius` 500, `UseItem` 379068000 |
| 51 | Last Rage (30028744) | "inflict 5% damage to all nearby enemies if your HP stays below 10% for 3s" | `FirstDamage` -5, `Radius` 500; it is `item_set.use_skill_at_health_10` |
| 51 | Monster Skill (30028745) | — | `FirstDamage` -5, `Radius` 500 |

So type 51 is a **percent area damage**: the percent is `-FirstDamage`, the area `Radius` (500 = 5 m, the unit of `area_range` already registered as cm), and the skills are item-set triggers. The descriptions do not say of what the percent is taken (the target's maximum HP, its current HP, or the wearer's damage): question 1 below. The mushroom is cast by no player class, so it can stay refused until its caster is known (RE peer, item 5).
**Confidence:** client text for the percent and radius; the base of the percent is still open.
**Server:** build type 51 after the user's answer, guessed (R-PROTO-10); keep type 26 refused for the mushroom.

## P9-154 — what a fired trigger executes

**Answer (client text):** settled from `MAGIC_TRIGGER` by `docs/phase-9/re-recordings-solved-batch1-data.md` (scale 10000) and `docs/data/tables/magic_trigger.md`. The descriptions of the 24 rows confirm it: every row with `TriggerSuccessRate` 3000 is a Baton whose text says "Has a chance to reset the charges", every row with 10000 says it always happens; `DT_TriggerSkillPoolWithItem` uses the same scale (its rates 3333 + 3333 + 3334 = 10000). `ExecuteType` 100 is "resets the opponent's skill charges"; 1 (`Keen Strike I`, `Onslaught 2`, `Type1` 1) and 2 (`Fatal Arrow`, `Type1` 2) are "an additional 300% damage"; 4 (`Battle Rage 2`, `Type1` 3) "stuns the target for 2s". `ChargeType` 4 rows say "Doesn't trigger on monsters" (Keen Strike), which fits "4 players only".
**Confidence:** client text.
**Server:** build the execution per `magic_trigger.md`: chance = rate / 10000; 100 clears the target's charges; 1, 2 and 4 cast `ExecuteMagicNum` through the `ExecuteSkill` path without costs.

## P9-156 — s2c 0x25 stun records, `Client_UpdateSkillCooldownReduceOrAdd`

**Answer:** the stun lengths are client text (for example "stuns the target for 2s", Battle Rage; "stunned for 3 sec", Shocking Footsteps), but the receivers and the order of 0x25/0x02 and 0x03 are the server's.
**Confidence:** still open (a capture of a stun on a player).

## P9-157, P9-158 — `ClinetSendPlayerLevel`, `SendMyInfo`, `SendSkillPoint`

**Answer:** the shapes are answered in `docs/phase-9/re-p9-157-158-level-info-skillpoint.md`. What makes the official server send them is not in any public source.
**Confidence:** settled elsewhere (shapes); the trigger stays open.
**Server:** send `ClinetSendPlayerLevel` at a level-up (guessed trigger); `SendMyInfo` and `SendSkillPoint` at a stat or skill reset and a class change (guessed).

## P9-162 — `LootError`

**Answer:** see `docs/phase-9/re-p9-162-loottext-ftext-netform.md`. No public source shows a refused loot message.
**Confidence:** settled elsewhere / still open for the server's use.

## P9-164 — special box and magic loot

**Answer:** no public source names a "special" loot box; the contents are the server's.
**Confidence:** still open (recording).

## P9-165 — `Client_ExchangeItemRunResult`

**Answer:** see `docs/phase-9/re-p9-165-exchange-resultcode.md`.
**Confidence:** settled elsewhere.

## P9-167 — saved-magic calls

**Answer:** no new evidence (K158 stands).
**Confidence:** still open (recording).

## P9-169 — type-4 kinds without an input

**Answer (client text):** the descriptions give the amount and the column it sits in for the kinds the row still lists (`dump_ram_MAGIC_TYPE4.jsonl` joined with `dump_ram_MAGIC.jsonl`). This is input for K318's work:

| Kind | Example and description (short) | Column that carries the amount |
|---|---|---|
| 11 | Legendary XP Boost "XP gained by 30%" | `ExpPct` = 30 (plain percent) |
| 29 | Zealot "protects … from having debuffs" | only `Duration` 10 |
| 30 | Reflective Shield "reflects debuff to the attacker" | only `Duration` 10 |
| 55 | Scroll of Valor "Battle Points Gain by 10"; Small Valor Potion "by 1" | `SpecialAmount` (flat points) |
| 182, 185, 188, 191, 197, 200, 203 | gathering XP foods "by 15%", "by 25%" | `ExpPct` = 100 + percent (115, 125) |
| 183, 186, 189, 192, 198, 201, 204 | gathering speed foods "by 20%", "by 40%" | `AttackSpeed` = 100 + percent |
| 194 | fishing XP "by 100%" = `ExpPct` 200; but `Scallop and Fish Sauce` says "Fishing Speed by 50%" with `ExpPct` 150 (text and kind disagree) | `ExpPct` = 100 + percent |
| 195 | fishing speed "by 50%", "by 100%" | `AttackSpeed` = 100 + percent |
| 196 | fishing success rate "by 50%" and "by 100%" both with `HitRate` 150 (text and value disagree) | `HitRate` = 100 + percent |
| 206 | Gathering Speed Scroll "(%200)" `AttackSpeed` 200; "(%100)" has no amount column | `AttackSpeed` |
| 209 | Stuffed Eggplant "Crafting XP by 15%" | `ExpPct` = 115 |
| 225 | Crafting Speed Potion "Crafting Speed (%10)"; Small "(5%)" | `AttackSpeed` = 110, 105 |
| 172 | Pray "200% mana regeneration" `MaxMP` 200; Awe "100%" with no column | `MaxMP` (percent) |
| 175 | Warlord's Instinct "physical attack by 10%" | `Attack` = 110 |
| 177, 178 | critical chance (Who is next "%20", Deadly Touch "%5") | `AvoidRate` = the percent (20, 5); `HitRate` 150 also set |
| 217 | Missing Recovery "healing and energy gain … by 30%" | `MaxHPPct` 70 (and `MaxMPPct` 90) |
| 218 | TP Block | `Duration` only (see P9-152) |
| 236 | De Buff Reduce %20, %10 | `SpecialAmount` = 100 - percent (80, 90) |
| 237 | Random Defense Skill "by 2" | `SpecialAmount` 2 |
| 243 | "physical defense by 5%" | `ACPct` 105 |
| 246 | "recover 5% / 20% of your max HP" | `SpecialAmount` = percent |
| 248 | absorb 1 skill / first hit | `SpecialAmount` = count; Last Bastion `Attack` 80 = "attack is reduced by 20%" |
| 253 | Mana Judgment "50% of damage dealt, capped at 2000 Mana" | `Attack` 50 = percent; the cap 2000 is in the text only |

Rules that follow from the table: an amount written as 100 + percent is a multiplier (115 = +15 %); `ExpPct` of kind 11 is a plain percent (30 = +30 %); flat counts sit in `SpecialAmount`. Two rows disagree with their own text (194 Scallop and Fish Sauce, 196 Mystic Leviathan); the client's value should win and the text be registered as a known mismatch.
**Confidence:** client text (each value quoted from its description); where a column and its text disagree, the column is guessed.
**Server:** give these to the K318 side branch as its inputs; register the two mismatches.

## P9-175 — frozen HTTP fixture

**Answer:** needs a new official login capture (same as P9-137).
**Confidence:** still open (recording).

## P9-177 — upgrade captcha and the rare-result announcement

**Answer (official):**
- Captcha: PN 2.0.8 "It will ask for captcha after every 50 upgrades"; PN 3.0.0 "The captcha limit, which used to be 100 upgrades, has been reduced to 50." Our RE maps it to `ClientForceUpgradeCaptcha` with `ECaptchaType::UpgradeCount` (3) (`docs/phase-4/enum-review.md`; `RE-live-queue-status.md` RE8-2: the client solves it locally and answers `Server_ResponseCpt`).
- Announcement: PN 4.1.0 "a notification will be passed on successful upgrades of Epic and Unique quality items to +7 level and higher"; for drops, professions and chests only when a Unique item is obtained. The record is `Client_GetItemInfoShoutMsg` with `EShoutItemInfoType` 5 `ItemUpgradeSuccess` (`docs/phase-4/RE-live-results.md` A7). The notes name no announcement of a failed (4) or drawn (6) upgrade.
**Confidence:** official (counts and the rule); the exact wire order around the upgrade stays open.
**Server:** count upgrades per character and force the captcha at every 50th (setting, default 50); announce a successful upgrade of an Epic or Unique item to +7 or higher with type 5 to the zone's chat; send no 4 or 6 until a recording shows one. Question 2 asks for the go.

## P9-178 — the shop's text against the client's data

**Answer (official, live shop read 2026-12-25):** the texts are unchanged since the copy of 2026-12-20: Regalia of Spirit still says "Max Weight Bonus : 150" (glory shop, both the Action Point and the 70 M coin product), all 12 Defense wings on the cosmetics pages still say "Increases battle points gained by 2", and the costume pages still carry both "XP Bonus 2%" and "XP Bonus 3%". No patch note mentions any of the three values. The only related note is PN 3.3.0 "Costume Enhancement (XP) … (7% -> 3%)", which is a scroll, not the costumes.
**Confidence:** official for what the shop says; the value the game applies stays open (the client's data says 200, no BP row, 3 %).
**Server:** keep following the client's data (current rule).

## P9-187 — craft bonuses without a source

**Answer (official + client text):** the official sources of craft speed and craft XP:
- **Premiums:** PN 6.0.0 lists "Crafting XP Bonus" and "Crafting Speed Bonus" of 10 % (Elite) and 20 % (Royal); PN 9.5.0 and 10.0.0 lower the XP and Farm premiums' gathering and crafting bonuses to 10 %; PN 10.0.0 adds "Crafting Cooldown Reduce (20%)" to the Craft premium.
- **Grandmaster titles:** PN 10.0.0 lists Grandmaster 1 to 6 (crafting XP 30 % to 100 %, crafting speed 20 % to 80 %, crafting cost and cooldown down 10 % to 50 %); already in our data as `SPESIFIC_TITLE_BONUS` (`docs/data/tables/specific_title_bonus.md`).
- **Foods and potions:** BuffType 209 (crafting XP, `ExpPct` 110 to 115, "Increases Crafting XP by 15% for 10 min.") and BuffType 225 (crafting speed, `AttackSpeed` 105 and 110, "Crafting Speed (%10) for 10 min.") — client text, snapshot `dump_ram_MAGIC.jsonl` 30029200, 30029273, 30029274.
- **Kings' events:** PN 8.0.0 "Kings can start bonus events for exp, gold, BP, gathering and crafting" (already in `docs/research/web/2026-12-22-open-rules.md`).
This maps onto the client's own inputs (`getFinalSuccessTimeByCrafting(…, premium, class, external, skill, rune)`, `docs/phase-4/re-c7-profession-buffs.md`): premium = the premium row, external = the titles, skill = the type-4 kinds 209 and 225. The one-byte `Client_CraftingProcessSpeedChange` most likely carries the summed speed bonus after a change of one of these (guessed; the RE note says the sender is the server's).
**Confidence:** official + client text for the sources and amounts; which record the official server sends at which change stays open.
**Server:** build the craft speed and XP inputs from these four sources (premium and title rows as imported, kinds 209 and 225 with the columns above); send `Client_CraftingProcessSpeedChange` with the new total whenever a source starts or ends (guessed).

## P9-190 — `ServerHideArmor` item 0

**Answer:** the patch notes name the hide options (PN 4.3.0, head armour; a later note adds "hide costume and hide wings (only for other players)") but not the case of no armour worn.
**Confidence:** still open (recording).

## P9-191 — a chest that gives a pack of uses

**Answer (official + client data):** the official Death Valley rank rewards (PN 15.0.0: "1000x Mega Health Potion", "3x HP 2750 Increase Scroll") are in the client's `RANK_REWARDS` (snapshot `dump_ram_RANK_REWARDS.jsonl`) as **one item** of kind 255 with `ItemCount` 1 and `ItemDuration` 1000 (or 3). So an official "N x" of a kind-255 item is one item holding N uses. The chest rows of `RATE_INFO_EXCHANGE` write the same packs the other way round (`Amount` 1000, `Duration` 1; `Bag Expansion` `Amount` 720 = 30 days in hours), which fits the built reading "one item with `Amount` x `Duration` uses or hours". The shop agrees: "5000x Mega Health Potion (Plus)" is one product (PN 11.0.0 price list).
**Confidence:** official + client data for "one item, N uses"; that the exchange table's `Amount` (and not its `Duration`) holds the N is still guessed.
**Server:** keep the built reading; the row can be closed as "reading confirmed by the analogous official reward", unless the controller wants the chest opened live.

## P9-192 — attacking and casting while mounted

**Answer (official, old):**
- Closed Beta 1.1 patch note: fixed that mana was taken "even though you can't use area abilities while on a mount" — area skills are refused on a mount.
- PN 5.0.3: "Attacking the opponent with R on the mount race map has been disabled." — the basic attack works from a mount elsewhere (on the race map everyone rides).
- Client data: every row of `DT_MountInfoDB` has an `AttackLocation` per race, a socket for attacking from the saddle.
Nothing newer says otherwise. A search of the official forum and videos found no other statement.
**Confidence:** online-guessed (official notes, but from the beta and 2023).
**Server:** allow the basic attack from a mount; refuse area skills (and their mana) while mounted; single-target skills stay as now. Question 3 asks for the go.

## P9-193 — when a death ends a buff with s2c 0x11

**Answer (official, old):** the patch note of 17 Dec 2020 (second patch) says "Fixed the problem that buffs in the H menu are deleted when you die." — the help-menu (item) buffs were meant to survive a death. That fits the death of 2026-12-22 (three scroll buffs, no 0x11) and the death of 2026-12-12 (five skill buffs, each with 0x11).
**Confidence:** online-guessed (an alpha-era note plus two recordings that differ in other ways too).
**Server:** at a death, end skill buffs with 0x11 and keep scroll buffs running without 0x11 (guessed). Question 4.

## P9-194 — `TownForce`

**Answer:** the shape and the cause are answered in `docs/phase-9/re-p9-194-185-helper-townforce.md` (an empty c2s call the client sends when an assisted player dies; the assistant's setting `Auto_Twon`). The official notes describe the assistant's town return: PN 6.0.0 fixes "not taking town when Arrow ends while R.O.W Assistant is running"; PN 12.0.3: in Death Valley, when potions or arrows run out, "instead of teleporting, the R.O.W. Assistant will shut down completely".
**Confidence:** official + settled elsewhere. Whether the official server answers a dead player's `TownForce` is still not shown (the one recorded call got no answer).
**Server:** answer `TownForce` like the town return (0x05/0x01 path) for a living player whose assistant runs, outside Death Valley; in Death Valley stop the assistant instead; for a dead player do nothing (as recorded).

## P9-274 — limits that wait for our own measurement

**Answer:** these are measurements on our own server (the shop window's sockets, the honest link's peak, the load numbers); no outside source applies.
**Confidence:** still open (measurement with the real client and the load tool).

## P9-275 — wire times in local time

**Answer (official):** the official announcements give every time as GMT+3 (for example the server opening "26 Ocak 2024 - 18:00(GMT+3)", announcement of the Galia and Mantis servers; `docs/research/web/2026-12-22-open-rules.md`: "All times are GMT+3"), which K64 D5 already fixes for our server (UTC+3). Whether the punishment end and the sign-in times travel as GMT+3 wall-clock values or as UTC is not stated anywhere public.
**Confidence:** official for the zone; the wire form stays open (RE peer item 4, or a recording).
**Server:** keep writing UTC+3 wall-clock values (K64 D5) until the client's conversion is read.

## P9-276 — wait between two character transfers

**Answer (official):** the official guide to the renewed export system (F 31093, a GM post of 1 Nov 2026) lists the conditions before an export: no active punishment, no clan, no active quests, no locked item, two-factor login on, and another character logged in. It names **no waiting time** between two exports or transfers, and says a transfer "geri alınamaz" (cannot be undone). The in-game export window has its own "Conditions" panel, which may say more (RE peer item 1).
**Confidence:** official (no wait stated); still open whether a wait exists.
**Server:** keep K251's setting (7 days, guessed) until the RE peer reads the Conditions panel; question 5 if it says nothing.

## For the RE peer

1. **P9-276:** the text of the "Conditions" panel of the Export Character window (the NFT export widget `NFT_WD` / `NftCharacherInfo`, `docs/phase-9/re-p9-nft-shop-kismet.md`): does it name a waiting time between two exports or transfers?
2. **P9-152:** which state `Client_TeleportBlockStatusRep(bStatus)` reports: the party "Block teleport" option (PN 4.3.0) or the TP Block buff (BuffType 218)? Read the BP readers of `IsBlockedTeleportUsage` and the client's sender of the party option.
3. **P9-192:** does the client gate a cast while mounted (a read of `IsMount` +0xCB8 in the cast path, or the `MAGIC` column `UseStanding`), and which message string the refusal of an area skill on a mount shows?
4. **P9-275:** does the client convert `PunishmentEndAt` (`GetPunishmentMessage`) and the sign-in times from UTC to local time before it shows them, or show them as received?
5. **P9-153:** who casts `Poisonous Mushroom` (29951238: `Skill` 0, `Type1` 0, a `MAGIC_TYPE18` placed actor of lifetime 10): a monster's AI, an event, or an item? And whether its 10 s text or `Duration` 20 is right.

## Questions for the user (Turkish, for AskUserQuestion)

1. **P9-153, tip 51 hasarı neyin yüzdesi?** Red Dragon setinin "yakındaki tüm düşmanlara %10 hasar" (Bonehook) ve "%5 hasar" (Last Rage) efektleri. Seçenekler: (a) her hedefin maksimum HP'sinin yüzdesi; (b) hedefin o anki HP'sinin yüzdesi; (c) seti giyenin vuruş hasarının yüzdesi. Öneri: (a), tahmin olarak işaretli.
2. **P9-177, upgrade captcha ve duyuru yazılsın mı?** Resmi notlar: her 50 upgrade'de captcha (PN 3.0.0); Epic ve Unique eşyanın +7 ve üstü başarılı upgrade'i duyurulur (PN 4.1.0). Seçenekler: (a) ikisi de şimdi yazılsın, 50 bir ayar olsun; (b) yalnız duyuru; (c) kayıt gelene kadar beklesin. Öneri: (a).
3. **P9-192, binek üstünde saldırı kuralı?** Resmi eski notlar: binekte alan yetenekleri kullanılamaz (Kapalı Beta 1.1), R ile saldırı çalışır (PN 5.0.3 yalnız yarış haritasında kapattı). Seçenekler: (a) R serbest, alan yetenekleri binekte reddedilir, mana alınmaz; (b) şimdiki gibi her şey serbest; (c) binekte hiçbir saldırı ve yetenek yok. Öneri: (a).
4. **P9-193, ölünce hangi bufflar biter?** 2020 resmi notu: "H menüsündeki bufflar ölünce silinmesin" düzeltmesi; 2026-12-22 ölümünde scroll bufflarına 0x11 gelmedi, 2026-12-12'de skill bufflarına geldi. Seçenekler: (a) ölünce skill buffları 0x11 ile biter, scroll buffları sürer; (b) şimdiki gibi hepsi biter; (c) ikisi birden olan resmi bir ölüm kaydı gelene kadar beklesin. Öneri: (a), tahmin olarak işaretli.
5. **P9-276, karakter transferinde bekleme süresi?** Resmi export rehberi (1 Kasım 2026) hiçbir bekleme süresi saymıyor. Seçenekler: (a) K251'deki 7 gün ayar olarak kalsın; (b) bekleme yok (0), ayar yine dursun; (c) RE oyun içi "Conditions" metnini okuyana kadar beklesin. Öneri: (c), sonra metin bir şey demezse (a).

## Rows still open after this pass

P9-137, P9-144, P9-146, P9-149, P9-156, P9-164, P9-167, P9-175, P9-190, P9-274 (recording or our own measurement); P9-143 (0x35 values only), P9-152 (the send), P9-153 (the base of the percent), P9-178 (the applied value), P9-193, P9-275 (wire form), P9-276 (whether a wait exists).
