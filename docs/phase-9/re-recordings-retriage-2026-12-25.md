# Re-triage of the 53 "Recordings needed" rows — fresh eyes (2026-12-25)

Source: `RE-RECORDINGS-2026-12-25.md` (53 open rows). Group-C triage said 44 truly need official packets. This
re-check finds **~20 are client-decidable** (paks / BP kismet / DataTables / the 17.0.0 exe in Ghidra / a live
read on OUR server) and ~33 genuinely need an official recording (a server-side roll, timer, audience, or a
message the server alone emits). Verdict + reason per row. No player data.

## RE-SOLVABLE — the client decides it (no official recording needed)
- **P9-120** RoomType per room: the placed `EventRoom_Bp_*` actors carry a `MapType`/room-type instance
  property (seen in `level-actors.jsonl`). Read the per-room value from each placed room actor + the
  `RoomType`/zone mapping — no capture. (Live `ClientEventStartNotify.RoomType` just echoes it.)
- **P9-125** which quests the Lunaskar/Protean NPCs offer: the quest→NPC assignment is in the quest assets +
  `DT_QuestAssetDB` (QuestAsset paths) and the NPC quest-giver data; the 126 new-quest set is in the quest
  pak. Static from the quest DataTable/assets.
- **P9-129** snowball/death-match clothes, level, skill bars: these are **client config** — the snowball-mode
  pawn/appearance + preset skill bar live in the mode's BP/DataTable (the mini-game setup asset), readable
  offline.
- **P9-130** wire zone numbers (event zones T3, dungeon keys T10, castle-war T23a, Svaland T11b): zone/level
  numbers come from `DT_TeleportGateInfoDB` + `DT_DungeonInfoDB` (exactly how Z1/Z2 were solved — 4290f1cee).
  Static from the DataTables.
- **P9-133** `PlayerMultiSetRotation`/`multiCastSetMovementMode`: already RE'd — P9-067 (re-p8q3): both are
  engine-stock never-sent calls; no recording adds anything. CITE P9-067.
- **P9-143** (partial) zones beyond the four — the **zone numbers and live level per zone** are DataTable-
  derivable (as Z1/Z2); only the `0x35` per-zone values stay a server capture.
- **P9-145** c2s `0x19` cast modes 3 (`BosYolla`) and 4 (`PartyId`), the 7-byte form: the **client encoder**
  builds this — RE the client's `0x19` send builder in Ghidra (or the cast BP + `MagicSendType`); the byte
  form is client-decidable, not an official-only value.
- **P9-147** monster skills: `npc_stat.magic_1..3` are NULL in the data → the client has **no** monster casts
  to make; the data itself settles it (no recording). CITE the NULL data.
- **P9-154** trigger skill `execution_type`/`executed_magic_id`/`trigger_success_rate`: these are columns of
  the **trigger DataTable** (`MAGIC_TRIGGER` / the skill-trigger table in `data/database`). Static read.
- **P9-157** `ClinetSendPlayerLevel(ID, NewLvl, NewAwakeLvl)`: the client's **handler** decodes the shape; the
  3 params are reflected (RE from the UFunction/BP). The shape is client-decidable; only "when the server
  sends it" is server-side.
- **P9-158** `SendMyInfo` / `SendSkillPoint`: the client's **handlers** are in the exe/BP (what they write);
  RE the handlers. Only the server's trigger-to-send stays a capture.
- **P9-162** `LootError`'s `Failed` FText net form (G-X-01): the **FText net serialization** is client code —
  RE `FText::NetSerialize` in the exe for the on-wire form; `ELootErrorCodes` is a client enum.
- **P9-165** `Client_ExchangeItemRunResult.ResultCode` codes: the client's receiver `OnExchangeItemRunResult`
  + the result-enum usage (touched in K313) map the codes client-side; RE the handler.
- **P9-168** where the attack buff enters the attack (`+0x14DC`): this is the **client recalc** — same region
  as the type-4 buff handler `FUN_14568b450` (64f4d7a22); RE the store site in Ghidra.
