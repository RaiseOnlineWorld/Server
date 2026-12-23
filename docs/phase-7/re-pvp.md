# Phase 7 — PvP: command-mode duel, castle war, special skill area (full per-record pass)

Static kismet + ufunction map. No PII.

## Command-mode duel (1v1 "command mode")
Client events (`MMOPlayerCharacter`/controller): `OnClinetCommandModeIsAgree` (accept), `OnClinetCommandModeCancel`, `OnClinetCommandModeStop`; the trade RE also found `ClinetCommandModeIsAgree`/`ServerCommandModeIsAgree` + `ClinetCommandModePvpTradeOkey`/`ServerCommandModePvpTradeOkey` (the command-mode PvP+trade handshake). So a command-mode duel is proposed → agreed (`ServerCommandModeIsAgree`) → started; cancel/stop end it. The duel shares the Exchange/agree plumbing (see re-player-trade.md, `TradeType 1 PvP`).

## Castle war
- **`OnCastleDefenseWarStatusUpdate`** (controller Event) — the castle-defence-war status push (phase/score/timer). Runs in an `MMOEventRoom` with `OnSetDefenceTimer` + `OnAllowDeathMatchAttack`.
- Map `L_CastleDefenceWar`.

## Special skill area (G-P3-34)
- **`BP_SpecialSkillArea_C`** in `L_CastleDefenceWar` — its spline defines the special-skill zone. **To extract:** read the actor's `SplineComponent` points live (or from the cooked `L_CastleDefenceWar` level asset). Foundational: the area is a spline-bounded region in the castle-war map; the point list is the deliverable for the full pass (live `read_class`/spline read, or the level asset).

## Anger gauge
- Flagged: the "anger gauge" (a PvP rage meter) — not located by name in this pass; search the PvP/combat BPs next pass.

## Full per-record pass (2026-12-21)

### Command-mode duel = UE RPCs (not a TCP opcode) — catalog `builds/2026-12-04/udp/rpcs.toml`
The 1v1 command-mode duel rides **`PlayerControllerNative` UE RPCs** (UDP replication; field indices in the `MMOPlayerController_C` class net cache), not a zone TCP opcode:
- s2c: `ClinetCommandModeStart`, `ClinetCommandModeIsAgree`, `ClinetCommandModeCancel`, `ClinetCommandModeStop`, `ClinetCommandModePvpTradeOkey`, `ClinetPvPCommandModeStartBeginUI`.
- c2s counterparts: `ServerCommandModeIsAgree`, `ServerCommandModePvpTradeOkey` (the propose/agree handshake; shares the Exchange/agree plumbing with trade — `TradeType 1 = PvP`, see `re-player-trade`).
**Order:** propose → `ClinetCommandModeIsAgree` popup → both `ServerCommandModeIsAgree` → `ClinetPvPCommandModeStartBeginUI` + `ClinetCommandModeStart` → duel; `ClinetCommandModeCancel`/`Stop` end it. So "propose/agree/stop" are these RPCs, carried by UE replication (the client checks are the Exchange agree gates: both parties agree, not already in a duel/trade).

### Castle war = `MMOEventRoom` + the event score/timer records
`OnCastleDefenseWarStatusUpdate` (controller Event) pushes the war status (phase/score/timer); the war runs as an `MMOEventRoom` with `OnSetDefenceTimer` (defence timer) + `OnAllowDeathMatchAttack` (attack-enable gate), and the two-team score is the TCP **`event_score_update(event_id, team_a_score, team_b_score)`** (see `re-events`). Map `L_CastleDefenceWar`. The `OnCastleDefenseWarStatusUpdate` payload is a BP-event thunk (shared dispatch) → struct fields flagged for a capture/live read.

### Special skill area (G-P3-34)
`BP_SpecialSkillArea_C` in `L_CastleDefenceWar` is a spline-bounded zone; its `SplineComponent` point list is the deliverable. The cooked `L_CastleDefenceWar` level is in `pakunpack` but its format is not readable by the kismet tool; the point list needs a **live `read_class` of the actor's spline** (when the client is on that map) or a CUE4Parse read of the level asset. Flagged.

### Anger gauge
Not found by name in the catalog or the BPs this pass (no `anger`/`rage` opcode or RPC). Either a client-local meter driven by combat, or server-side; flag for a targeted search of the PvP/combat BPs.

### Live / capture needs
- `OnCastleDefenseWarStatusUpdate` struct fields (phase/score/timer) — BP-event thunk; capture/live read.
- The `BP_SpecialSkillArea_C` spline points — live `read_class`/CUE4Parse of `L_CastleDefenceWar`.
- The anger-gauge source + wire (targeted BP search).

## Resolved 2026-12-22 — castle-war status record (from A11/item-12, `docs/phase-4/re-rpc-enums.md`)
`OnCastleDefenseWarStatusUpdate` / `Client_CastleDefenseWarStatusUpdate` (`PlayerControllerNative` @0x7FE8DE522438 / @0x7FE8DE51EA78) params decoded via live `read_functions`: **`NewStatement: ECastleDefenseWarStatement(byte)`, `NextDate: DateTime(Int64 Ticks)`, `OwnerClanName: FString`**. The enum (`/Script/RiseOnline/ECastleDefenseWarStatement`, live): WaitingEventTime 0, WaitingStart 1, Started 2, WaitingPrepare 3, Running 4, Paused 5, WaitingUnpause 6, Unpause 7, Finished 8, WatitingKickOut 9, Completed 10, WaitingNextEvent 11. So a castle-war status push = (war phase, next-phase timestamp, owning clan name). **Closes the "OnCastleDefenseWarStatusUpdate struct fields" gap.** (Still open: `BP_SpecialSkillArea_C` spline points = CUE4Parse of `L_CastleDefenceWar`; anger-gauge wire.) PK rewards: `EPlayerSolaceCoinRewardType` {…PlayerKillReward 14, MonsterKillReward 15, EventWin/Lose/Draw 11/12/13…} (re-rpc-enums).

## CORRECTION 2026-12-22 — the anger gauge IS a named record
Earlier "not found by name" was wrong. **`ClinetUpdateAngerGauge`** @0x14551A8E0 (`MMO_Native_Player`, s2c) pushes the anger-gauge value; **`GetAngerGauge`** @0x145523F50 reads it locally. So the anger gauge is server-driven via `ClinetUpdateAngerGauge` (not a UI-only or unnamed value). Its exact param (the gauge value / max) needs a live `read_functions` of `ClinetUpdateAngerGauge`, but the record is identified. (Supersedes the "anger-gauge not found / targeted BP search" open item.)
