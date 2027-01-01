# A8 (part 2) — Death Valley Void/Lava/Toxic portals: PortalTimeSpawner_C live config

**Build:** 2026-12-23. **Method:** live read-only dumper of the 3 placed `PortalTimeSpawner_C`
actors (PersistentLevel, ZoneID 6000) with the character standing between them. No debugger.

## The three portals (RE-5.5)

| Actor | Portal (by position) | Spawn NPC (SSid) | Count | RegTime | DisappearTime | MaxRegTime |
|---|---|---|---|---|---|---|
| `PortalTimeSpawner_C_0` | Lava (96690, 89190) | **65015** | 1 | 3600 | 10 | 5200 |
| `PortalTimeSpawner_C_2` | Void (96690, 90780) | **65016** | 1 | 25200 | 10 | 28800 |
| `PortalTimeSpawner_C_3` | Toxic (97640, 89190) | **65014** | 1 | 3600 | 10 | 5200 |

Each `SIDSlotAIList` (SlotAIInfo) names the portal-boss NPC it spawns, one at a time. Lava/Toxic
re-register on a 3600 cycle (MaxRegTime 5200); the **Void** portal is the long-cycle one — RegTime
**25200** (MaxRegTime 28800), so its boss appears far less often.

## Time gating (the "event code" question)
`PortalTimeSpawner_C` adds, over the base monument slot: `TimeBos` (bool), `BeginTime` (int),
`EndTime` (int), `TimeEnd` (bool), `TimeColdown` (DateTime), `CurrentTime` (DateTime). On the placed
actors `BeginTime`/`EndTime`/`TimeColdown` are **0** and `TimeBos`/`TimeEnd` false — i.e. the active
time window is **not baked into the level; it is supplied at runtime (server/DB)**. So there is **no
manual start command**: the portal is driven by the `BeginTime`..`EndTime` window (a scheduled
clock), and when inside the window the spawner registers its NPC (65014/65015/65016) for RegTime,
then the boss disappears after DisappearTime and re-registers until MaxRegTime. `EnableSlot=true` on
all three.

## Answer
The Death Valley portals are time-windowed spawners: Lava=65015, Void=65016 (long 25200 cycle),
Toxic=65014. The client/level carries only the spawn NPC id + cadence; the on/off schedule
(`BeginTime`/`EndTime`) comes from the server clock, not a trigger event — that is why there is no
start command. The server just needs those NPC rows + a time window per portal.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
