# C-4 / P9-270 — does the event room keep a per-player join record with a level? (2026-12-25)

**Question:** does the event room keep a per-player join record with a level (beside
`SavedGearScore`), written at join? **Answer: Yes — the registration record
`BeaconRegisterEventUser` carries `PlayerLevel` alongside `GearScore`. (The lightweight
`SavedPlayer` state, which holds `SavedGearScore`, does not carry a level.)** No player data
(struct layout only).

## Two records

1. **`SavedPlayer`** (`//Script/RiseOnline/SavedPlayer`, size 0x08) — the lightweight saved
   state: `TeamNumber` (i32 @0x00) + **`SavedGearScore`** (i32 @0x04). **No level field.**
   This is the minimal re-join/team state the question names ("beside SavedGearScore").

2. **`BeaconRegisterEventUser`** (size 0x70) — the **full per-player join/registration
   record**, held by the event room in **`MMOEventRoom.RegisteredPlayers`**
   (`TArray<BeaconRegisterEventUser>` @0x0388). Fields:

   | field | off | type |
   |---|---|---|
   | ZoneID | 0x00 | i32 |
   | PlayerId | 0x04 | i32 |
   | ClanID | 0x08 | i32 |
   | PartyID | 0x0C | i32 |
   | PlayerClass | 0x10 | EPlayerClass |
   | PlayerRace | 0x11 | ClassRace |
   | PlayerNation | 0x12 | Nation |
   | **`PlayerLevel`** | **0x14** | **i32** |
   | PvPGold | 0x18 | FString |
   | TeamNumber | 0x28 | i32 |
   | MonthlyBattelPoint | 0x2C | i32 |
   | PlayerName | 0x30 | FString |
   | ClanName | 0x40 | FString |
   | RankIconIndex | 0x50 | i32 |
   | AcceptUnBlancedParty | 0x54 | bool |
   | **`GearScore`** | **0x58** | **i32** |
   | str | 0x5C | i32 |
   | NotJoiningReason | 0x60 | FString |

## Answer

**Yes** — the event room's registration record (`BeaconRegisterEventUser`, in
`RegisteredPlayers`) keeps **`PlayerLevel`** (i32 @0x14) written at join, right alongside
`GearScore` (@0x58), plus the player's class/race/nation, clan/party, team number, monthly
battle point, PvP gold, rank icon, the "accept unbalanced party" flag and a
`NotJoiningReason` string (for a rejected join). So Phase can read each registered player's
level from `RegisteredPlayers[i].PlayerLevel`.

The minimal `SavedPlayer` state (TeamNumber + SavedGearScore) does **not** carry a level —
if the level must come from that lighter record it is not there; it lives in the
`BeaconRegisterEventUser` registration record.

**Method:** SDK structs `SavedPlayer`, `BeaconRegisterEventUser`, and `MMOEventRoom`
(`RegisteredPlayers` field). No player data, no addresses, no keys.
