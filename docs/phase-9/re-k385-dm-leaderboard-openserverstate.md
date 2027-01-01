# K385 follow-up — Update_DM_LeaderBoard + ClinetOpenServerState (2026-12-27)

Two of the "in catalog, not implemented, now seen" records K385 surfaced in the 12-25/26 sessions. Both are
BP-defined, so resolved from the bulk bp-dump (no capture value-decode needed).

## `MMOPlayerState_C.Update_DM_LeaderBoard` (s2c)
`FUNC_NetClient | NetReliable`. Params:
- `IsEventFinished` : bool — true on the final update when the DeathMatch event ends (else a live refresh).
- **`LeaderBoard` : `TArray<LeaderBoard>`** — the ranked entries. `LeaderBoard` (SDK, 0x30):
  `{ int32 Kills; int32 Deaths; int32 BattlePoints; FString RealPlayerName; int32 PlayerId;
  ClassRace PlayerClass; Nation PlayerNation; int32 ClanID }`.

Seen **471×** during the DeathMatch event (12-25 `official-20261225-180854`, 19:05–19:19, 512–6463 B) — a
continuous leaderboard refresh; the size grows with the entry count as players accumulate kills. It is the
DM scoreboard feed: each entry is a player's K/D, battle points, name, id, class, nation, clan.

## `MMOPlayerController_C.OnClinetOpenServerState` (s2c)
`FUNC_Event` (BlueprintEvent). Params:
- `NewTrunIndex` : int — the current turn/round index of the server-state (e.g. an event's round).
- `NewRegisterMapName` : FString — the registered map / event name.
- `PlayerCount` : int — the registered player count.

→ opens/refreshes the server-state (event registration) window: which round, which map, how many registered.
Seen 1× (211 B) in the 12-26 session. Phase 9 can build both from the shapes above; no recording needed.