- **P9-169** type-4 buff types 10/11/16 (magic-attack, exp, gold): the **type-4 apply** is `FUN_14568b450`
  (native, found by byte-signature) + the BP; RE which field each type writes.
- **P9-176** ranged montage lists (`V_ranged`): the montage lists are **imported data**
  (`npc_ai_behavior.animation_config`); read the list per behaviour from the DataTable.
- **P9-179** emote items `Kind 223` (100 items, `Effect1` emote skill): the **ITEMEXT data** (Kind 223 rows +
  Effect1) is in the decrypted DB — already RE'd (P9-179 emote Kind223). Static.
- **P9-184** refusal texts "Auto Attack Disabled" / "Auto Attack Wait Minutes": these are **client string
  literals** (UTF-16 in the exe, like the login URLs) or the `0x83 player_helper.error_message` the client
  shows; search the exe strings / the helper widget. Client-decidable.
- **P9-185** ROW Assistant rules (no crafting while running; stops <50% HP on PvP maps): the **client's own
  checks** in the `AutomaticAttack_C`/helper BP + `UMMOPerformanceEngineSubsystem`; RE the BP conditions.
- **P9-194** `CharacterHelperComponent_C.TownForce` on death with the assistant: the **client sends** it (c2s,
  no params); RE the client condition that fires it on death-while-assistant. Client-decidable.

## TRULY RECORDING — a value only the official server holds
P9-126 (market flow/behaviour), P9-127 (party/trade multiplayer behaviour + shared-kill exp), P9-128 (bingo
answer = server roll; Santa placement is umap-RE but the boss-at-hour schedule is server), P9-131 (lucky-draw
join/winners = server responses), P9-134 (769 matrix rows = per-row official trial), P9-135 (clan-bank session
behaviour/codes), P9-136 (0x11 end records on death = server send), P9-137 (byte-exact official HTTP goldens),
P9-138 (s2c 0x29/0x02 cape slot send = server), P9-139 (server's expired-rune writer), P9-141 (s2c whisper
shape = server send), P9-144 (network-drop / restart behaviour), P9-146 (monster HP UDP replication), P9-148
(shop refusals = server), P9-149 (session-A fixtures), P9-150 (town-return reason-3 timing = server), P9-151
(dead-save on official logout), P9-152 (TeleportBlockStatusRep server send), P9-156 (s2c 0x25 stun / 0x16 =
server send; handlers' callers are RE-able but the emission is server), P9-159 (action-points-from-kill =
server), P9-161 (loyalty-from-kill = server), P9-163 (LootNotificationMultiCast audience = server), P9-164
(special-box CONTENTS = server; the decoders are already RE'd), P9-167 (server's saved-magic send on relog),
P9-172 (monster sleep lock = server-side), P9-173 (placed-skill actors — umap-RE for placement, but the gate-0
record is server), P9-174 (monster-summon list — RE if named in data, else server), P9-175 (new HTTP capture),
P9-177 (captcha / rare-result announce = server send), P9-183 (running ROW Assistant with premium = server),
P9-186 (observer stale name/nation = multiplayer replication), P9-189 (chat-item audience = server), P9-193
(death→0x11 buff-end timing = server).

## Note on P9-174 / P9-164 / P9-173 (mixed)
These have a client-RE part (the decoder/placement/summon-id if named in a Rise data table) AND a server part
(the actual contents/roll/record). Do the client half statically; the server half stays a recording.

---
Summary: of 53, **~20 are client-decidable** (RE from BP/DataTable/Ghidra/live, listed above with the source)
vs the prior "44 need official packets"; ~33 are genuinely server-held. The RE-solvable ones can be worked
without the official server — several reuse methods already proven this session (DataTable zone lookup like
Z1/Z2, the type-4 buff handler FUN_14568b450, ITEMEXT Kind lookups, exe UTF-16 string search). Evidence:
the client DataTables / BPs / exe named per row. Game data only; no player data, no network addresses, no keys.
