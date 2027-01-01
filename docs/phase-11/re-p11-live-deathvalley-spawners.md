# Live — Death Valley (zone 6000) spawners: monument, portals, bosses; Thalgor absent

**Build:** 2026-12-23 client on the dev server (BATCH16 build — 650xx/94011 have no combat rows, so
no monument/portal/Thalgor *body* spawns and no server portal window; the level-placed spawner actors
are read client-side). **Method:** live ue5cedumper in L_SevenFold→teleported to DV zone 6000. No debugger.

## Monument (DeadtPlayerNationSpawn) — a SINGLE spawner, not per-nation
Only **one** `monomentSpawner_C` is placed: **`monomentSpawnernat7_0`**, `SIDSlotAIList` SSid **65001**,
Count 1, RegTime 5400, DisappearTime 5, MaxRegTime 5401, `Moniment Type` =
RiseMonomentType::DeadtPlayerNationSpawn(4), EnableSlot true. **There are no per-nation
`monomentSpawnernat1..N` actors** — so the BATCH17-A question "each monomentSpawnernatN boss" resolves
to: DV has one monument spawner (SSid 65001) and the **nation selection is server-side** in the
DeadtPlayerNationSpawn(4) logic, not separate per-nation client spawners. (Body not spawnable on this
dev build.)

## Portals — 3 PortalTimeSpawner_C; BeginTime/EndTime stay 0 (no runtime window on dev build)
`PortalTimeSpawner_C_0` Lava = SSid **65015**, `_2` Void = **65016**, `_3` Toxic = **65014** (as in
4181a1fb9). On the placed actors `TimeBos`/`TimeEnd` = false and `BeginTime`/`EndTime`/`TimeColdown`/
`CurrentTime` = 0; there is **no wave-threshold field** on the client spawner. On this dev build the
server pushes no portal window, so the runtime BeginTime/EndTime cannot be observed live — they are
**server/official-only** (the client default is 0, filled from the server clock at runtime).

## Death Valley bosses (P11-071) — the 18 placed bossSpawner_C + their live SSids
| Spawner | SSid | RegTime |
|---|---|---|
| BossCentaurChieftain | 20101 | 3600 |
| BossLizardDragon | 20102 | 3600 |
| BossCobraKing | 20103 | 3600 |
| BossOverlord | 20104 | 3600 |
| BossBloodspiller | 20105 | 3600 |
| BossPhonix | 20106 | 3600 |
| BossWyvern | 20007 | 3600 |
| BossRazorclaw | 20008 | 3600 |
| BossSpiderQueen | 20109 | 3600 |
| BossNaiad | 20208 | 3600 |
| BossChupabat | 20209 | 3600 |
| TimeBoss_0 / _1 / _11 (3 points) | **21001** | 17 / 9 / 23 |
| SkillBook1 / 2 / 3 / 4 | 62010 / 62013 / 62012 / 62011 | 240 |

All Count 1. So DV = **11 named world bosses (SSid 20007/20008/201xx/202xx)** + **3 TimeBoss points
all spawning SSid 21001** (the Thunderbreath time boss, short RegTimes) + **4 SkillBook boss points
(62010-62013, RegTime 240)**. This matches P11-071's "11 named + 4 SkillBook boss points".

## Thalgor (94011 / ssid 8916) — ABSENT from DV on this build
No bossSpawner carries SSid 8916 (the TimeBoss points are 21001, not 8916), and no spawner names
94011. So **Thalgor's spawner is not placed in DV on the BATCH16 build** — its zone/point/time stays
**needs the content-1032 (BATCH17) build or an official read**. The DV world-boss slots present are
the 18 above; Thalgor is not among them.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
