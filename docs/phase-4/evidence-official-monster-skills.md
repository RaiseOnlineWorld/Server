# Monster skills on the official server (evidence for T38c)

Source: the official recording of 2026-12-22, client build 2026-12-17. UDP read 20:11 to about 21:15, TCP to 21:11:58 (the reader stops at the hole of the interrupted recording).
**All 94 skill calls come from one monster: Snowman, id 62002, level 70, 200 HP, 20:42 to 20:47.** 15 fights. Only one fight was the recording player's own (S1); the others were seen as an observer. No other monster cast anything up to the end of the UDP data.
Words: *proven* = read from the wire; *inferred* = fits, but few cases or an indirect link; *not found* = looked for, absent.

## 1. The three calls (UDP, server to all clients)

| New index | Old | Name | Calls | Bits | Parameters |
|---|---|---|---|---|---|
| 188 | 178 | `AIFlyAtack` (reliable) | 29 | 252 | SkillId i32 = 29951061; Location vector; TargetPawn object; isTargetEffect bool = 0 in all 29 |
| 191 | 181 | `MultiCastAgreeAlanSkill` (unreliable) | 33 | 259 | Tringer Anim = `snowman_Attack2_Montage`; ArenaLocation = array of vectors, always 1 element; SkillId i32 = 29951060 |
| 194 | 184 | `MultiCastAgreModePlayAnim` (unreliable) | 32 | 17 | AnimMontage = `snowman_Attack1_Montage` |

Names: every call of an index was decoded strictly (all bits used) against the client-bound functions of the monster's own layers (old index 168 and up) that the catalog can decode. 188 and 191 fit one function each. 194 also fits `Multi_PlayMontage` (168) and `Multi_PlaySound` (169); the order of the table rules both out (194 lies above 191 = old 181), and the referenced asset is a montage. All known indexes of this class are old + 10.
`ArenaLocation` is `unresolved:ArrayProperty` in the catalog; an array of vectors (u16 count, then vectors) uses all bits in 33 of 33.

## 2. Who triggers it: `content.npc_agree_mode`

Confirmed: **2 of the 589 rows, 2 of the 109 magic ids**, both of template 62002, turn 0:

| Mode | Row | Seen |
|---|---|---|
| 0 | HPTringer, CenterRegionSkill, magic 29951060 Snowball Explosion, animation Attack2 | 191 with this animation and this id |
| 1 | HPTringer, FlaySkill, magic 29951061 Charcoal Throw, animation Attack1 | 194 with this animation, then 188 with this id |

So `ModeSkillId` + `TringerAnim` are what the server sends, CenterRegionSkill = call 191, FlaySkill = calls 194 + 188 (proven for this monster). The other modes are not seen. Chestmunch 62006 (9 deaths in the recording) has only FleeMode, no skill. 372 further deaths are of monsters without any mode; none of them cast, as the table says.
The monsters' skill columns (`magic_1..3`, all NULL in our data) were not contradicted: nothing here needs them.

### Trigger, HP and timing
- No cast at full HP (0 of 94). In 13 of 15 fights the first cast is 191, 0 to 2.9 s after the first recorded HP loss (10 of the 15 first casts within 0.1 s).
- **The threshold 0.9 .. 0.1 is not a strict limit.** HP sent in the same block as 191: 95 % twice, 5 % twice, the others 10 to 90 %. "Below full HP" fits all casts.
- It is not a one-time threshold event: the casts repeat through the whole fight.
- **The wait columns do not hold as seconds.** Time between two casts of the same kind by one monster in one life:

| Call | Gaps | Min | Median | Max | Columns |
|---|---|---|---|---|---|
| 191 | 19 | 2.7 s | 4.3 s | 13.8 s | HpTringer wait 10 to 20 |
| 188 | 16 | 1.9 s | 3.8 s | 7.3 s | RangeAgree wait 5 to 10, trigger wait 5 |

  Most gaps lie near multiples of about 1.4 s, which looks like one action step per 1.4 s with a choice among 191, 194 + 188 and the normal swing (inferred). The rule of choice is not found.
