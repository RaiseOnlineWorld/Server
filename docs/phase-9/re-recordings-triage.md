# Phase-9 Part 3 — "Recordings needed" triage (A / B / C), 2026-12-24

The 74 open "recordings needed" rows of `RE-FULL-LIST-2026-12-24.md` Part 3, each sorted into:
- **A** = solvable by a static or live read of OUR client on OUR server → solve it in the loop.
- **B** = needs official STATISTICS (drop chances, monster HP/stats, boss values, timings) → move to the
  "guessed values that need a measurement" section.
- **C** = needs an official PACKET recording (order, server-only messages, wire shapes never in the client).

Rule of thumb used: client-side struct/enum/widget/item-table/map-asset/BP-logic = A; a numeric balance value
the client never holds = B; a wire shape / message order / server-only event never present in the client = C.

## Group A — solvable from our client (static/live), solved in the loop
- **P9-125** which of the 126 new quests the Lunaskar/Protean NPCs offer — the NPC→quest map is in the client
  quest DB (`QUEST_MANAGER` / quest DTs), readable statically.
- **P9-129** death-match/snowball: the character-choice window, the preset skill bars, snowball-mode clothes/level
  — client widget + preset assets (the mode's loadout is a client data asset).
- **P9-157** `ClinetSendPlayerLevel(ID,NewPlayerLvel,NewPlayerAwakeLvel)` — the client's handler of the RPC is
  readable (what it updates), even if the trigger needs a capture.
- **P9-158** `SendMyInfo` / `SendSkillPoint` triggers — the client's handlers of both RPCs are readable.
- **P9-165** `Client_ExchangeItemRunResult.ResultCode` codes — the client switch maps codes→text (same method as
  the Fortune-Teller ExchangeResult), readable from the client bytecode.
- **P9-168** where the attack buff enters the attack (`+0x14DC`) — the traced store is in the damage body
  (Ghidra static, same impl as P9-083; our client).
- **P9-169** type-4 buff types (magic-attack / exp / gold-gain) with no input yet — the type-4 apply Blueprint on
  our client shows the consumer.
- **P9-174** `Sigil of Monster Summon` monster list — the summon's list is a client data/asset read.
- **P9-179** emote items `Kind 223` (which registration dialog) — client item data (the Kind-223 family + Effect1
  emote skill) is in our item table.
- **P9-184** ROW-Assistant refusal texts ("Auto Attack Disabled" / "Auto Attack Wait Minutes") — client string
  scan (the texts are client-side UI strings).
- **P9-185** ROW-Assistant official rules (no craft while running; stops <50% HP on PvP maps) — the client's own
  checks are readable (CharacterHelper component gates).

## Group B — needs official statistics (→ guessed-values-that-need-a-measurement)
- **P9-121** boss wait columns / `RangeAgree` / `DeBuffAgreeMode` + scripted-turn choice — server AI balance values
  (a recorded boss fight measures them).
- **P9-122** drop chances still at 0 / the 50 % placeholder — official drop-chance statistics.
- **P9-123** Narun Tower (zone 19000) 18 monsters' guessed values, floor gates, floor-20 boss — official monster
  stats.
- **P9-124** gathering: tool wear before/after, broken-off, wrong tool, ~50 gathers — official measurement.
- **P9-132** king's-title bonuses / whether the king's note is the won candidacy note — official balance values.
- **P9-140** login values without meaning (`VerifyRank`, `PunishmentParameters`, "no end" `PunishmentEndAt`) —
  need official non-zero values to learn the meaning.
- **P9-142** Death Valley arrival rotation value — official observation of the value.
- **P9-153** type-3 direct types without a model (which refuse) — needs Rise's official descriptions / values.
- **P9-155** `Superior Impact` official re-use window (0.69–0.72 s) vs our 0.45 s — official timing measurement.
- **P9-160** experience at the level cap (discard behaviour) — official measurement.
- **P9-170** monster regeneration interval (9000 ms) + `IsHPRegeneration` families — official measurement.
- **P9-171** Death Valley spawns (38 types, boss points) — official observations.
- **P9-178** shop text vs client data differences (costume %/wings) — official shop observation.
- **P9-180** damage dismount (if the official server has one) — official session.
- **P9-182** `PawnAtack` trigger reading (64 rows) — official session beside the monster.
- **P9-187** craft bonuses' source (process-speed etc.) — official (what grants them: skill/item/event).
- **P9-188** rune-stone bonus-roll weights (6300–8200 vs 10000) — official captured insertions / a decision.
- **P9-190** / **P9-192** attacking and casting while mounted (server has no rule?) — official observation.
- **P9-191** chest giving a pack of uses (the reading is guessed) — official chest opening.

## Group C — needs an official packet recording (order / server-only / never in client)
- **P9-120** `RoomType` per room in `ClientEventStartNotify` (which value the official server sends) — official
  event-start recording per room.
- **P9-126** market flows (hired merchant, stall, buy-one-from-stack, set-up/take-down, "My Orders") — official
  market-socket recording.
- **P9-127** party/trade flows (invite/refuse/accept/shared kills/leave; trade done/cancelled; party-exp rule) —
  official recording (needs a 2nd player).
- **P9-128** New-Year Santa boss placement (62018/62020 at the full hour / 23:00), bingo answer, Ayaz-Ata boss in
  Death Valley — official event observation/recording.
- **P9-130** wire numbers of the event zones / dungeon keys / castle-war zone / Svaland entry — official recording
  of each entry (server-assigned numbers).
- **P9-131** lucky-draw socket (`join`, `winners` answers) — official socket recording.
- **P9-133** `PlayerMultiSetRotation` / `multiCastSetMovementMode` in the next recording — capture-inventory on an
  official recording.
- **P9-134** protocol-matrix "to check again" rows (769) — a recording or test per row.
- **P9-135** clan bank official flows (session length / codes / pushes) — official packet recording (the enums are
  already decoded, P9-107; the live session dynamics are not).
- **P9-136** death+buffs, logout-while-dead, login-after-pause (0x11 end records, saved magic) — official recording.
- **P9-137** per-route HTTP golden samples — official observation.
- **P9-138** cape-slot s2c 0x29/0x02 after a player arrives — official recording.
- **P9-139** timed runes: the expired-rune writer — official capture before/after expiry.
- **P9-141** s2c whisper shape — official capture (never captured).
- **P9-143** zones beyond the four (numbers, level-per-zone, 0x35 values) — official observation + config.
- **P9-144** connection tests (network drop, server restart with both clients) — official observation.
- **P9-145** c2s 0x19 cast modes 3 (`BosYolla`) / 4 (`PartyId`) 7-byte forms — official capture of those casts.
- **P9-146** 0x84 HP/MP monster rows (official carries monster HP by UDP `hp`) — official capture.
- **P9-147** monster skills (`magic_1..3` NULL) — official observed monster skill.
- **P9-148** shop wire answers / refusals never captured — official capture.
- **P9-149** `deterministic_damage_matches_session_a` fixtures — a session-A recording.
- **P9-150** town-return reason 3 timing — official capture.
- **P9-151** a character saved dead (logout while dead) — official capture.
- **P9-152** teleport block (`Client_TeleportBlockStatusRep`, 0 calls) — a capture that shows it.
- **P9-154** observers of a new name/nation/race/class keeping the old — official capture (2nd player).
- **P9-156** s2c 0x25 stun records / 0x16 — official capture of a stun on a player.
- **P9-159** action points from kills (`SendClientActionPointsChange`) — official kill capture.
- **P9-161** loyalty from kills (`SendClinetLoyaltyChange`) — official kill capture.
- **P9-162** `LootError` FText sent form (G-X-01) — official capture (the FText net form is not client-resolvable).
- **P9-163** `LootNotificationMultiCast` audience — any capture of it.
- **P9-164** special box / magic loot stubs — a capture of a special box.
- **P9-167** saved-magic calls (logout with buffs, login after pause) — official recording.
- **P9-172** monster sleep record (type-7 lock) — an official Sleep/Lullaby on a monster.
- **P9-173** placed actors refused until a record exists — an official placed skill (Aura / Shocking Footsteps).
- **P9-175** the frozen HTTP fixture (lost inputs) — a new capture.
- **P9-176** ranged montage lists not sent — official ranged-monster swing observation.
- **P9-177** upgrade captcha / rare-result announcement — a capture.
- **P9-183** a running ROW Assistant never captured — official capture (premium other than Elite).
- **P9-186** observers of a name/job/gender change — official capture (2nd player).
- **P9-189** who gets an item shown in chat (audience) — a capture with two clients.
- **P9-193** death telling the client the end of a buff (s2c 0x11) — an official death capture.
- **P9-194** `TownForce` on death with the assistant on — a second official death capture.

## Counts
A = 11 (P9-125, 129, 157, 158, 165, 168, 169, 174, 179, 184, 185) — solved/solvable from our client.
B = 19 — move to "guessed values that need a measurement".
C = 44 — keep as official-recording rows.

The A rows are picked up in the Part-2 static pass (our-client reads). B and C are not solvable without the
official server and are listed here with their one-line reason, as requested.
