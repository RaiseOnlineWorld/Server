# RE-BATCH-2026-12-27b: CollectionRace KillProgress (14) + Lucky RollResult Status (7) (2026-12-27)

Offline from the build-17 SDK header. Two rows settled / partly settled.

## Row 14 — CollectionRacePlusKillProgress (SendClinetCollectionRacePlusPartyCountChange.KillProgress)
`SendClinetCollectionRacePlusPartyCountChange.KillProgress` is a `TArray<CollectionRacePlusKillProgress>`;
each element (`struct CollectionRacePlusKillProgress`, size 0x10):
- `Ssid: int32` — the session/sub id of the kill-progress entry.
- `RequiredKills: int32` — kills needed.
- `CurrentKills: int32` — kills so far.
- `BowlOnly: bool` — flag (the entry counts only "bowl" kills / a mode flag).
Fully resolved. Supersedes the open "struct fields" note in `[[re-g1-events-rooms-rpcs]]`.

## Row 7 — Client_LuckyDrawRollingResult Status (partial)
`LuckyDrawRollResult` (struct, 0x28): `Status: int32` (IntProperty), `winnerList:
TArray<LuckyDrawParticipantInfo>`, `rewardList: TArray<LuckyDrawParticipateItemGroupInfo>`. So the rolling
result's `Status` is carried as an **int32** on the wire, backed by the live enum **`LuckyDrawResultType`**
(enum object confirmed present in the live client). The **enum member values are not in the SDK header**
(it's a UserDefinedEnum) and the client is now closed, so the concrete `Status` values are deferred to a
bp-dump of the lucky-draw enum/widget or the next live read. "When it is sent" is **(recording)** per the
row. Partial: type + backing enum name known; values open.