- 194 comes before 188: 23 pairs, median 0.45 s, at most 1.0 s. 9 animations have no throw within 3 s; five of the 32 fall together with the monster's death. Six throws have no visible animation (194 is unreliable, 188 reliable).
- The magic rows' cast time (13, 20) and recast time (18.3, 2.5) do not describe these gaps either.

## 3. What the target gets (TCP)

Same order for both skills, 4 of 4 casts on the recording player:
1. `0x14 actor_skill_effect` (actor = target, id = skill);
2. `0x15/0x02` own HP with the damage, plus the HP bar update;
3. `0x08/0x03` status type 0 (`USER_STATUS_DOT`), behaviour 3 (`INFLICT`);
4. `0x25/0x01 magic_type3_time_damage_self` with the skill id;
5. then ticks as plain `0x15/0x02` HP records.
At the end: `0x08/0x03` type 0, behaviour 0 (`CURE`), and `0x11` slot_flag 3 with the skill id.

| Skill | First damage | Type 3 row (first / time / duration) | Tick |
|---|---|---|---|
| 29951060 Snowball Explosion | 23, 24 | -100 / -100 / 20, radius 1000 | 2 HP every 2 s |
| 29951061 Charcoal Throw | 20, 20 | -85 / -100 / 20 | 2 HP every 2 s |

- Delay: 191 to damage 1.0 s in the one clear case (animation first, then the hit); 188 to damage 0.02 s (the record comes with the throw, no flight time).
- The factor on the first damage is 0.23 to 0.24 for both, so the row's value goes through a defence reduction. -100 over 20 s in 2 s ticks is 10 per tick; 2 fits the same factor rounded down (inferred). The player's level and defence at that moment were not taken into account.
- **Every cast is its own instance.** At +7.9, +9.9 and +12.0 s two, two and three ticks arrive together; the count fits one tick train per cast, also for two casts of the same skill (14 of 14 ticks). The first tick comes 0.3 to 0.7 s after the hit, not 2 s; three of the four trains share one 2 s beat, the fourth is 1 s off. What sets the beat is not found.
- **The ticks end with the monster** (one case): it died at +13.2 s; the two skills ended at their next tick times (+13.9 and +15.0 s) without damage, although 20 s had not passed for any of them.
- Chance: all 4 casts on the player hit and inflicted. 95 % interval for 4 of 4: 51 to 100 %. Among all targets in view, 32 of 33 casts of 191 and 29 of 29 of 188 are followed by a `0x14` with their id.
- **No stun**, although the text of 29951061 says so: no record of it, and the player's next hit landed 0.2 s after the second throw. Two casts only.

## 4. What observers get
- The UDP call(s) and `0x14` with target and skill id. `0x25/0x01` and `0x11` with these ids came only for the 4 casts on the own character. Whether HP or status records of other targets are sent was not checked.
- **No `0x19` cast broadcast and no `0x26` swing belong to a skill.** 0x19 never carries either id.
- 40 `0x14` for 29951060 and 33 for 29951061, on 10 different actors. Per cast 191: one target 25 times, two 7 times, none once. Per 188: one 26 times, two 3 times; those are most likely a second snowman's throw, because the call names one target.
- `RandomMaxPlayerAtack` 4 and the radius 1000 / 3000 could not be tested: positions are not decoded by these scripts, so **range and distance are not measured**.

## 5. Normal hit and on-hit effect, for comparison
- Normal hit: `0x26 ai_play_montage` type 5, then the damage. 601 swings in this recording, 30 of them by the Snowman.
- On-hit effect (curse, recording of 2026-12-12, `docs/phase-4/re-monster-skills.md`): after such a `0x26` swing come `0x14`, `0x08/0x03` with type 1 (`POISON`), and `0x25/0x01`. No UDP call. Curse I 46 of 237 swings, Curse II 4 of 25.
- Skill from `npc_agree_mode`: a UDP call instead of the swing, own first damage, status type 0 (`DOT`).

