# Phase 9 research, group B: phase-5 and phase-6 rows that wait for a recording or a measurement (2026-12-25)

Rows: `.superpowers/sdd/plans/SERVER-RESEARCH-B.md` (18 rows). Order of sources per the user's order of 2026-12-25: the graph and our own data first (the build snapshot `data/builds/2026-12-17`, `docs/data/tables`, the RE notes already in `docs/phase-9/`), then the official site and forum, then a question.

Confidence marks: **client text** (a description, a widget text or a DataTable of the client states the value), **official** (a patch note or a thread of the official team), **online-guessed** (a public page that is not an official statement, or an official note too old or too indirect to settle the row), **settled elsewhere** (an RE note in `docs/phase-9/` already answers it), **still open** (no source; the row keeps its recording or measurement).

Source keys: `PN x.y.z` = official patch note `https://www.riseonlineworld.com/en/patch-notes/<slug>` (read 2026-12-25); `F n` = official forum thread `https://forum.riseonlineworld.com/konular/<slug>.n/` (read 2026-12-25); "snapshot" = `data/builds/2026-12-17/` (client 17.0.0). Dates of the notes: 1.1.0, 1.2.0 and 1.3.0 (2021 test phase), 4.1.0 5 Jan 2023, 6.1.0 20 Jul 2023, 9.5.0 21 Aug 2024, 10.0.5 25 Mar 2025, 10.0.6 17 May 2025, 11.0.0 14 Aug 2025, 11.0.3 29 Oct 2025, 12.0.0 25 Dec 2025, 14.0.0 16 Jul 2026, 17.0.0 17 Dec 2026.

## Summary

| Row | Answer in one line | Confidence |
|---|---|---|
| P9-125 | Answered by RE: the giver of each new quest is the quest asset's `OwnerNpcName` | settled elsewhere |
| P9-126 | Market flows: the official guide F 31075 confirms the window flow (My Orders, Inbox with Take / Take All, Dorion only, not channel 10, premium limits); the packets stay open | official (flow); still open (wire) |
| P9-127 | Party: experience and drops follow distance from the party (alpha 2.2.0), battle and action points only within close range (PN 12.0.0); the share rule itself has no source | official (range); still open (share rule) |
| P9-135 | Clan Bank: official rules (level 3, active Clan Premium, all deposit, only leader and assistant withdraw, log tabs ALL / DEPOSITED / WITHDRAWN); the session and codes need the recording | official (rules); still open (session) |
| P9-141 | Whisper s2c shape | still open (recording) |
| P9-145 | Answered by RE: the client sends only modes 1 and 2; 3 and 4 never travel | settled elsewhere |
| P9-159 | Official list of action-point sources (PN 11.0.3): player kill 8, dungeon bosses, Death Valley bosses, event results; ordinary monsters are not on it | official (sources); question U-B2 |
| P9-163 | Audience answered by RE (multicast to all nearby); the trigger is the official notice rule of PN 4.1.0 if this RPC carries it | settled elsewhere (audience); RE ask (trigger) |
| P9-189 | Audience of an item shown in chat | still open (recording); RE ask on "WithRegion" |
| P9-264 | Enhanced tools: base 5 / 7 / 10 % (PN 9.5.0) equal in both client tables; the values for upgraded grades have no official source | official (base); still open (upgraded) |
| P9-265 | An official fishing guide (F 31235, 23 Dec 2026) gives catch chances per map: they equal `DropCount` as a percent for Dorion and the kingdoms, differ for Haddar / Hagard; bait per map confirmed; status flag and server id stay open | official; question U-B1 |
| P9-266 | Sevenfold monsters: no level anywhere; the client calendar gives the event's level range 84-85 | client text (event range); still open (monster level) |
| P9-267 | Clan founding level: no client text, no official text | still open; RE ask |
| P9-268 | Clan Bank internals (session, bType codes, refusal codes, time-outs, speed-up limit) | still open (recording) |
| P9-123 | Narun Tower: bosses removed in PN 6.1.0 (no floor-20 boss); the 18 monsters and their quest levels from the official quest thread F 3401 | official (boss gone); online-guessed (levels) |
| P9-124 | Tool wear exists (PN 1.3.0, 9.5.0); amounts per gather have no source | official (wear exists); still open (amounts) |
| P9-140 | VerifyRank badge values 0 to 3 from `DT_VerifyIcons`; punishment parameters and the "no end" form need RE / capture | client text (partly); RE ask |
| P9-188 | Rune bonus weights: no official weights; official texts say the bonus is random from a pool | question U-B3 |

