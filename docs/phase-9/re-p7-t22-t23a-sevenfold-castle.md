# Phase 7 T22 (Sevenfold) + T23a (Castle Defense War) — BP mechanism (2026-12-26)

From a kismet (BP bytecode) decompile of the 17.0.1 PAKs (cue4parse-export). Structure/wiring recovered;
exact values (HP numbers, socket event strings) are noted open. Both are "replicated-HP
server-authoritative object + a trigger" designs.

## T22 — Sevenfold monument + gate
- **BP_SevenfoldMonument** (the monument, placed in `L_SevenFold.umap`): a **replicated-HP actor** —
  fields Hp/MaxHp with `OnRep_HP` + `CustomOnRepHp` (client callbacks), `OnDeathServer` (server-authoritative
  death), `OnPawnRecvSocketInfo` (its event state is fed from the **Socket.IO** layer, `SevenFoldEvent`),
  `ReceiveTick`/`UpdateCallback`. **How a hit reaches the server:** the monument is a normal combat target
  with server-side HP — a player's attack lowers HP on the server, which replicates via OnRep_HP and, at 0,
  runs OnDeathServer; the event lifecycle (open/close/score) rides the socket layer, not a dedicated RPC.
- **BP_SevenFoldGate**: a clickable (`LeftClick`/`RightClick`, `CloseGate`, `StopMoveLock`) that on use sends
  **`SevenFoldGateRequest`** over the **socket** layer, then `LoadGatePlayerTown` / `SetPlayerTownIndex` —
  i.e. the gate returns the player to their town.
- Open: the monument's HP value (server/DataTable), the `SevenFoldGateRequest` socket event name + args.

## T23a — Castle Defense War: crystal, doors, levers, entry
- **BP_CastleDefenseWarCrystal** (the objective crystal): **replicated-HP server-authoritative destructible**
  — `OnRep_HP`/`CustomOnRepHp`, `OnDeathServer`, `GetRespawnServerTransform` (server respawn point),
  `OnPawnRecvSocketInfo` (socket-fed). Destroyed by combat HP, same path as the monument.
- **BP_CastleDefenseWarInteractableDoor**: BOTH a destructible (HP, OnRep_HP/CustomOnRepHp, OnDeathServer)
  AND a **lever-openable door** — `OnRep_DoorStatus` (Open/Close), `DoorControlSet`/`DoorStateChange`/
  `DoorOpenAnim`/`KopruOpenAnimPlay` (door & bridge open), `ObjecTringerServer`/`ObjectTringerLocal` (the
  server/local object trigger), `ItemBoxServer`/`ItemBoxLocal` (reward box), `TringerMonsterArea` (spawns
  a monster area), `ForceSpawnActor`.
- **BP_CastleDefenseWarInteractableDoorLever**: activated by a **box overlap** (ComponentBeginOverlap) and
  the **F key** (`InpActEvt_F_...`); `ExecuteUbergraph` calls the **server** → flips the door's
  `OnRep_DoorStatus`.
- **How a player enters:** step onto / stand at a lever's box and press **F** → the lever's server call
  opens the linked door (OnRep_DoorStatus → Open); the crystal is the destructible objective behind it.
  Hits/interactions reach the server two ways: server-authoritative **HP** for the crystal/door (combat),
  and the lever's **server object-trigger** (`ObjecTringerServer`) for the open/close.
- Open: the crystal/door HP values, the wire form of `ObjecTringerServer` (is it a zone RPC or socket),
  and the structure-points record (ties to T15, s2c 0x84).

## Status
Mechanism RESOLVED for both: replicated-HP server-authoritative objects (OnRep_HP + OnDeathServer), socket
event state, and the castle's lever→server→OnRep_DoorStatus door entry. Open = the concrete HP values and
the exact server-trigger / socket-request wire forms (a capture of a Sevenfold or Castle session, or the
server DataTable, settles those).