## 6. All effects monsters put on the player

| Effect | This recording | 2026-12-12 |
|---|---|---|
| Damage over time, 29951060 and 29951061 | 2 + 2, all from the Snowman's casts | - |
| Poison status, Curse I / II | 0 | 46 / 4 |
| Stun, slow, blind, black | 0 | not searched again |

`0x23 magic_type4_damage` on the player: 21 records, none after a monster's action (own speed skill, scrolls and buffs). The swings are not split by target, so "0 effects in 601 swings" is no chance per hit.

## 7. For the implementation
1. CenterRegionSkill: send 191, hit about 1 s later. FlaySkill: send 194, about 0.45 s later 188 and the hit in the same moment.
2. Start only after the first damage; treat the wait columns as `guessed`, they are contradicted here.
3. One damage-over-time instance per cast, 2 s tick, removed at the next tick when the caster is dead (one case, mark `guessed`).
4. Still open: rule of choice between the actions, range, several targets of a throw, the 107 other magic ids, all other modes, stun.

## 8. Every cast
HP in percent of 200. "(last known)": the call came without an HP update, so the value may be old. "Fight" = seconds since the first recorded HP loss (a new start after full HP, death or 20 s without change). "Same" = seconds since the same call by that monster in that fight.

| Time | Monster | Call | Skill | HP % | Fight | Same |
|---|---|---|---|---|---|---|
| 20:42:43.85 | S1 | 191 | 29951060 | 90.0 | 0.0 |  |
| 20:42:48.13 | S1 | 191 | 29951060 | 60.0 | 4.3 | 4.3 |
| 20:42:50.93 | S1 | 194 |  | 35.0 | 7.1 |  |
| 20:42:51.29 | S1 | 188 | 29951061 | 35.0 (last known) | 7.4 |  |
| 20:42:55.05 | S1 | 194 |  | 15.0 | 11.2 | 4.1 |
| 20:42:55.50 | S1 | 188 | 29951061 | 15.0 (last known) | 11.7 | 4.2 |
| 20:42:56.42 | S1 | 191 | 29951060 | 5.0 | 12.6 | 8.3 |
| 20:43:52.61 | S2 | 188 | 29951061 | 95.0 (last known) | 0.1 |  |
| 20:43:56.74 | S2 | 191 | 29951060 | 85.0 | 4.2 |  |
| 20:43:59.61 | S2 | 194 |  | 70.0 | 7.1 |  |
| 20:43:59.89 | S2 | 188 | 29951061 | 70.0 (last known) | 7.4 | 7.3 |
| 20:44:00.72 | S3 | 191 | 29951060 | 90.0 | 0.0 |  |
| 20:44:03.47 | S3 | 191 | 29951060 | 70.0 | 2.7 | 2.7 |
| 20:44:03.74 | S2 | 194 |  | 50.0 | 11.2 | 4.1 |
| 20:44:04.15 | S2 | 188 | 29951061 | 50.0 (last known) | 11.6 | 4.3 |
| 20:44:05.17 | S2 | 194 |  | 50.0 (last known) | 12.7 | 1.4 |
| 20:44:05.81 | S4 | 191 | 29951060 | 95.0 | 0.0 |  |
| 20:44:06.08 | S2 | 188 | 29951061 | 50.0 (last known) | 13.6 | 1.9 |
| 20:44:07.64 | S3 | 188 | 29951061 | 50.0 (last known) | 6.9 |  |
| 20:44:07.64 | S3 | 194 |  | 50.0 (last known) | 6.9 |  |
| 20:44:09.32 | S2 | 191 | 29951060 | 35.0 (last known) | 16.8 | 12.6 |
| 20:44:09.97 | S4 | 191 | 29951060 | 65.0 | 4.2 | 4.2 |
| 20:44:10.44 | S3 | 194 |  | 35.0 | 9.7 | 2.8 |
| 20:44:11.06 | S3 | 188 | 29951061 | 35.0 (last known) | 10.3 | 3.4 |
| 20:44:12.07 | S2 | 194 |  | 15.0 | 19.6 | 6.9 |
| 20:44:12.72 | S4 | 194 |  | 45.0 | 6.9 |  |
| 20:44:12.81 | S2 | 188 | 29951061 | 15.0 (last known) | 20.3 | 6.7 |
| 20:44:13.72 | S4 | 188 | 29951061 | 45.0 (last known) | 7.9 |  |
| 20:44:14.56 | S3 | 191 | 29951060 | 5.0 | 13.8 | 11.1 |
| 20:44:17.72 | S4 | 194 |  | 0.0 | ? | 5.0 |
| 20:44:21.78 | S5 | 191 | 29951060 | 90.0 (last known) | 1.4 |  |
| 20:44:24.57 | S5 | 191 | 29951060 | 75.0 | 4.2 | 2.8 |
| 20:44:27.35 | S5 | 194 |  | 65.0 (last known) | 7.0 |  |
| 20:44:27.93 | S5 | 188 | 29951061 | 65.0 (last known) | 7.6 |  |
| 20:44:29.09 | S6 | 191 | 29951060 | 90.0 | 0.0 |  |
| 20:44:31.38 | S5 | 188 | 29951061 | 45.0 (last known) | 11.0 | 3.5 |
| 20:44:31.47 | S5 | 194 |  | 45.0 (last known) | 11.1 | 4.1 |
| 20:44:33.17 | S6 | 191 | 29951060 | 75.0 | 4.1 | 4.1 |
| 20:44:34.14 | S5 | 194 |  | 30.0 | 13.8 | 2.7 |
| 20:44:34.80 | S5 | 188 | 29951061 | 30.0 (last known) | 14.4 | 3.4 |
| 20:44:35.89 | S6 | 194 |  | 55.0 | 6.8 |  |
| 20:44:36.53 | S6 | 188 | 29951061 | 55.0 (last known) | 7.4 |  |
| 20:44:38.35 | S5 | 191 | 29951060 | 10.0 | 18.0 | 13.8 |
| 20:44:40.18 | S6 | 194 |  | 40.0 | 11.1 | 4.3 |
| 20:44:40.74 | S6 | 188 | 29951061 | 40.0 (last known) | 11.6 | 4.2 |
| 20:44:41.64 | S6 | 191 | 29951060 | 30.0 | 12.6 | 8.5 |
| 20:44:45.40 | S6 | 194 |  | 0.0 | ? | 5.2 |
| 20:44:47.95 | S7 | 191 | 29951060 | 90.0 (last known) | 1.4 |  |
| 20:44:50.70 | S7 | 194 |  | 85.0 | 4.2 |  |
| 20:44:50.89 | S7 | 188 | 29951061 | 85.0 (last known) | 4.3 |  |
| 20:44:53.40 | S7 | 191 | 29951060 | 75.0 (last known) | 6.9 | 5.4 |
| 20:44:57.39 | S7 | 188 | 29951061 | 55.0 (last known) | 10.9 | 6.5 |
| 20:44:57.48 | S7 | 194 |  | 55.0 (last known) | 10.9 | 6.8 |
| 20:45:00.16 | S7 | 194 |  | 40.0 | 13.6 | 2.7 |
| 20:45:00.52 | S7 | 188 | 29951061 | 40.0 (last known) | 14.0 | 3.1 |
| 20:45:02.78 | S7 | 191 | 29951060 | 30.0 | 16.2 | 9.4 |
| 20:45:03.47 | S8 | 191 | 29951060 | 90.0 | 0.0 |  |
| 20:45:06.66 | S7 | 194 |  | 10.0 | 20.1 | 6.5 |
| 20:45:07.01 | S7 | 188 | 29951061 | 10.0 (last known) | 20.5 | 6.5 |
| 20:45:07.35 | S8 | 191 | 29951060 | 50.0 | 3.9 | 3.9 |
| 20:45:09.96 | S8 | 194 |  | 35.0 | 6.5 |  |
| 20:45:10.68 | S8 | 188 | 29951061 | 35.0 (last known) | 7.2 |  |
| 20:45:13.90 | S8 | 194 |  | 0.0 | ? | 3.9 |
| 20:45:17.28 | S9 | 191 | 29951060 | 90.0 | 0.0 |  |
| 20:45:21.38 | S9 | 191 | 29951060 | 70.0 | 4.1 | 4.1 |
| 20:45:24.08 | S9 | 194 |  | 60.0 | 6.8 |  |
| 20:45:24.73 | S9 | 188 | 29951061 | 60.0 (last known) | 7.5 |  |
| 20:45:27.87 | S9 | 188 | 29951061 | 55.0 (last known) | 10.6 | 3.1 |
| 20:45:28.14 | S9 | 194 |  | 45.0 | 10.9 | 4.1 |
| 20:45:30.88 | S9 | 194 |  | 35.0 (last known) | 13.6 | 2.7 |
| 20:45:31.16 | S9 | 188 | 29951061 | 35.0 (last known) | 13.9 | 3.3 |
| 20:45:33.73 | S9 | 191 | 29951060 | 15.0 | 16.4 | 12.3 |
| 20:45:37.09 | S9 | 194 |  | 0.0 | ? | 6.2 |
| 20:45:41.03 | S2 | 191 | 29951060 | 95.0 | 0.0 |  |
| 20:45:45.21 | S2 | 191 | 29951060 | 55.0 | 4.2 | 4.2 |
| 20:45:47.98 | S2 | 194 |  | 35.0 | 7.0 |  |
| 20:45:48.51 | S2 | 188 | 29951061 | 35.0 (last known) | 7.5 |  |
| 20:45:51.53 | S2 | 194 |  | 0.0 | ? | 3.5 |
| 20:45:52.82 | S5 | 191 | 29951060 | 90.0 | 0.0 |  |
| 20:45:54.93 | S4 | 194 |  | 20.0 | 1.4 |  |
| 20:45:55.38 | S4 | 188 | 29951061 | 20.0 (last known) | 1.8 |  |
| 20:45:55.57 | S5 | 191 | 29951060 | 70.0 | 2.7 | 2.7 |
| 20:45:59.58 | S5 | 188 | 29951061 | 65.0 (last known) | 6.8 |  |
| 20:45:59.68 | S5 | 194 |  | 55.0 | 6.9 |  |
| 20:46:02.42 | S5 | 194 |  | 45.0 | 9.6 | 2.7 |
| 20:46:02.86 | S5 | 188 | 29951061 | 45.0 (last known) | 10.0 | 3.3 |
| 20:46:03.68 | S3 | 191 | 29951060 | 80.0 | 1.4 |  |
| 20:46:06.69 | S3 | 191 | 29951060 | 50.0 | 4.5 | 3.0 |
| 20:46:06.80 | S5 | 194 |  | 30.0 | 14.0 | 4.4 |
| 20:46:07.07 | S5 | 188 | 29951061 | 30.0 (last known) | 14.2 | 4.2 |
| 20:46:08.16 | S5 | 191 | 29951060 | 20.0 | 15.3 | 12.6 |
| 20:46:09.83 | S3 | 188 | 29951061 | 40.0 (last known) | 7.6 |  |
| 20:46:39.05 | S7 | 191 | 29951060 | 10.0 | 2.9 |  |
| 20:47:05.98 | S10 | 191 | 29951060 | 90.0 | 0.0 |  |
