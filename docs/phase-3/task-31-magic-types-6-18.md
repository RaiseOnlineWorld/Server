# Task 31 — magic types 6, 7, 8, 9, 18 (+ type-5 additions): client BP/native pass

Static RE (Ghidra on the client), 2026-12-14. Placeholders for names; the user's character is "the observation Priest".

**Method note / headline:** types 3 and 4 have dedicated BP `MagicType3*`/`MagicType4*` events (the pure relays of `formulas-blueprint-magic.md`). **Types 6, 7, 8, 9 and 18 have NO `MagicTypeN` BP event at all** — the only `MagicType*` events in the client are `MagicType3*` and `MagicType4*`. So these types are not "relay events"; their client handling (where any exists) is through specific native functions and server-driven records, detailed below. Several share the engine's 0-script stub `0x1416C3720` (the same "no native body" sink used by the type-3/4/5 relays) — those do nothing natively and only replay what the server sends.

## Type 8 — warp (`warp_type` 20 / 25 / 26 / 30)
- **The client does NOT compute or send a destination.** `MMO_Native_Player.Warp` and `GetWarpLocationEvent` are BP events mapped to the shared 0-script stub `0x1416C3720` — no native body. There is **no `warp_type` branching on the client**; all four (20 forward, 25 jump-to-friend, 26 swap-with-target, 30 step-back) are computed server-side and the client just applies the resulting position.
- **`BlinkStart`** (native body `MMONativePlayer_BlinkStart_body` @0x14577BF80) is the client-side blink **state** start, not a destination calc: it sets the blink-state byte `+0xED6` (1, or 4 for the gated variant), stamps a blink end-time `self[0x1DC] = now(DAT_14c48d3b8) + const`, **removes stealth** (calls `RemoveStealth`), and fires the blink anim via `vtable+0x1020(self, 3, 4)`.
- **Which record carries the result:** a server-sent movement/position record (the ordinary `0x02` position broadcast / a teleport-finish record). The client originates no point; `TeleportFinishServer`/`TeleportFinishWait` (BP) wait on the server.

## Type 9 — stealth (states 1 Vanish, 2 Camouflage, 4 Sharp Eye, 5 Invisible Curtain)
- **Entering** stealth is server-driven: `OnInitializeStealth` is a BP event on the shared stub `0x1416C3720` (no native body) — the client sets its own stealth-state byte **`+0xEDC`** from the relayed state; it does not decide stealth itself. For **other** actors the visibility toggle is the s2c **`0x84 actor_invisibility_update`** record (MAGIC_TYPE9; per `official-session-mining.md` §9) — the client hides/shows that actor on receipt. (It is **not** a `0x09` `PlayerAbnormalType` byte for the visibility itself.)
- **`RemoveStealth`** (native body `MMONativePlayer_RemoveStealth_body` @0x1457AC6F0) is the client-side teardown: it clears `+0xEDC`, restores `+0x15C8 = 100` / `+0x15D0 = 0`, notifies via `FUN_1457B2B00(self, 5)`, and un-hides via `FUN_1457AC530(self, priorType)`.
- **Does the client break its own stealth client-side?** **Yes, on damage and on blink.** `HpChange` @0x1457A61B0 calls `RemoveStealth` on the relevant HP-change path, and `BlinkStart` calls it — both client-side, no server round-trip needed to drop stealth. (A **move**-triggered break was **not** found in the decompiled paths — flag; movement-break may be server-driven or in a path not yet read.) All four states share the one `+0xEDC` client flag.

## Type 7 — taunt and sleep
- **Taunt: no client logic.** No `MagicType7` event and no taunt/provoke native on the player.
- **Sleep: NPC-side, server-driven.** `BP_NPC_Base_C.OnNpcSleep` (shared stub) + `OnRep_IsNpcSleep` (a replicated bool on the NPC) — the server sets the NPC's sleep state and replicates it; the client plays the NPC sleep anim/state in BP. No player-facing sleep lock/icon in the native client (any icon would be a BP/UMG reaction to the replicated state, not combat logic).

## Type 6
- **No client logic.** No `MagicType6` event and no dedicated native; it rides the generic buff/effect apply (server-authoritative) if anything.

## Type 18 (per kind)
No `MagicType18` event. By kind:
- **kind 1 — placed actor:** server-spawned via the normal **s2c `0x03` ActorSpawn** path; the client does not spawn it locally — it appears as an ordinary replicated actor.
- **kind 4 — emote:** social, not combat: `SocialSystemComponent_C.Command_Emote` / `Server_EmoteMessage` / `ShowEmoteActions` (BP) — an emote command + animation.
- **kind 5 — dash:** a client movement, server-driven position; the client plays the dash through the blink/move state path (no dedicated type-18 dash native beyond that — flag).
- **kind 10 — monster summon:** server-spawned monster via **s2c `0x03` ActorSpawn**; the client does not summon locally.
- So type 18 is server-driven spawns + a social emote; no combat client logic.

## Type 5 — additions (kind 7 cure)
- **No client-side "negative-effect" filter.** There is no client function that classifies which effects are negative for a cure; `MMO_Native_Player.OnClearMagicTrigger` clears the magic the server's cure record names — the "which effects count as negative" decision is **server-side**. The client just removes what it is told.
- **Stone item `379006000`:** not located in the extracted item tables I checked (`data/csv/*`, `dt-runtime-json` ItemTable/SET_ITEM) — flag; it may be in a table not in those extracts, or need the full item DB. No special client handling keyed on that id was found.

## Summary
| type | client logic? | key function / record |
|---|---|---|
| 6 | none | — (server-driven) |
| 7 taunt | none | — |
| 7 sleep | NPC replicated state | `OnNpcSleep` / `OnRep_IsNpcSleep` (server drives) |
| 8 warp | state/anim only, **no destination calc** | `BlinkStart` @0x14577BF80 (state); `Warp`/`GetWarpLocationEvent` = shared stub; result via server 0x02/teleport-finish |
| 9 stealth | **client state + client break** | enter = `OnInitializeStealth` relay + `+0xEDC`; others via s2c `0x84`; break via `RemoveStealth` @0x1457AC6F0 on damage/blink |
| 18 | server spawns + social emote | kinds 1/10 = `0x03` ActorSpawn; kind 4 = `Command_Emote`; kind 5 = blink/move path |
| 5 cure | none (server decides negatives) | `OnClearMagicTrigger` |
