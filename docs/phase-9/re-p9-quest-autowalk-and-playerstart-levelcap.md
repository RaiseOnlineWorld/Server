# Quest auto-walk "No slot found" + MMOPlayerStart.PlayerLevelCap spawn rule (2026-12-25)

Two rows from the dev-quests investigation (peer's dev-quests-2026-12-25.md / c894622e1). Static:
cue4parse Kismet (Ingame_1701) of the quest + game-mode BPs, plus the Ingame_1701 dump + SDK-17 header.

## Row 1 — "No slot found" (Quest_Dialog "Go to Quest Zone" auto-walk)

Flow: the button → **`Quest_Dialog_C.QuestLocation`** → **`GameFunctionLibrary_C.GetQuestNpcLocation(
SlotName:FString, LocPlayer:Actor, __WorldContext, IsSucces:bool[out], Location:Vector[out])`** → branch
on `IsSucces`; the false branch prints **"No slot found"** (the only two occurrences of that string, both
on the not-found branch).

- **What string GetQuestNpcLocation gets for an empty slot list:** the quest's `SlotName` array is read
  and its element fed in; with `SlotName=[]` (Welcome 344) the BP array-get yields an **empty `FString`
  `""`** (UE returns the default for an out-of-range/empty Get, no crash). It does **not** fall back to
  the quest target's display name — "[Quest] Agatha" is never what GetQuestNpcLocation searches.
- **Which actor it looks for:** a **placed spawner "slot" actor matched by its slot-name string** — i.e.
  the `SlotName` is the match key against level slot actors; the function returns that slot's world
  `Location`. It is **not** an NPC-by-display-name lookup and **not** a replicated-NPC lookup. (Its body
  lives in the `GameFunctionLibrary_C` BP function library; the exact slot-actor class + the property it
  matches on, SlotName-vs-Tag, is the one residual — that library's bytecode did not decompile in this
  kismet pass, so the class name is unconfirmed, but the param-level contract is clear: match by the
  SlotName string.)
- **When "No slot found" shows:** whenever `GetQuestNpcLocation` returns `IsSucces=false`, i.e. no slot
  actor in the current level matches `SlotName`. For an **empty** `SlotName` this is **always** (nothing
  is named `""`), which is exactly the Welcome-344 case.
- **Fix implication (not an NPC-replication fix):** the auto-walk is driven off the **quest's SlotName
  data + a placed, matching slot actor in the target level** — give the quest a non-empty `SlotName` that
  matches a spawner slot where "[Quest] Agatha" stands. You do **not** need to set a replicated NPC name
  or tag; the search is slot-name → slot actor, not NPC → actor.

## Row 2 — MMOPlayerStart.PlayerLevelCap (@0x2E8) and the spawn choice

Confirmed in SDK-17: `MMOPlayerStart.PlayerLevelCap : int32 @0x02E8`; the game state holds
`TArray<MMOPlayerStart*> LevelTowns @0x470` and a per-player `PlayerTown @0x48`; the team modes add
`TeamA/BSecondaryPoint` + `TeamPointClass`.

**BP side (readable) does NOT use PlayerLevelCap.** `MMOGame_C.FindPlayerStart` casts the controller to
the player controller, derives a byte (a nation/zone value via `GetValidValue`→`Conv_IntToByte`), calls
`GetZoneTownSpot`, and if the returned `TownActor` `IsValid` returns it as the PlayerStart; else it falls
through to the native `FindPlayerStart` (super) with an `IncomingName`. `GetZoneTownSpot` /
`GetZoneTownPosition` **loop over the town array and match on `.Nation` (`EqualEqual_ByteByte`)**,
returning the matching entry's `TownActor` (spawn) or `ZoneTown.RespawnPoint` transform (respawn). There
is **no `PlayerLevelCap` read, no level comparison** anywhere on the BP player-start path — selection is
purely by **Nation**.

**So PlayerLevelCap is read by native code, not the BP.** The dump confirms native `ChoosePlayerStart`
and `RestartPlayer`. The level-cap spawn rule (the castle-town points carrying 25 vs a level-30 player)
is therefore a **native/server decision** — the BP only resolves the Nation-matched town; the cap gate
that picks which town/point a given level may use is applied in native `ChoosePlayerStart` /
`RestartPlayer` (and the server's town assignment). 

- **Which code reads it:** native `ChoosePlayerStart` (spawn choice at creation), native `RestartPlayer`
  (respawn), and the town-return path — all native; the BP override defers to them when its Nation-match
  yields no valid TownActor.
- **Below/above the cap:** not statically decompiled here — it is the Ghidra-gated native body. The BP
  evidence only proves the cap is **not** enforced client-side in the game-mode BP; the 25-vs-30 behavior
  (whether PlayerLevelCap is a ceiling that excludes higher-level players from that point, or a band
  selector) is decided in the native `ChoosePlayerStart`/town-assignment, which needs a focused decompile
  of the 17.0.0 unpacked exe (the exe is not currently loaded in Ghidra; this is the standing Ghidra wall).

## Status
Row 1 answered (slot-actor-by-slotname; empty SlotName → "" → always "No slot found"; not an NPC/
replicated-NPC lookup; residual = the slot-actor class name from the library body). Row 2: BP side
resolved (Nation-based town selection, no level-cap read); PlayerLevelCap is native
(ChoosePlayerStart/RestartPlayer) — below/above-cap rule is Ghidra-gated (exe not loaded).
