# Times on the wire: what the official server sends and what ours sends

Read on 2026-12-22 from the recordings of 2026-12-04, 2026-12-12 (two) and 2026-12-22 (two), each value compared with the clock of its capture. The official game runs in UTC+3.

## 1. The finding

The official server sends **two clocks that differ by 3 hours**:

- `Client_UpdateServerTime` is **real UTC**: about 250 records in every recording that holds zone UDP, all within 6 seconds of the capture's UTC, about every 30 seconds.
- Every **end time and date** we could tie to a known moment is the server's **local time (UTC+3) written as if it were UTC**: 3 hours later than the real moment.

So the end times are no consistent local clock. Against `Client_UpdateServerTime`, a 720 hour item has 723 hours left.

## 2. Every time we send

"Proven" = the start and the length are known in a recording, so the 3 hours are measured.

| Value | Record | Official | Ours |
|---|---|---|---|
| Server time | `Client_UpdateServerTime` | UTC, proven | UTC, equal |
| Item end `ExpirationTime` | s2c 0x31, 0x03, 0x29, 0x30, `ClientReceiveLoot`, `ClinetBagProcess` | UTC+3, proven (bag 720 h; quest gifts 168 h and 1440 h arrive with 170.998 h and 1442.998 h) | UTC+3, observed |
| `RemainingRentalTime` | the same records | UTC+3, proven: delivery + 7 days | UTC+3 for the end of a binding (`item::bound::end`), observed; any other value as stored |
| Rune end `RuinExpirationTime` | the same records | seen on others' items only, start unknown: **not settled** | UTC, unchanged |
| Mount and pet end `UnixExprationTime` | `ClientUpdateAnimal`, `ClientReciveAnimalsInfo` | UTC+3, proven (24 h arrive as 26.998 h) | UTC+3, observed |
| Premium `premium_time` (Unix seconds) | s2c 0x31 | UTC+3 by the evidence of the purchase (30 days bought about 19:14 local end at 19:14:15) | UTC+3, observed |
| Premium `ExpirationDate` (ticks) | s2c 0x31 `premium_infos` | the same end as `premium_time` | UTC+3, observed |
| Premium end and dates of the RPCs | `Client_PremiumStateChange`, `Client_SwitchPremiumResult` | the same values in other records, no dated record | UTC+3, `guessed` |
| `ExpirationTime`, `RemainingRentalTime` in other records | the item link, the trade and bank windows, the slots of 0x30/0x01 | the same item record, no dated one | UTC+3, `guessed` |
| `ExpirationTime` of a box entry | `OpenLootContainer` | an entry with an end was not dated | UTC+3 for an end, `guessed`; minutes after the pick-up as stored |
| Quest dates `AccepDate`, `ComplateDate` (ticks) | `UpdateAcceptedCompletedQuests`, `ClinetNewAcceptQuest`, `SendClinetUpdateQuestTask` | UTC+3, proven (17 acceptances at +2.9985 h) | Phase 5 (its plan writes UTC+3) |
| Craft cooldown `TimeDuration` (ticks) | `Client_CraftTimeDurationChange`, `ClientReciveCraftInfo` | the server's body reads the local clock (`re-professions-server.md`); no record: **not settled** | UTC, unchanged |
| Assistant period start `FreeBegin` (text) | s2c 0x83, `ClinetGetStatus` | local time (`re-player-helper.md`) | UTC: the period is read as UTC by decision K214 (6) (`udp.helper.server_utc_offset_s` = 0), unchanged |
| Buff length | s2c 0x23, 0x03 | a length in ms, no date | equal |
| Skill cooldowns, bans | – | no zone record with such a date was found in the catalog or the recordings: **not settled** | none sent |

## 3. How the client uses an end time

- **As a date:** the bag tabs, the item and rune tooltips and the "Pets & Mounts" window pass the number to `MMOGetUTCFromUnixTimeStamp` and print it without a zone (`re-bags.md`, `re-sets-runes.md`, `re-mount-pet.md`). The official form therefore prints the right **Turkish** wall time; ours prints the same moment in UTC, 3 hours earlier on the clock.
- **As a rest or a rule:** `HasActivePremium` (`0x14568C440`) and the bag check of operation 2 compare it with a clock of the client. The clock behind the shared code is `0x141464850`, `GetLocalTime` (`re-professions-server.md`). Whether the client process fills it the same way, and which clock `GetDayToTimeDiff` uses, is **not read**.

**Answered on 2026-12-23** (`re-build17-live-globals-and-clock.md`, B1 correction): the check of an active premium (`0x1456F29E0`, behind `GetPlayerPremium`) compares the end with the **PC's system time**, very likely its **local** time (the last call is hidden by the protector), not with the server's clock. The official form is therefore right for a player in Turkey, and a real UTC end runs out 3 hours early in the client's eyes.

## 4. Decision

The ends are sent as the official server sends them (coordinator, 2026-12-23, R-PROTO-10):

- **One place:** `ro_game::server_zone::ServerZone` adds the offset where a record is written. Memory, the database and every check of the server stay in real UTC.
- **A setting:** `server_utc_offset_hours` of the server's configuration, default 3 (`udp.date_time.server_local_offset_s`).
- `Client_UpdateServerTime` stays real UTC, as recorded.
- **Status:** observed for the recorded fields, `guessed` for the same values in records no recording dates (table above).
- **Left as they are, undated:** the rune end `RuinExpirationTime`, the craft cooldown `TimeDuration`, and the assistant's `FreeBegin` (K214 (6)). Phase 5's quest dates are proven UTC+3 and use the same `ServerZone`.

Still open: whether the hidden call is `GetLocalTime` or `GetSystemTime`. A look in the game settles it: a premium that ends in under 3 hours must show as active until its end on a PC in Turkey.
