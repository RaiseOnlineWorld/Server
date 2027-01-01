# A6 — Dragon's Lair "timed doors": no door actors; timed region unlocks via EventRoom_Dungeon_C

**Build:** 2026-12-23. **Method:** offline level-actors export of `L_ClanDungeon`. No client.

## Finding

`L_ClanDungeon` (the level Dragon's Lair borrows) has **no Door / Gate / Region actors at all**
(478 exports): 29 `dungeonSpawner_C`, 10 `bossSpawner_C`, 8 `ObjectSpawner_C`, 1
`EventRoom_Dungeon_C`, and `TimelineComponent`s that only drive rotating objects
(`Timeline_RotateTo` / `RepRotationTime`) — not doors.

So the "doors that open at minutes 8/16/24/28/32/40/48" (F 16724) are **not physical door actors**
and there is **no door-open record/field**. The timed progression is the dungeon controller
`EventRoom_Dungeon_C` enabling the next region's content on its timer — the same mechanism as the
Kaleb final boss (A1): the controller `ForceSpawn`s / enables successive `dungeonSpawner_C`
(and `bossSpawner_C`) slots at scheduled times (`OnSetDefenceTimer` / `UpdateDefenceTime` drive its
clock). A region "opens" when its spawners fire; the player simply walks into the now-populated area.

## Answer

Dragon's Lair has **no door actor and no door-open wire record** — confirmed (L_ClanDungeon has zero
door/gate/region actors). The minute-based "door" openings are **time-gated spawner activations**
driven by `EventRoom_Dungeon_C` (its defence timer + `ForceSpawn` of the next region's
dungeonSpawner/bossSpawner slots). The 8/16/24/28/32/40/48-minute schedule is server/content
configuration on that controller timer, not a client field. So the server implements Dragon's Lair
progression as timed region spawns, not door toggles.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
