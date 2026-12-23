# C6 — ZONE_BONUS research (static, 2026-12-23)

Source: `data/database/sqlite-tables-game/ZONE_BONUS.jsonl` (decrypted DB PAK, Round 41).

## 1. The exact table (4 distinct zones, each duplicated ×3)

| nZoneNo | nExpPercent | nNoahPercent | nLoyaltyPercent | m_MilitaryCount | m_ZoneKickCount |
|---:|---:|---:|---:|---:|---:|
| 21 | 0 | 0 | 0 | 2 | 0 |
| 22 | 0 | 0 | 0 | 2 | 0 |
| 71 | **25** | 0 | 0 | 1 | 0 |
| 73 | 0 | 0 | 0 | 1 | **3** |

Each row appears 3× (likely 3 ServerID/channel copies; values identical). **Only zone 71
carries a real bonus: +25% EXP.** 21/22/73 set no rate — only the military/kick counters.

Columns = the **effect** (what the zone raises, and by how much):
* `nExpPercent` → EXP gain %, `nNoahPercent` → gold (Noah) %, `nLoyaltyPercent` → PvP loyalty %.
* `m_MilitaryCount` → number of military/guard (NPC?) slots or war-grade (21/22 = 2, 71/73 = 1).
* `m_ZoneKickCount` → allowed kicks / idle-kick count in the zone (zone 73 = 3).

## 2. nZoneNo is the PRIMARY (legacy) zone id — NOT the modern thousands scheme

The modern, verified Rise zone numbering is thousands = UDP ZonePort (zone_definition /
quest_registration): 1000 Protean, 2000 Lunaskar, 3000 Haddar, 4000 Hagard, 5000 Castle
Defence War, 6000 Death Valley, 7000 Dorion, 19000 Narun; channel n = base + (n−1).

`ZONE_BONUS.nZoneNo` (21/22/71/73) does **not** use that scheme — it is the classic
KnightOnline-lineage small zone id (confirmed by the user: "these ARE the primary numbers").
Cross-checking the 188 `PlayerTown_C.LevelNumber` values (level-actors.jsonl) — which is
"the zone number a point belongs to" — the only values present are
`{0,1,21,1000,2000,3000,4000,5000,6000,7000,8000,9000,19000,22000}`:

* **21** is the one small id shared with ZONE_BONUS. It appears as the belong-to zone of
  points in L_ArdenValley, **L_JailIsland** and L_SevenFold.
* **22 / 71 / 73 do not appear anywhere in the level/gate data** — they exist only in
  ZONE_BONUS. So nZoneNo is a legacy id space the modern level system no longer references
  directly.

## 3. Zone mapping — working model: `nZoneNo = <zone digit><channel digit>`

User's reading (2026-12-23): the first digit is the legacy zone id, the **last digit is the
channel**, and `ZONE_BONUS` carries one row **per channel** (so a boosted channel can differ
from a normal one). This reconciles both of the user's hints and fits the data:

| nZoneNo | zone / channel | notes |
|---:|---|---|
| 21 | zone **2 = Dorion**, channel 1 | neutral starting town; KO-lineage Moradon=21; L_JailIsland release & gate-arrival points carry belong-zone 21 |
| 22 | zone 2 = Dorion, channel 2 | same zone, 2nd channel (m_MilitaryCount=2, same as 21) |
| 71 | zone **7 = Death Valley** (PvP), channel 1 | **+25% EXP** — boosted PvP channel; user: "Death Valley haritası muhtemelen 71". Death Valley is the PvP/war zone (modern 6000 = L_IsleOfConquest_Revize) |
| 73 | zone 7 = Death Valley, channel 3 | `m_ZoneKickCount=3` — idle-kick on a busy channel |

Supporting structure: `m_MilitaryCount` is **constant within a zone family** (Dorion-family 21/22 = 2;
PK-family 71/73 = 1), i.e. a per-zone attribute replicated across its channels — consistent with
the last-digit-is-channel reading. The ×3 row duplication is then likely 3 server-group copies.

Status: **strong working hypothesis, not wire-proven.** Still open: (a) confirm
first-digit=zone / last-digit=channel, (b) the identity of zone "7" (which PK/PvP field).
Note the legacy 2-digit scheme is NOT the modern thousands/ZonePort scheme (where a channel is
`base + n − 1`, e.g. Dorion ch2 = 7001), so these are an independent legacy numbering read
server-side by `ServerDataBase.LoadZoneBonusTable` (not in the client exe). Clean confirmation =
a live own-server session (enter each zone/channel, read the live zone number) with the user.

## 4. How the client applies / shows a zone bonus (runtime, build 17.0.0)

Distinct from the static table: there is a runtime bonus system (UFunctions, live addrs are
UFunction objects, not code):

| UFunction (class) | params | role |
|---|---|---|
| `ServerDataBase.LoadZoneBonusTable` → bool | — | server loads the static ZONE_BONUS table (base per-zone bonus) |
| `MMOOnlineBeaconClientServer.ServerUpdateZoneBonusByZoneID` | ZoneID:int, eBonusType:enum(1B), iBonusRate:int | GM/beacon sets a zone bonus at runtime |
| `MMOOnlineBeaconClientServer.ServerRegisterActiveBonusEvent` | eBonusType:enum(1B), iBonusRate:int, iMinuteDelay:int | register a timed global bonus event |
| `NativeGameMode.SendUpdateZoneBonusByZoneID` / `ServerActiveGameBonusEvent` | (same shapes) | server-side dispatch |
| `SocialSystemNativeComponet.UpdateZoneBonusByZoneID` | ZoneID:int, eBonusType:enum(1B), iBonusRate:int | **client** component that applies/shows it |

`eBonusType` is a 1-byte EnumProperty; the bulk dump does not name param-level enums (same
blind spot as C2/C3). **Strong candidate: `GMBonusEventTypes`** (NONE/EXPERIENCE/COIN/
BATTLEPOINT/GATHERINGXP/CRAFTINGXP — 6 values), because these are the "game bonus event"
RPCs and `EGMCommandType.Type_BonusEventChange` exists. Confirm via one live `read_class`
(FByteProperty.Enum @ +0x70, as C2) next own-server session. (Note the separate static-table
columns map to Exp/Noah/Loyalty, not to this enum — the table is base config, the RPC is the
GM/event overlay.)

## 5. Decision — treat ZONE_BONUS as legacy, keep DISABLED on our server

**User decision (2026-12-23): "muhtemelen eski versi kapalı kalsınlar"** — these rows are
most likely old-version leftovers (the 2-digit legacy zone scheme is not used by the modern
thousands/ZonePort system; only zone 21 even survives in current level data). **Do NOT seed
ZONE_BONUS as active on our server; keep it disabled.** The real, live zone/event boosts are
delivered at runtime through `ServerRegisterActiveBonusEvent` / `ServerUpdateZoneBonusByZoneID`
(GM/event, rate + minute duration), not from this static legacy table.

* So nothing to activate from this table. If a standing zone bonus is ever wanted (e.g. a
  Death-Valley EXP boost like the legacy 71 = +25%), implement it as a runtime active-bonus
  event, not by reviving the legacy row.
* Exported for reference only: `data/database/sqlite-tables-game/ZONE_BONUS.jsonl`.

## Open items
* 22/71/73 → Rise zone: needs own-server live read or server-side map.
* `eBonusType` enum: confirm `GMBonusEventTypes` live.
* Decompile `SocialSystemNativeComponet.UpdateZoneBonusByZoneID` statically once Ghidra is
  idle (to see exactly which client stat/UI field the rate drives).
