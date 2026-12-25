# Recordings re-triage — recalibration after verification (2026-12-25)

Honest correction to `re-recordings-retriage-2026-12-25.md` (1ef526156). On actually reading the client data,
four rows I marked RE-SOLVABLE are weaker — the value is not in the obvious client table/strings, so they lean
back toward recording (or need a deeper, uncertain parse). The confirmed RE wins stand. No player data.

## Recalibrated (weaker than first triaged)
- **P9-120** RoomType per room: the placed `EventRoom_Bp_*` actors **do NOT carry a RoomType/MapType instance
  property** (checked level-actors.jsonl — no such value on the placed rooms). The `RoomType` enum IS known
  (`{None0, ClanvsClan, Dungeon, Event, PartyvsParty, PvP}`), but which value each room's `ClientEventStart
  Notify` sends is the **server's choice** (or an `EventRoom_Bp` class default, not an instance override). ⇒
  leans RECORDING; a one-event-start capture per room settles it, unless the per-class CDO default encodes it
  (a BP-default read — the only remaining client angle).
- **P9-176** ranged montage lists (`V_ranged`): there is **no NPC-AI-behaviour / animation-config table in the
  client DataTables** (`monster-info` has only skill delays). The montage *assets* are in the paks, but the
  per-behaviour *list* (`npc_ai_behavior.animation_config`) is **server-side data**, not shipped to the client.
  ⇒ stays RECORDING (the ranged swing in an official session), as originally triaged.
- **P9-184** refusal texts ("Auto Attack Disabled" / "Auto Attack Wait Minutes"): **not** client string
  literals — no wide "Auto Attack" string in the exe. The 0x83 `player_helper.error_message` is **server-sent**
  (empty → the client shows its own "Start Player AI"/"Stop Player AI"). So the refusal text is the server's
  `error_message`. ⇒ leans RECORDING (the official `error_message` on a channel/time refusal).
- **P9-125** which quests the Lunaskar/Protean NPCs offer: there is **no direct quest-giver→NPC table**; the
  assignment is distributed across the quest *assets* (each quest's trigger NPC). Resolvable only by parsing
  the 126 new quest assets for their giver NPC — a deeper, uncertain parse, not a single DataTable lookup. ⇒
  RE-POSSIBLE but costly; a step-15 recording is the cheaper settle.

## Confirmed RE wins (unchanged, batch1 a8699d461)
P9-154 (MAGIC_TRIGGER columns), P9-179 (Kind 223 = 100 emote items, Effect1 skill), P9-147 (no monster magic
in client data), P9-133 (=P9-067), P9-130 (partial: Svaland 8500 + dungeon zones). These are solid.

## Still to verify (handler/encoder/BP — need per-row Ghidra/BP, not a quick lookup)
P9-145 (client 0x19 encoder for cast modes 3/4), P9-157/158 (client handlers of ClinetSendPlayerLevel/
SendMyInfo/SendSkillPoint), P9-162 (FText::NetSerialize form), P9-165 (OnExchangeItemRunResult codes),
P9-168/169 (type-4 buff types via `FUN_14568b450`), P9-129/185/194 (mini-game config + helper BP checks +
TownForce trigger). These remain genuinely client-side but each needs a targeted decompile/BP read, done next.

⇒ **Revised count:** solidly client-decidable ≈ **12-14** (the confirmed data wins + the handler/encoder/BP
rows that are genuinely in client code), not ~20; P9-120/176/184 move back to recording, P9-125 is costly-RE.
The honest reason per row is recorded so the server-only ones aren't chased in the client.

---
Recalibration: P9-120 (server/BP-default RoomType, leans recording), P9-176 (server AI config, recording),
P9-184 (server error_message, recording), P9-125 (quest-asset parse, costly). Confirmed RE: P9-154/179/147/133
/130-partial. Handler/encoder/BP rows pending per-row Ghidra/BP. Evidence: level-actors.jsonl, exe string
search, monster-info, 0x83 catalog. Game data only; no player data, no network addresses, no keys.