---

## P9-125: which of the 126 new quests the Lunaskar and Protean quest NPCs offer

**Answer.** Settled by RE without a recording: `docs/phase-9/re-p9-125-quest-npc-map.md` (the giver is the quest asset's `OwnerNpcName`; 122 of 124 match the server registration; the two kingdoms mirror one quest set under different NPC names; full list by `tools/parse_quest_npc_map.py <export.jsonl> --new-only`), and `docs/phase-9/re-p9-static-dec24-batch4.md`.

**Confidence.** settled elsewhere (client data).

**Server.** Take the giver from `OwnerNpcName`; the controller can close the row on the RE note.

## P9-126: market flows (hired merchant, stall, buy one from a stack, own merchant up and down, My Orders)

**Answer.** The official "Auction House Sell / Buy Merchant Guide" (F 31075, posted by a moderator, 30 Oct 2026) describes the window flow: purchases are made in the Auction House window, only on the Dorion map and on every Dorion channel except channel 10; bought items land in the window's **Inbox** and are taken with **Take** or **Take All**; sell and buy orders are made under **My Orders** ("Add Sell Order", "Add Buy Order"), and the merchant starts with "Confirm". Limits: Craft premium 20 sell merchants, Battle / Exp / Farm 16; 16 buy merchants; Elite premium 8 sell merchants and no buy merchant. These agree with what `.superpowers/sdd/ahead/p6-t17-report.md` already uses (Dorion only, not channel 10). The guide says nothing about the packets, about buying one piece from a stack, or about taking a merchant down.

**Confidence.** official for the flow and the limits; the wire forms of the five actions stay **still open**.

**Server.** Nothing to change from this source. The row keeps recording step 5 (`.superpowers/sdd/plans/RECORDING-PART2.md`).

## P9-127: party and trade flows, and the party experience rule

**Answer.** Official facts about range, none about the share:
- alpha 2.2.0: "The problem of not receiving exp and drops, which occurred when the party leader moved away from the party, was resolved": experience and drops depend on distance inside a party.
- PN 12.0.0 item 1: battle points and action points "only activate when party members are within close range".
- PN 10.0.6 (17 May 2025), kill-coin event: "you need to be close to your party members to obtain the Kill Coin item".
- PN 12.0.0 (already in `docs/research/web/2026-12-22-open-rules.md`): the party's drop bonus is the average of the members'.
No official text gives the experience share (by level, equal, with or without a party bonus), the level range or the distance in metres. Forum and web searches ("party exp", "parti exp", "parti tecrübe") found nothing.

**Confidence.** official for "only members in range get a share"; the share rule (K231 (4), by level, no bonus, guessed) stays **still open**.

**Server.** Keep K231 (4). Make sure a member out of range gets no experience, drop, battle point or action point share (the range itself stays a guessed setting). The trade and party packets keep recording step 8.

## P9-135: Clan Bank on the official server

**Answer.** Official rules (PN 17.0.0 and F 31205, 16 Dec 2026, by a Game Master account): the bank needs clan level 3 or higher **and** an active Clan Premium; every member can deposit items and coins; only the leader and the assistant can withdraw, "Other members cannot withdraw even their own deposits"; the window is the clan page's "Storage" tab; its "Logs" button lists who did what and when, with the tabs ALL, DEPOSITED, WITHDRAWN. Clan Premium: bought by the leader only, in the Clan Shop, 10,000 Cash from the clan's Cash balance, 30 days. Session length, result codes and pushes are not described. The enums are already read (`docs/phase-9/re-p9-clan-shop-bank-kismet.md`).

**Confidence.** official for the rules; the session behaviour stays **still open**.

**Server.** Check that the built bank refuses a withdrawal by a plain member even of their own deposit, and that the log can be filtered into the three tabs. The rest keeps recording steps 19 and 22.

## P9-141: G-P2-30, s2c whisper shape

**Answer.** No public source describes packets. The RE explanation of the receiver's "Different nation" gate (gap list G-P2-30) stands; the RE triage of 2026-12-25 (`docs/phase-9/re-recordings-retriage-2026-12-25.md`) also classes it as a server send.

**Confidence.** still open (recording).

**Server.** Keep the guessed `chatMessage` type 6 to target and sender.

## P9-145: G-P3-32, c2s 0x19 cast modes 3 and 4

**Answer.** Settled by RE: `docs/phase-9/re-p9-145-0x19-modes-3-4.md`. The client maps `BosYolla` (3) to mode 2 with a zero location and `PartyId` (4) to mode 1 with the party member as target; modes 3 and 4 never travel. The decoder's refusal of 3 and 4 is correct; no recording can produce them.

**Confidence.** settled elsewhere (client code).

**Server.** No change; the controller can close the row on the RE note.

## P9-159: G-P3-103, action points from kills

**Answer.** PN 11.0.3 lists where action points are earned, "for your reference": player kill 8 (one point per player in a party of 8), solo dungeon boss 10 to 20 (by difficulty), group dungeon boss 80 to 160 (by difficulty, divided by the party's size), Death Valley boss 80 to 320 (by damage dealt and party size), Crystal winner 50 / loser 15, Inferno winner 70 / loser 20, Blood Valley winner 100 / loser 25. PN 14.0.0: the Thalgor boss gives 250 action points to all players within 50 metres. PN 12.0.0: action points only within close range of the party. F 31018 (15 Oct 2026, Game Master account) names the sources generally: events, PvE, PvP, upgrades, crafting. **Ordinary monster kills are not on the official list.** `npc_stat.action_point` has no client source (`docs/data/tables/npc_stat.md` section 1a: server-side only), and the RE read "a kill grants action points through `RecvUserExpServer`" (`docs/phase-4/RE-live-queue-status.md` P6-R6) shows only that the server can pay them per monster.

**Confidence.** official for the list of sources; which monsters carry a non-zero `action_point` is the server's own data. Question U-B2.

**Server.** Proposed: pay a kill's `action_point` through the existing `RecvUserExpServer` path with `SendClientActionPointsChange`; set it (guessed) to 0 for ordinary monsters and to the official values above for the listed bosses; party share only within range. Whether the push follows a kill stays a recording check.

## P9-163: G-P3-121, `LootNotificationMultiCast`

**Answer.** The audience is answered by RE: `docs/phase-9/re-p9-301-163-mount-lootmulticast.md` (a NetMulticast on `ModularPlayerCharacter_C`, so every client to which the looter is relevant, that is the players nearby). What triggers it is a server rule. Official candidates: PN 4.1.0 "Notice (Drop, upgrade, craft, exchange) system has been activated": a chat notice when a **unique** item is obtained from a drop, a profession or an item exchange (chests), and when an Epic or Unique item is upgraded to +7 or higher; PN 4.3.1 adds Epic and Unique quality jewellery. Whether that notice is this RPC or a server-wide chat line is not known (see "For the RE peer", item 4). Group D's row P9-177 found the same upgrade rule.

**Confidence.** settled elsewhere (audience); official (notice rule), its link to this RPC unproven.

**Server.** Keep it unsent until the RE answer links the notice to this RPC; then send it to the looter's relevancy set for unique drops and Epic / Unique jewellery (PN 4.1.0, 4.3.1).

## P9-189: G-P4-172, audience of an item shown in chat

**Answer.** No public source. The request's name `Server_UserItemShowWithRegion` suggests a region-bound audience (see "For the RE peer", item 5). The RE triage classes the audience as a server send.

**Confidence.** still open (recording).

**Server.** Keep the guessed chat rules.

## P9-264: gathering tools and GATHERING_TOOLBONUS

**Answer.** Official notes:
- PN 9.5.0: "Updated the gathering speed and experience point bonuses provided by Enhanced gathering tools and added them to their descriptions (Enhanced Rare Tool 5%, Enhanced Epic Tool 7%, Enhanced Unique Tool 10%)"; Enhanced tools are made by Weapon Smithing (rare 16, epic 26, unique 36).
- PN 10.0.5: "Gathering tools that grant the Gathering Speed bonus are under development. They will be activated in the next patches."
- PN 11.0.0: the bonuses of Enhanced tools did not show in the profession window; fixed.
- PN 11.0.3: "Speed bonuses on gathering tools have been updated" (no values).

Our data (snapshot `dump_ram_GATHERING_TOOLS.jsonl` against `game_db_GATHERING_TOOLBONUS.jsonl`, joined on the item id): at grade 0 both tables give the Enhanced tools (`CanUpgradeable` 1) speed = experience = 5 (rare), 7 (epic), 10 (unique), exactly the PN 9.5.0 values. At grades 1 to 10 they differ: GATHERING_TOOLBONUS gives speed 2x the grade's base and experience the base (rare +10: 40 / 20; epic +10: 80 / 40), GATHERING_TOOLS gives the same speed but a smaller experience (rare +10: 40 / 15; epic +10: 80 / 20), and for part of the Enhanced tools GATHERING_TOOLS gives 0 / 0 at every grade above 0. The non-upgradeable tools have TOOLBONUS rows for grades 1 to 10 too, but no text says a plain tool can be upgraded (PN 9.5.0: an Enhanced tool is converted by Weapon Smithing). The item descriptions in `dump_ram_ITEMBASE.jsonl` hold only the names, so no client text states the upgraded value. No forum or web source gives it.

**Confidence.** official for the grade-0 values (both tables agree); the upgraded values stay **still open**.

**Server.** Keep K265 (1) / K269 (2) as decided. The recording "gathering with an upgraded Enhanced tool" stays needed; measuring a +N rare tool settles both columns. Side note: PN 9.5.0 gives use levels Common 1, Rare 75, Epic 80, Unique 85, while the rare tool row in GATHERING_TOOLS has `PlayerLevelMin` 60: a check for the gathering owner, not part of this row.

## P9-265: fishing columns of the FISH_* layout

**Answer.** The official "Fishing - Detaylı Balıkçılık Rehberi" (F 31235, 23 Dec 2026, Game Master account) lists per map the minimum rod, the bait, the minimum fishing level, the rod tiers, each catch with a percent and its experience, and the rod prices. Compared with the level data (snapshot `data/levels/level-actors.jsonl`, `Level1Drop` to `Level6Drop` of each fishing area, summed per level):
- **Dorion** (9 areas): the guide's percents equal `DropCount` exactly (Fishbone 40, Horse Mackerel 35, Boot 6, Blood Star 6, Mullet 5, Cushion Star 4, Seabass 4; sum 100).
- **Lunaskar and Protean kingdoms** (`L_LunaskarKingdom`, `L_LunaskarKingdomNew`, `L_ProteanKingdom`): equal exactly, sum 100.
- **Death Valley**: the guide's list equals the two `L_IsleOfConquest_Revize` areas with sum 106 (one value differs: Shrimp 15 in the guide, 14 in the data; Mystic Leviathan, Mussels and Scallops are "?" in the guide). The lists of `L_65LVLMap` and `L_DeathValleyClassic` (Swordfish, Blue Marlin, Puffer) are not in the guide.
- **Haddar and Hagard**: they differ: the guide gives Shrimp 12, Skipjack 4, Carp 4, Bluefin Tuna 3, Squid 4, Cod 2, Stingray 2, Lobster 1 (sum 94); the data gives 20, 5, 5, 5, 6, 4, 4, 2 (sum 113); Salmon, Perch, Bonito 14, Clown Fish and Flounder 3, Catfish 6, Horse Mackerel 8 agree.
- `L_ProteanKingdomNew` (21 areas) carries the Haddar / Hagard list, while `L_LunaskarKingdomNew` carries the kingdom list; the guide gives one list for both kingdoms.
- Bait per map: Dorion and kingdoms Worm, Haddar / Hagard Horse Mackerel, Death Valley Shrimp; this confirms `map_fishing_area.use_item_id` (now `guessed`).
- The guide's mapping of catch lists to rod tiers is shifted by one against our RE (`docs/phase-4/re-professions-server.md`: tier N = rod `ItemLevel` band N, each tier includes the lower ones): it puts our tier 1 under "needs better equipment" and our tier 2 under the Common rod. The RE reading of the client code outranks a guide's labels; no change.
- Not in the guide: the area type (`AreaTypeIdentity` 1 in Dorion), the catch tiers 5 and 6, the Status flag and the server id.

**Confidence.** official for `DropCount` = chance in percent (Dorion, kingdoms, Death Valley) and for the bait per map; still open for the area type, tiers 5 and 6, status and server id. Question U-B1 for Haddar / Hagard.

**Server.** Mark `map_fishing_area_fish.drop_count` as a percent weight, confirmed by the official guide for the matching maps, and `map_fishing_area.use_item_id` as confirmed. The FISH_AREA status and server id keep their recording (step 4).

## P9-266: level of the eight Sevenfold monsters

**Answer.** No level for 84001 to 84008 in the snapshot (`data/database/monster-info.jsonl` has no level field), in the patch notes (PN 11.0.0 to 16.0.x mention their respawn, defence and drops only) or on the forum (F 21636 lists the event rules and the soulstones). The client calendar `DT_EventCalender` row "Sevenfold" gives `NeedLevel` "84-85" (client text), which fits K270 (2)'s basis (the two quests at 84). PN 11.0.3 and 11.0.0: Sevenfold creatures also stand in Global Death Valley (three slots), so a Global Death Valley recording also measures them.

**Confidence.** client text for the event's level range; the monster level stays **still open**.

**Server.** Keep K270 (2) (level 88, guessed). Add "Sevenfold creatures in Global Death Valley" to the recording plan as a second way to measure them.

## P9-267: founding a clan needs level 30

**Answer.** No source. The client's ClanCreate widget texts are the price ("Create (1.000.000 gold)"), the name rule ("Between 3 and 21 letters."), "Required Level" and "Required BP to apply your clan." (the clan's join conditions, not the founder's); the `create-clan` socket payload carries `min_level` and `min_point` for the same join conditions (`docs/phase-6/re-clan.md`). The official guides F 16730 and F 16732 (31 Jan 2023) describe the create window without a founder level. Forum and web searches found nothing.

**Confidence.** still open.

**Server.** Keep K273 (1) (level 30, guessed). One cheap client check remains (see "For the RE peer", item 1).

## P9-268: Clan Bank and Clan Premium internals

**Answer.** The official texts (P9-135 above) give the access rules only. The session length (our 2 minutes), the `bType` codes, "only filled slots are listed", the refusal codes, the 30 s answer time-out and the speed-up limit have no public source.

**Confidence.** still open (recording steps 19 and 22).

**Server.** Register them as guessed now (K242 (2)); replace with the recording's values.

## P9-123: Narun Tower (zone 19000)

**Answer.**
- **No boss on floor 20.** PN 6.1.0: "Haddar, Haggard, Narun Tower, Protean Kingdom, Lunaskar Kingdom bosses have been removed". The two unused boss points of floor 20 (`.superpowers/sdd/2026-12-19-phase-4-item/progress.md` 03:45) fit this.
- **Floor gates.** The client's floor minimums (`.superpowers/sdd/ahead/p5-t5c-report.md`: 30, 35, 35, 40, 40, 40, 45, 45, 45, 50, 50, 55, 55, 55, 60, 60, 60, 65, 65 for floors 2 to 20) are client data and stay; the official thread F 3401 (a senior moderator, 2021, edited later) gives floor groups 2-4 at 35+, 5-7 at 40+, 8-10 at 45+, 11-12 at 50+, 13-15 at 55+, 16-18 at 60+, which differs at floor 2 only (35 against the client's 30). Older notes: a supply merchant with repair on floor 14 (closed beta 1.1), Lava Golem on floor 18 (1.2.0), a door on floor 7 (1.2.0).
- **The 18 monsters.** F 3401's quest lists name exactly 18 tower monsters with the minimum level of their kill quest: Cave Worm, Wild Shroom 30; Red Tail, Cobra 35; Giant Spider, Archfiend Skull 40; Void Golem, Elder Skeleton, Bladesman 45; Frost Fist, Fire Fist 50; Chupabat, Hellhound 55; Draha, Gravebane, Lava Golem 60; Devourer, Spiderwoman 65. These are quest levels, not monster levels, and from 2021.
- Teleport skills are disabled in the tower (PN 1.1.0, Turkish text); T5c already refuses them.

**Confidence.** official for "no boss"; online-guessed for the monster levels (old quest levels); stats (HP, attack, defence, drops) stay **still open**.

**Server.** Keep floor 20 without a boss. Compare the 18 guessed levels of content 0111 with the quest levels above (a monster should not be below its quest's level) and report differences; the stats keep recording step 23.

## P9-124: gathering on the official server (wear, broken-off gather, wrong tool, about 50 gathers)

**Answer.** Official: gathering tools wear and need repair, and an unrepaired tool cannot be used (PN 1.3.0); their repair cost was raised (PN 9.5.0); their durability is shown since PN 10.0.6; PN 9.5.0 also raised the wait before gathering a different material from 60 to 120 seconds and gives the use levels and NPC prices of the tools. No source gives the wear per gather, the result of a broken-off gather or of a wrong tool, or the draw of a node.

**Confidence.** official that wear exists; amounts **still open**.

**Server.** Keep the guessed wear; check that the 120-second wait before switching material is built (PN 9.5.0) if the gathering code has that rule. The row keeps recording steps 2 and 20.

## P9-140: G-P1-24, login values without meaning

**Answer.**
- **VerifyRank values** (client text): `DT_VerifyIcons` (snapshot `pak_mmo_datatables.jsonl`, `Ranking/DT_VerifyIcons`) has four rows: 0 `default` (no image), 1 `VerifiedCharacter`, 2 `VerifiedStaff`, 3 `VerifiedReseller`. RE already ties the badge to this table (`docs/phase-8/re-gm.md`: "badge `Ranking/DT_VerifyIcons` 0..3") and found that it only draws a badge (`docs/phase-4/re-player-trade.md`). That the row index equals the value is a reading; see "For the RE peer", item 2.
- **PunishmentParameters, PunishmentEndAt "no end"**: `docs/phase-8/re-gm.md` gives `PunishmentEndAt` as i32 unix time, absent = no end, and `PunishmentParameters` as text with unknown content. The official "Game Rules and Penalty System" (F 19956) lists permanent and timed penalties but no data form.

**Confidence.** client text for the VerifyRank values (0 none, 1 verified character, 2 verified staff, 3 verified reseller); the punishment parameters stay open (RE).

**Server.** Store `verify_rank` 0 to 3 with these meanings (a GM sets it); default 0. Keep sending an empty `PunishmentParameters` and 0 for "no end" until the RE answer.

## P9-188: G-P4-171, how the server rolls a rune stone's bonus

**Answer.** No official weights. F 18117 (2023) and the cost guides F 20119 / F 31118 (official) say the bonus is random from a pool set by the rune's quality, the item's quality and the item's kind, and that jewellery takes no runes ("for now", nothing later allows it), which fits the jewellery tables' weights of 0. The permanent stones' weights add up to 6300 to 8200 (`docs/phase-4/re-sets-runes.md`).

**Confidence.** official for "random from a pool" and "no runes on jewellery"; the roll is a decision. Question U-B3.

**Server.** Refuse runes on jewellery (official). The roll follows the user's answer to U-B3.

---

## For the RE peer

1. **P9-267 (clan founding level).** In `ClanCreate` (`/Game/MMO/Blueprints/UserInterface/ClanSystem/ClanCreate`), does `CreateClanEmitServer` (or the create button's handler) compare the player's level with a literal before it emits `create-clan`? And does the native `ServerCreateClan` body or the clan socket error handling carry a level constant or a "level too low" text? A literal there settles the founder level.
2. **P9-140 (VerifyRank).** Does `Set Verify Image` (trade window, nameplate, character info) index `DT_VerifyIcons` by the raw `VerifyRank` value (0 to 3), or map it first? And how does the punishment toast `GetPunishmentMessage(type, PunishmentEndAt)` treat 0 (permanent text, or a date)? What does any widget read out of `PunishmentParameters`?
3. **P9-264 (tool window).** Which table and fields does the gathering tool's tooltip and the profession window read for the speed and experience bonus (GATHERING_TOOLS by item id and grade?), and does the client compute the gather bar's duration itself (from which bonus), so that a server applying GATHERING_TOOLBONUS would run ahead of the client's bar?
4. **P9-163 (loot notice).** What does the client do on `LootNotificationMultiCast` (chat line, floating text, which text key)? If it prints the PN 4.1.0 "obtained a unique item" notice, the trigger is that rule; otherwise which RPC prints that notice.
5. **P9-189 (item in chat).** What does `Region` in `Server_UserItemShowWithRegion` hold (zone, channel, a chat region enum), and does the receiving side filter a shown item by it?

## Questions for the user

- **U-B1 (P9-265, fishing chances of Haddar and Hagard).** Resmi balıkçılık rehberi (forum 31235, 23 Ara 2026, GM hesabı) Dorion, krallıklar ve Death Valley için istemcideki `DropCount` değerlerini birebir yüzde olarak veriyor; Haddar / Hagard'da ise farklı: Shrimp 12 (istemci 20), Skipjack 4 (5), Carp 4 (5), Bluefin Tuna 3 (5), Squid 4 (6), Cod 2 (4), Stingray 2 (4), Lobster 1 (2). Seçenekler: (a) istemci değerleri kalsın, rehber sadece not edilsin; (b) Haddar / Hagard için rehberin değerleri alınsın, `verified` tarihi rehberin tarihi olsun; (c) bir Haddar balık kaydı ölçene kadar istemci değeri kalsın. **Öneri: (c)**, çünkü rehberin diğer haritaları istemciyle birebir aynı ve farkın rehberin kendi hatası olma ihtimali var; kayıt K239 kuralıyla karar verir.
- **U-B2 (P9-159, action points from kills).** Resmi liste (PN 11.0.3, 12.0.0, 14.0.0) action point kaynaklarını sayıyor: oyuncu öldürme 8, solo zindan bossu 10-20, grup zindan bossu 80-160 (partiye bölünür), Death Valley bossu 80-320 (hasara ve partiye göre), Thalgor 50 m içindekilere 250, etkinlik sonuçları; sıradan yaratık yok. Seçenekler: (a) sıradan yaratıklar 0, listedeki bosslar resmi değerleriyle, parti payı sadece yakındakilere (guessed); (b) `npc_stat.action_point` her yaratık için olduğu gibi verilsin (değerler sunucu verisi, bizde yok); (c) kayıt gelene kadar hiç verilmesin. **Öneri: (a)**.
- **U-B3 (P9-188, rune bonus roll).** Kalıcı rün taşlarının ağırlıkları 10000 yerine 6300-8200 topluyor; resmi metin sadece "havuzdan rastgele" diyor. Seçenekler: (a) ağırlıklar göreli: toplamlarına bölünür, her başarılı basışta mutlaka bir bonus gelir; (b) 10000 üzerinden: kalan pay "bonus yok" olur; (c) ağırlıklar yok sayılıp eşit şans. **Öneri: (a)**, resmi metin her rünün bir bonus aldığını anlatıyor ve başarı oranı (Common 60 % … Unique 90 %) zaten ayrı bir zar; mücevhere rün reddedilir.

## Rows still open

P9-126 (wire), P9-127 (share rule), P9-135 and P9-268 (bank session and codes), P9-141, P9-189, P9-264 (upgraded grades), P9-265 (area type, tiers 5 and 6, status, server id), P9-266, P9-267, P9-123 (stats), P9-124 (amounts), P9-140 (punishment parameters). They keep their recording steps; P9-267, P9-140, P9-163, P9-189 and P9-264 also wait for the RE answers above.
