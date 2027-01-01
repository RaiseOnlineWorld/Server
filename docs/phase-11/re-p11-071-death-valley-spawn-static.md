# P11-071 — Death Valley spawn (G-P3-140): monster types/slots stored (static confirm)

**Row (was P9-171, G-P3-140):** Death Valley spawns no monster: its 38 monster types (92 field
slots, 11 named boss points, 4 `SkillBook` boss points of `L_IsleOfConquest_Revize`) are stored
with their approved rows. K325: the group is open; the official timings are already the level's
(named bosses 3600–14400 s, book bosses content 0547, Thunderbreath time bosses); content 0551
adds the +20 % health; Gloomgong every 150 s has no slot. Confirm from data tables +
level-actors; mark server-run spawn "partly".

**Build:** 2026-12-23. **Method:** static — `level-actors.jsonl`
(`RiseOnline/Content/Maps/DeathValley/L_IsleOfConquest_Revize.umap`, 6393 exports) + MonsterInfoDb;
cross-checked against the live read `re-p11-live-deathvalley-spawners.md`. Game data only (SSids
are game spawn ids, not player data).

## The placed spawners in `L_IsleOfConquest_Revize.umap` (static, offline export)

Counting the level's exports by class:

| Class | Count | Actors |
|---|---|---|
| `BP_SpawnerSlot_C` | **92** | the **92 field slots** (e.g. `LunaskarArchdemon`, `LunaskarBael`, `LunaskarBlackMummy`, `LunaskarBTreant`, `LunaskarCyplos`, `LunaskarDeathLord`, `LunaskarDiviner`, `LunaskarDraha`, `LunaskarFlameRock`, `LunaskarNecro`, `LunaskarPoly`, `LunaskarPoRock`, `LunaskarRHarpy`, `LunaskarSHarpy`, `LunaskarSooth`, `LunaskarSoul`, `LunaskarTreant`, `LunaskarUndead`, Protean* mirror set) |
| `bossSpawner_C` | **18** | 11 named world bosses + 4 SkillBook + 3 TimeBoss points |
| `bossTimeSpawner_C` | **4** | `BossUndeadChamp_0` (SSid 20214), `BossUndeadSkeleton_1` (20215), `bossTimeSpawner3_2` (20216), `bossTimeSpawner4_3` (20217) |
| `PortalTimeSpawner_C` | **3** | Lava 65015, Void 65016, Toxic 65014 |
| `monomentSpawner_C` | **1** | `monomentSpawnernat7_0` SSid 65001, `Moniment Type = DeadtPlayerNationSpawn` |
| `BP_DeadSpawnerSlot_C` | **2** | `_0`, `_1` |

### The 18 `bossSpawner_C` (SSid from each `SIDSlotAIList`)
11 named world bosses — `BossCentaurChieftain` 20101, `BossLizardDragon` 20102, `BossCobraKing`
20103, `BossOverlord` 20104, `BossBloodspiller` 20105, `BossPhonix` 20106, `BossWyvern` 20007,
`BossRazorclaw` 20008, `BossSpiderQueen` 20109, `BossNaiad` 20208, `BossChupabat` 20209. Four
SkillBook points — `SkillBook1` 62010, `SkillBook2` 62013, `SkillBook3` 62012, `SkillBook4`
62011. Three TimeBoss points — `TimeBoss_0/_1/_11`, all SSid **21001**, `TimeBos = true`.

All placed spawners have `EnableSlot = true` and `Count = 1`. This matches P11-071's "11 named
+ 4 SkillBook boss points" and "92 field slots"; the static export adds 2 further timed named
bosses (UndeadChamp/UndeadSkeleton) + 2 unnamed time spawners under `bossTimeSpawner_C`.

### Server-run window fields are 0 on the placed actors
Every time/portal spawner carries `BeginTime = 0`, `EndTime = 0`, `TimeEnd = false` on the
placed actor — i.e. the client ships **no runtime window**; the server fills BeginTime/EndTime
from its clock at runtime. So the monument's nation pick (`DeadtPlayerNationSpawn`), the portal
windows, and the boss respawn/time-boss cadence are **server-run** — not in the placed-actor
data. The official RegTimes the row cites (named bosses 3600 s via `SIDSlotAIList.RegTime`,
TimeBoss short RegTimes, SkillBook 240) are carried in the spawner's `SIDSlotAIList` but the
*enabled/running* spawn itself is a server decision (our content 0037 ships the DV level group
`is_enabled = false`, zone 6000).

### Thalgor / Gloomgong
No placed spawner carries SSid 8916 (Thalgor) or names 94011 (`re-p11-live-deathvalley-spawners`);
"Gloomgong every 150 s" has no slot in this level — both are server-side additions, not in
`L_IsleOfConquest_Revize`.

## Verdict

**partly.** **Settled (static):** DV's monster types/slots **are stored** — confirmed offline
from `L_IsleOfConquest_Revize.umap`: 92 `BP_SpawnerSlot_C` field slots + 18 `bossSpawner_C` (11
named + 4 SkillBook + 3 TimeBoss) + 4 `bossTimeSpawner_C` + 3 portal + 1 monument spawner, each
with its SSid and `EnableSlot`/`Count`. The named-boss/SkillBook/time-boss layout matches the
row. **partly / server-run:** the actual spawn — whether DV spawns them (our group ships
disabled), the respawn/time windows (`BeginTime`/`EndTime` are 0 on the client, filled from the
server clock), the monument's nation selection, and the +20 %-health / Gloomgong / Thalgor
server additions — is **server-run** and settled only by a Death Valley observation/content
enable.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
