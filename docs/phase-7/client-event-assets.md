# Client assets of the event systems (Phase 7 Task 2)

Read on 2026-12-22 from the packages of build 2026-12-04 by a small script with the field order of the SDK. The exporter (`ro-uexport`) selects them from version 7 on; that export has not run yet, so the values below are to be compared with it. Fields that a package leaves out hold the class default 0 or false.

## Spin board: three groups (`SpinBoardEvent`)

`/Game/MMO/Blueprints/UserInterface/Emre/SpinBoard/SpinGroupInfo/`

| Asset | Name | Price type | Price | `NeedEmptyWeight` | `NeedPremiumForSpin` | Items |
|---|---|---|---|---|---|---|
| `FirstSpinGroup` | First Group | 1 gold | 1,000,000 | 0 | no | 11 |
| `SecondSpinGroup` | Second Group | 1 gold | 5,000,000 | 0 | no | 11 |
| `ThirdSpinGroup` | Third Group | 1 gold | 10,000,000 | 0 | no | 11 |

Every item has `Droprate` 1000, `Duration` 1 and slot -1, so all eleven are equally likely.

| Group | Items (number × count) |
|---|---|
| First | 900000000 Coin × 100,000; 900001000 EXP × 250,000; 900002000 × 250; 900003000 × 120; 205001001, 206001001, 241001001, 243001001, 244001001, 245001001, 261001001 × 1 |
| Second and third, the same list | 201001001, 202001001, 203001001, 204001001, 205001001, 206001001, 241001001, 243001001, 244001001, 245001001, 261001001 × 1 |

The equal weights, the plain armour and the two identical lists look like sample content, not like the official board (the official rewards are in `docs/research/web/tables/08-spin-rewards.csv`).

## Collection race: `Dorion_Kill_Basic` (`CollectionRaceAsset`)

`/Game/MMO/Blueprints/UserInterface/Emre/CollectionRace/CRAssets/Dorion_Kill_Basic`

| Field | Value |
|---|---|
| `Description`, `FilterText` | "Dorion Basic"; "Dorion, Collection Race, Example" |
| `MaxWinner`, `TimeDuration` | 100, 1000 |
| `MinLevel`, `MaxLevel` | 1, 30 |
| Enemies, per class two rows with a Protean and a Lunaskar side | ids 100 and 200, count 0; mage 100: count 10; priest second row: 900000000 (Coin) × 1,000,000 as an item to collect, solo only |
| Rewards | none |

An example of the developers: ids 100 and 200 are no monsters of the build. It gives the shape, not a race.

`DT_CollectionRaceInfo` was already in the snapshot: one row, this asset, active, zone 7000.

## King titles

`DT_KingTitleIconsLunaskar` and `DT_KingTitleIconsProtean` were already in the snapshot (`pak_mmo_datatables.jsonl`): number, tag and icon of each title. They hold no bonus.

## Special skill area and `FishAreaSplineBox`

Already read in Phase 3 (`docs/phase-3/blockers.md`, G-P3-34) and in the snapshot:
- `BP_SpecialSkillArea_C_1` of L_CastleDefenceWar: location (-21170, 17530, 2120), scale (500, 517.42706, 100), no rotation, default spline (0,0,0) to (100,0,0).
- The mesh is a box of half extent 50 around its origin.
- `SkillArea::contains` computes with both. The fishing area uses the same mesh: across the spline its half width is 50 × the actor's scale × the spline scale at that place (G-P4-110).

## Mount race: `L_MountRace`

From the export table of the level package (12,592 exports, all looked at by name):

| Object | Number | Known |
|---|---|---|
| `MountRace_StartPoint` | 1 | box `Volume` at (-19670.6, -21743.7, 140.6) |
| `MountRace_EndPoint` | 1 | box `Volume` at (42961.9, -13043.8, 433.4) |
| `GiftBox` | 12 | – |
| `skyActor` | 5 | – |
| `YuvarlananTas` (rolling stone) | 3 | – |
| `TasDestroy` | 1 | – |
| checkpoint, lap object | **0** | – |

- So the race is one run from the gate to the finish. A count of laps or an order of checkpoints has no basis in the level.
- The start point has `dtGateOpenTime`, `CheckGateOpenTime`, `OpenTheGate` and `NotifPlayer` and ticks once a second: a gate that opens at a time.
- Neither `Volume` stores a size, so both would have the engine's default of 32 cm half extent. Both actors name blocking volumes (`BlockVolumeRef`, in the level `BlockingVolume_StartPoint` and `BlockingVolume_EndPoint`), and the finish has a function `BlockRefOver`: the line is probably the blocking volume. Its size is needed (RE).
- What gift boxes and sky actors do is open (RE).
- The three `RegionAreaEvent_C` of the level are in the snapshot: areas where teleport is off, not checkpoints.

## Sign-in and bingo

No `SequentialRewardModule` asset and no bingo content were found in the decoded packages: only widgets (`WBP_BingoMain`, `WBP_BingoTicket`, `WBP_BingoSlot`, `WBP_Bingo_RewardItem`, `Bingo_Main`, and the three of `DailySignInRewards`).
