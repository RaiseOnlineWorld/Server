# P9-341 — ServerUpdateLevelVisibility IS acked (engine pair) (2026-12-25)

P9-341 / U3. Whether the official server acks `ServerUpdateLevelVisibility` (57 calls/session on the dev
server) or ignores it. **Corrects an earlier triage that said "no ack".** From the 17.0.0 catalog
(`udp/rpcs/mmo_player_controller_c.toml`) — these are engine-stock `APlayerController` RPCs. No player data.

## The engine pair (the server DOES ack)
- **c2s** `ServerUpdateLevelVisibility { LevelVisibility: UpdateLevelVisibilityLevelInfo }` — the client tells
  the server a streaming sub-level's visibility changed. `UpdateLevelVisibilityLevelInfo` = PackageName (FName),
  FileName (FName), bIsVisible (bool), and in UE5 a `VisibilityRequestId` / NetLevelVisibilityTransactionId.
- **s2c** `ClientAckUpdateLevelVisibility { PackageName: FName, TransactionId: level_visibility_transaction_id
  [, bClientAckCanMakeVisible: bool] }` — the server **acknowledges** a specific package's visibility
  transaction so the client knows the server is in sync before replicating that level's actors.
- Batch forms: **c2s** `ServerUpdateMultipleLevelsVisibility { LevelVisibilities: array }` and **s2c**
  `ClientUpdateMultipleLevelsStreamingStatus { LevelStatuses: array }`.

⇒ **P9-341 answered:** the official server **acks** `ServerUpdateLevelVisibility` with
`ClientAckUpdateLevelVisibility` (PackageName + TransactionId). This is **automatic UE netdriver behavior**
(APlayerController processes ServerUpdateLevelVisibility and calls ClientAckUpdateLevelVisibility), not game
code — so a standard-engine server emits it without custom logic. Our Node server should mirror it: for each
`ServerUpdateLevelVisibility` (and the Multiple… batch) it should send back `ClientAckUpdateLevelVisibility`
with the same PackageName + TransactionId, else the UE client may hold the level in a pending-visibility state.
(The earlier "engine-stock, no ack" note is wrong — the ack RPC exists in the 17.0.0 class net cache.)

---
Row: P9-341 — ServerUpdateLevelVisibility (c2s) is acked by ClientAckUpdateLevelVisibility (s2c, PackageName
FName + TransactionId); batch pair ServerUpdateMultipleLevelsVisibility / ClientUpdateMultipleLevelsStreamingStatus.
Engine-automatic (not game code). CORRECTS the earlier "no ack" triage of U3. Evidence: catalog
udp/rpcs/mmo_player_controller_c.toml (17.0.0 class-net-field-tables). Game data only; no player data, no
network addresses, no keys.

## Correction (2026-12-29, wave W1): the batch form is answered per entry

The engine source of UE 5.8.2 (`APlayerController::ServerUpdateMultipleLevelsVisibility_Implementation`,
`Engine/Private/PlayerController.cpp`) calls `ServerUpdateLevelVisibility_Implementation` once per entry, and that
body sends `ClientAckUpdateLevelVisibility(PackageName, VisibilityRequestId, bClientAckCanMakeVisible)` only for
an entry whose request id is a client transaction. `ClientUpdateMultipleLevelsStreamingStatus` is not an answer to
the batch: it is a server order of its own (the join's empty status, K385 section F). The server already does
exactly this since Phase 5 Task 5c (`crates/ro-game/src/zone/streaming.rs`; tests
`udp_join::streaming::every_request_is_acknowledged_with_its_id` and
`udp_join::streaming::the_report_after_the_join_gets_no_answer`, whose vacuum guard acknowledges the one entry with
a request id inside a batch).
