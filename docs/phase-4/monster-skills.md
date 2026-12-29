# Monster skills: what the data and the official session say, and what the server does

Phase 4 Task 38c, 2026-12-22. Sources in the order of K224: our capture and client data first, then the web (`docs/research/web/2026-12-22-monster-skills.md`), HDKO last. Follows the correction in [re-monster-skills.md](re-monster-skills.md): the turns of `npc_agree_mode` carry the skill ids, the montages of `ai.AttackSetting` are the basic attack only.

Two ways a monster uses a skill:

1. **A field monster has no cast.** At the moment of a swing its skill lands instead of the hit (section 2, observed).
2. **A monster with turns casts them** (`npc_agree_mode`, section 1): shown first, landing later. Recorded once, on 2026-12-22, for one monster: the Snowman 62002 (section 2b). **Everything about the turns of any other monster is guessed from it and from the column names.**

## 1. The turns: `npc_agree_mode`

Names and values are the client's (`AgreeTringerInfo`, `AIAgreeModeAtack`). "Note" = the developers' own Turkish note inside a skill's name in `MAGIC`.

| Column | Meaning | Evidence | Used |
|---|---|---|---|
| `turn_index` | the health stage the monster is in, from 0 | Patch note 4.2.0: Frosthorn and Gor'Khan call 5 fists below 30 % "of each health stage", 10 in the last. Their rows: 5 turns, each a summon at 10 to 30 %, count 5, in the last turn 10 | yes; the stage stays 0 until Phase 7 |
| `trigger_info` | 0 after a wait, 1 after a random wait, 2 inside a share of the health | enum names | yes |
| `health_threshold`, `minimum_health_threshold` | upper and lower share, a fraction | K63; the two rows with 70 and 40 have no skill | yes |
| `health_trigger_minimum_wait_seconds`, `..._maximum_...` | the wait of a health row, drawn anew for each cast | rows with a count of 100 or 1000 and a pair such as 15 to 25: the row repeats | yes, guessed as seconds; the Snowman casts more often (section 2b) |
| `health_trigger_wait_seconds` | open | the Snowman's two rows hold 30 and cast from the first damage on, every few seconds: no visible effect | no: the row runs without it |
| `trigger_wait_seconds` | the wait of a time row; where it is 0 the random pair, else the range pair | each running time row but Spikedfang's sets exactly one of the three | yes, guessed |
| `random_minimum_wait_seconds`, `random_maximum_wait_seconds` | the wait of a random row | names | yes; the goblins' pair 10 to 0 is no pair |
| `maximum_trigger_count` | casts in one life | name, the RE peer's reading | yes |
| `mode` 0 `TargetRegionSkill` | an area at the place the target stands at | note: "throws it at the region of the chosen target (like a mage's area)" | yes |
| 1 `CenterRegionSkill` | an area around the monster | note: "comes out at the boss's centre, damages what is around" | yes |
| 2 `RandomRegionSkill` | `region_skill_count` areas within `trigger_radius`, one after the other | notes: "7 to 8 come out around it", "they fall at random for 15 to 20 seconds"; the rows hold 7 | yes |
| 3 `MultiAtackSkill` | `region_skill_count` players within `trigger_radius` at once | note: "throws at 10 people around it"; that row holds 10 | yes |
| 4 `FlaySkill` | a flying skill at the target | notes: "Flying Skill" | yes |
| 12 `AtakSkill` | a skill at the target | note: "bursts right inside the man" | yes; its count of 7 is open, one cast at the target |
| 11 `RangeAgree` | open: a flying attack, but when it fires is not known | notes only | **no** |
| 5, 6, 13 to 19 | flight, summons, help, monuments | enum names | Phase 7 |
| `range_agree_distance` | how far the target may be | 10 to 30 m on the flying skills | yes, guessed as "within" |
| `trigger_radius` | the distance for places and players; the radius of an area whose skill has none | note of the Centaur's stun, "everyone around it": its skill has radius 0, the row 1000 | yes |
| `is_debuff_agree_mode` | open: set on 35 flying rows, 13 of them beside an equal row without it | none | **no**: the row is held |
| `random_maximum_player_attack` | open: 4 beside `region_skill_count` 10, 9 beside 1 | contradicts "10 people" as a count of players | no |
| `send_notify`, `wait_animation` | presentation | names | no; the monster stands while its cast is shown |
| `trigger_animation_path` | the montage of the skill | named in every recorded call of the Snowman | yes (import needed, content 0132) |
| `trigger_effect_path`, `trigger_niagara_path` | the mark of an area on the ground | names, and the asset of Overlord's areas is a "decal" (`P_Monster_DecalBoss`); never captured | only to give such an area the longer warning |

**589 rows:** 304 run, by 95 monsters. Held: 173 no cast (summons, flight, monuments: Phase 7), 50 without a usable wait (48 goblin rows, one of Razorclaw, one of Lizard Dragon 900130), 35 with the debuff flag, 18 `RangeAgree`, 5 without a skill, 4 without a radius. The reasons are `HeldTurn` in `ro-content`; the real-snapshot test holds the numbers.

### Table by monster (health stage 0)

Damage is the table value before resistance. "HP a to b %, every ..." casts at once when the health enters the share, then after each wait. "Spawns" is the level's spawners; **Haddar, Hagard and Death Valley are switched on by Phase 5's branch**, so on this branch only Protean's Lizard Dragon casts by turns.

| Monster (ids) | Spawns | Action | Skill | Effect in the table | When |
|---|---|---|---|---|---|
| Diabolic Dragon (12036) | no spawner | area around itself | 29951070 | 3,570 fire, 1,000 over 20 s, radius 1000 | every 20 to 60 s |
|  |  | area on the target | 29951069 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 120 s |
|  |  | area around itself | 29951068 | 4,535 lightning, 1,000 over 3 s, radius 1000, stun 3 s | HP 10 to 50 %, every 30 to 60 s |
|  |  | range | 29951067 | 4,085 lightning, 1,000 over 3 s, stun 3 s | held: mode RangeAgree |
|  |  | flying, target, target within 20 m | 29951066 | 4,185 lightning, 1,000 over 3 s, stun 3 s | held: debuff flag |
| Centaur Chieftain (20001, 20101) | Death Valley | area around itself | 29951151 | 4,235 lightning, 1,000 over 3 s, stun 3 s | HP 10 to 30 %, every 20 to 40 s |
|  |  | flying, target, target within 10 m | 29951148 | 3,725 fire | held: debuff flag |
|  |  | area on the target | 29951150 | 4,070 fire, radius 1000 | every 30 to 60 s |
|  |  | 10 areas around it | 29951149 | 5,070 fire, radius 1000 | held: no radius |
|  |  | flying, target, target within 10 m | 29951148 | 3,725 fire | every 3 to 5 s |
| Lizard Dragon (20002, 20102) | Death Valley, Protean | area around itself | 29951138 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 40 to 120 s |
|  |  | area around itself | 29951137 | 4,070 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 25 to 50 s |
|  |  | flying, target, target within 30 m | 29951136 | 6,185 fire, 1,000 over 20 s | held: debuff flag |
|  |  | flying, target, target within 20 m | 29951136 | 6,185 fire, 1,000 over 20 s | every 3 to 5 s |
| Cobra King (20003, 20103) | Death Valley | range | 29951142 | 5,238 fire, 1,000 over 20 s | held: mode RangeAgree |
|  |  | area on the target, target within 25 m | 29951141 | 6,070 fire, 1,000 over 20 s, radius 1000 | HP 10 to 30 %, every 20 to 30 s |
|  |  | flying, target, target within 25 m | 29951140 | 6,185 ice, 1,000 over 5 s | held: debuff flag |
|  |  | range | 29951139 | 7,185 ice, 1,000 over 5 s | held: mode RangeAgree |
| Overlord (20004, 20104, 20104_0) | Death Valley | area around itself | 29951144 | 6,800 ice, radius 1000, speed to 30 % for 5 s | every 50 to 120 s |
|  |  | area on the target | 29951143 | 6,800 ice, radius 1000, speed to 30 % for 10 s | HP 10 to 50 %, every 20 to 40 s |
| Bloodspiller (20005, 20105) | Death Valley | area on the target | 29951147 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951146 | 5,070 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951145 | 4,038 fire, 1,000 over 20 s | every 40 to 70 s |
| Cobrak (20005_0, 891700) | no spawner | area on the target | 29951147 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951146 | 5,070 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951145 | 4,038 fire, 1,000 over 20 s | every 40 to 70 s |
| Phoenix (20006, 20106) | Death Valley | area around itself | 29951071 | 7,070 fire, 1,000 over 20 s, radius 1000 | every 20 to 120 s |
| Wyvern (20007) | Death Valley | area on the target | 29951243 | type 18 | held: the engine has no such effect |
| Razorclaw (20008) | Death Valley | 7 areas around it | 29951153 | 1,800 ice, radius 1000, speed to 30 % for 10 s | every 60 to 120 s |
|  |  | flying, target, target within 30 m | 29951156 | 1,000 | held: debuff flag |
|  |  | flying, target, target within 10 m | 29951156 | 1,000 | held: no wait |
| Spider Queen (20009, 20109) | Death Valley | area on the target | 29951155 | 6,800 ice, radius 1000, speed to 30 % for 10 s | every 45 to 120 s |
|  |  | throw at up to 10 players | 29951154 | 4,235 lightning, 1,000 over 3 s, stun 3 s | HP 10 to 50 %, every 0 to 20 s |
| Frosthorn (20012) | no spawner | area around itself | 29951440 | 24,070 fire, radius 1000 | every 10 to 20 s |
| Gor'Khan (20013) | no spawner | area around itself | 29951442 | 24,070 fire, radius 1000 | every 10 to 20 s |
| Macebearer (20030) | no spawner | area around itself | 29951434 | 15,070 fire, radius 700 | HP 10 to 80 %, every 10 to 20 s |
| Plague Beast (20222) | no spawner | area on the target | 29951147 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951146 | 5,070 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951145 | 4,038 fire, 1,000 over 20 s | every 40 to 70 s |
| Lizard Dragon (21000) | no spawner | area on the target | 29951243 | type 18 | held: the engine has no such effect |
| Thunderbreath (21001, 21002) | Death Valley | area around itself | 29951079 | 3,570 fire, 1,000 over 20 s, radius 1000 | every 20 to 60 s |
|  |  | area on the target | 29951078 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 120 s |
|  |  | area around itself | 29951077 | 4,085 lightning, 1,000 over 3 s | HP 10 to 50 %, every 30 to 60 s |
|  |  | range | 29951076 | 4,185 lightning, 1,000 over 3 s | held: mode RangeAgree |
|  |  | flying, target, target within 20 m | 29951075 | 4,535 lightning, 1,000 over 3 s, radius 1000 | held: debuff flag |
| Demon (21006, 98003) | not served: InfernoTemple | area around itself | 29951095 | 10,170 fire, radius 800 | every 10 to 50 s |
|  |  | area around itself | 29951095 | 10,170 fire, radius 800 | HP 10 to 50 %, every 5 to 50 s |
| Necromancer (60014) | Death Valley | area on the target | 29951159 | 2,500 fire, radius 1000 | HP 10 to 90 %, every 15 to 25 s |
|  |  | target | 29951160 | 2,000 | every 15 to 30 s |
| Undead King (60016, 70010) | Death Valley, Haddar, Hagard | area on the target | 29979297 | 4,500 fire, radius 1000 | HP 10 to 90 %, every 15 to 25 s |
|  |  | area on the target | 29979296 | 5,000 fire, radius 1000 | every 15 to 30 s |
| Santa Claus (62001, 62005) | Death Valley | area on the target | 29951063 | 500 fire, 100 over 20 s, radius 1000 | HP 10 to 90 %, every 20 to 30 s |
|  |  | target, target within 30 m | 29951062 | 1,000 lightning | HP 10 to 90 %, every 20 to 30 s |
| Snowman (62002) | no spawner | area around itself | 29951060 | 100 fire, 100 over 20 s, radius 1000 | HP 10 to 90 %, every 10 to 20 s |
|  |  | flying, target, target within 6 m | 29951061 | 85 fire, 100 over 20 s | HP 10 to 90 %, every 10 to 20 s |
| Bloodspiller (70024) | Haddar, Hagard | area on the target | 29951043 | 2,770 fire, 700 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951042 | 2,770 fire, 700 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951041 | 2,238 fire, 700 over 20 s | every 40 to 70 s |
| Lord of the Undead (70025) | Haddar, Hagard | area on the target | 29979297 | 4,500 fire, radius 1000 | HP 10 to 90 %, every 15 to 25 s |
|  |  | area on the target | 29979296 | 5,000 fire, radius 1000 | every 15 to 30 s |
| Bael (70033) | Death Valley | area on the target | 29951407 | 12,170 fire, radius 1000 | every 10 to 25 s |
|  |  | area on the target | 29951407 | 12,170 fire, radius 1000 | HP 10 to 50 %, every 10 to 50 s |
| Venomspiller (90033) | not served: ClanDungeon | area on the target | 29951043 | 2,770 fire, 700 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951042 | 2,770 fire, 700 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951041 | 2,238 fire, 700 over 20 s | every 40 to 70 s |
| Venomspiller (90034) | not served: ClanDungeon | area on the target | 29951040 | 2,970 fire, 800 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951103 | 2,970 fire, 800 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951102 | 2,438 fire, 800 over 20 s | every 40 to 70 s |
| Venomspiller (90035) | not served: ClanDungeon | area on the target | 29951101 | 3,170 fire, 900 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951100 | 3,170 fire, 900 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951099 | 2,638 fire, 900 over 20 s | every 40 to 70 s |
| Venomspiller (90036, 90065) | not served: ClanDungeon | area on the target | 29951098 | 3,370 fire, 1,000 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951097 | 3,370 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951096 | 2,838 fire, 1,000 over 20 s | every 40 to 70 s |
| Diabolic Dragon (90037) | not served: ClanDungeon | area around itself | 29951094 | 2,670 fire, 700 over 20 s, radius 1000 | every 20 to 60 s |
|  |  | area on the target | 29951093 | 4,170 fire, 700 over 20 s, radius 1000 | every 120 s |
|  |  | area around itself | 29951092 | 3,185 lightning, 700 over 3 s | HP 10 to 50 %, every 30 to 60 s |
|  |  | range | 29951091 | 3,385 lightning, 700 over 3 s | held: mode RangeAgree |
|  |  | flying, target, target within 20 m | 29951090 | 3,635 lightning, 700 over 3 s, radius 1000 | held: debuff flag |
| Diabolic Dragon (90038) | not served: ClanDungeon | area around itself | 29951089 | 2,970 fire, 800 over 20 s, radius 1000 | every 20 to 60 s |
|  |  | area on the target | 29951088 | 4,470 fire, 800 over 20 s, radius 1000 | every 120 s |
|  |  | area around itself | 29951087 | 3,485 lightning, 800 over 3 s | HP 10 to 50 %, every 30 to 60 s |
|  |  | range | 29951086 | 3,685 lightning, 800 over 3 s | held: mode RangeAgree |
|  |  | flying, target, target within 20 m | 29951085 | 3,935 lightning, 800 over 3 s, radius 1000 | held: debuff flag |
| Diabolic Dragon (90039) | not served: ClanDungeon | area around itself | 29951084 | 3,270 fire, 900 over 20 s, radius 1000 | every 20 to 60 s |
|  |  | area on the target | 29951083 | 4,770 fire, 900 over 20 s, radius 1000 | every 120 s |
|  |  | area around itself | 29951082 | 3,785 lightning, 900 over 3 s | HP 10 to 50 %, every 30 to 60 s |
|  |  | range | 29951081 | 3,985 lightning, 900 over 3 s | held: mode RangeAgree |
|  |  | flying, target, target within 20 m | 29951080 | 4,235 lightning, 900 over 3 s, radius 1000 | held: debuff flag |
| Diabolic Dragon (90040, 90066) | not served: ClanDungeon | area around itself | 29951079 | 3,570 fire, 1,000 over 20 s, radius 1000 | every 20 to 60 s |
|  |  | area on the target | 29951078 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 120 s |
|  |  | area around itself | 29951077 | 4,085 lightning, 1,000 over 3 s | HP 10 to 50 %, every 30 to 60 s |
|  |  | range | 29951076 | 4,185 lightning, 1,000 over 3 s | held: mode RangeAgree |
|  |  | flying, target, target within 20 m | 29951075 | 4,535 lightning, 1,000 over 3 s, radius 1000 | held: debuff flag |
| Medusa (90052, 90053, 90054, 90055 and 1 more) | not served: ClanDungeon | target | 29951064 | 2,500 lightning, stun 3 s | every 10 to 15 s |
| Lizard Dragon (91033) | not served: SoloDungeon | area around itself | 29951056 | 2,570 fire, 700 over 20 s, radius 1000 | every 40 to 120 s |
|  |  | area around itself | 29951055 | 2,070 fire, 700 over 20 s, radius 1000 | HP 10 to 50 %, every 25 to 50 s |
|  |  | flying, target, target within 30 m | 29951054 | 3,185 fire, 700 over 20 s | held: debuff flag |
| Lizard Dragon (91034) | not served: SoloDungeon | area around itself | 29951053 | 2,770 fire, 800 over 20 s, radius 1000 | every 40 to 120 s |
|  |  | area around itself | 29951052 | 2,270 fire, 800 over 20 s, radius 1000 | HP 10 to 50 %, every 25 to 50 s |
|  |  | flying, target, target within 30 m | 29951051 | 3,385 fire, 800 over 20 s | held: debuff flag |
| Lizard Dragon (91035) | not served: SoloDungeon | area around itself | 29951050 | 2,970 fire, 900 over 20 s, radius 1000 | every 40 to 120 s |
|  |  | area around itself | 29951049 | 2,470 fire, 900 over 20 s, radius 1000 | HP 10 to 50 %, every 25 to 50 s |
|  |  | flying, target, target within 30 m | 29951048 | 3,585 fire, 900 over 20 s | held: debuff flag |
| Lizard Dragon (91036, 91236) | not served: SoloDungeon | area around itself | 29951047 | 3,170 fire, radius 1000 | every 40 to 120 s |
|  |  | area around itself | 29951046 | 2,670 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 25 to 50 s |
|  |  | flying, target, target within 30 m | 29951045 | 3,785 fire, 1,000 over 20 s | held: debuff flag |
| Goblin Archer (92013, 92113, 92213, 92313 and 6 more) | not served: KalebDungeon, SwampDungeon | flying, target | 29979082 | 1,185 fire, 200 over 20 s | held: no wait |
| Goblin Rogue (92014, 92114, 92214, 92314 and 10 more) | not served: KalebDungeon, SwampDungeon | flying, target | 29979083 | 1,285 fire, 200 over 20 s | held: no wait |
| Goblin Scout (92015, 92115, 92215, 92315 and 1 more) | not served: SwampDungeon | area on the target | 29979085 | 800 fire, radius 1000 | every 3 to 10 s |
|  |  | flying, target | 29979084 | 985 fire, 200 over 20 s | held: no wait |
| Goblin Ranger (92016, 92116, 92216, 92316 and 15 more) | not served: KalebDungeon, SwampDungeon | flying, target | 29979081 | 1,085 fire, 200 over 20 s | held: no wait |
| Thalgor (94011) | no spawner | 20 areas around it | 29951762 | 24,070 fire, radius 100 | HP 10 to 90 %, every 10 to 20 s |
| Kaleb's Servant (95001, 95002, 95003, 95004 and 1 more) | not served: KalebDungeon | area on the target | 29951429 | 13,070 fire, radius 2000 | HP 10 to 90 %, every 25 to 40 s |
| Macebearer (95221, 95225) | not served: KalebDungeon | area on the target | 29951438 | 10,070 fire, radius 700 | HP 10 to 80 %, every 10 to 20 s |
|  |  | area on the target | 29951438 | 10,070 fire, radius 700 | every 10 to 20 s |
| Macebearer (95222) | not served: KalebDungeon | area on the target | 29951437 | 11,070 fire, radius 700 | HP 10 to 80 %, every 10 to 20 s |
|  |  | area on the target | 29951437 | 11,070 fire, radius 700 | every 10 to 20 s |
| Macebearer (95223) | not served: KalebDungeon | area on the target | 29951436 | 12,070 fire, radius 700 | HP 10 to 80 %, every 10 to 20 s |
|  |  | area on the target | 29951436 | 12,070 fire, radius 700 | every 10 to 20 s |
| Macebearer (95224) | not served: KalebDungeon | area on the target | 29951435 | 13,070 fire, radius 700 | HP 10 to 80 %, every 10 to 20 s |
|  |  | area on the target | 29951435 | 13,070 fire, radius 700 | every 10 to 20 s |
| Spikedfang (95231, 95232, 95233, 95234 and 1 more) | not served: KalebDungeon | flying, target, target within 15 m | 29951001 | 4,185 fire | every 5 s |
| Kaleb (95301, 95302, 95303, 95304 and 1 more) | not served: KalebDungeon | area around itself | 29951433 | 15,070 fire, radius 1000 | HP 60 to 90 %, every 30 to 50 s |
|  |  | area around itself | 29951432 | 19,070 fire, radius 500 | every 30 to 50 s |
|  |  | throw at up to 1 players | 29951431 | 5,000 fire, 5,000 over 10 s | HP 10 to 30 %, every 20 to 50 s |
|  |  | throw at up to 1 players | 29951430 | 20,000 fire | every 40 to 80 s |
| Shallow Fever (96001, 96002, 96003, 96004 and 2 more) | not served: ClanBoss | area around itself | 29951059 | 18,570 fire, radius 1300 | every 30 to 120 s |
|  |  | area on the target | 29951058 | 24,770 fire, radius 1000 | every 60 s |
|  |  | area around itself | 29951057 | 20,070 fire, radius 1300 | HP 10 to 50 %, every 30 to 60 s |
| Demonologist (98001) | not served: InfernoTemple | area around itself | 29951095 | 10,170 fire, radius 800 | every 10 to 50 s |
|  |  | area around itself | 29951095 | 10,170 fire, radius 800 | HP 10 to 50 %, every 5 to 50 s |
|  |  | area around itself | 29951095 | 10,170 fire, radius 800 | HP 60 to 90 %, every 5 to 50 s |
| Demon Beast (98002) | not served: InfernoTemple | area around itself | 29951095 | 10,170 fire, radius 800 | every 10 to 50 s |
|  |  | area around itself | 29951095 | 10,170 fire, radius 800 | HP 10 to 50 %, every 5 to 50 s |
| Demones (98004) | not served: InfernoTemple | area around itself | 29951406 | 12,170 fire, radius 1000 | every 10 to 50 s |
|  |  | area around itself | 29951406 | 12,170 fire, radius 1000 | HP 10 to 50 %, every 5 to 50 s |
| Gece_Muhafizi (200001) | no spawner | area on the target | 29951147 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 60 to 80 s |
|  |  | 7 areas around it | 29951146 | 5,070 fire, 1,000 over 20 s, radius 1000 | HP 10 to 50 %, every 20 to 50 s |
|  |  | target, target within 30 m | 29951145 | 4,038 fire, 1,000 over 20 s | every 40 to 70 s |
| Lizard Dragon (900130) | no spawner | area around itself | 29951138 | 5,070 fire, 1,000 over 20 s, radius 1000 | every 15 s |
|  |  | area around itself | 29951137 | 4,070 fire, 1,000 over 20 s, radius 1000 | held: no wait |
|  |  | flying, target, target within 30 m | 29951136 | 6,185 fire, 1,000 over 20 s | held: debuff flag |

## 2. What the official sessions show

### 2a. 2026-12-12: field monsters

`ro-pcap walk-tcp` over all frames of `phase3-official-20261212-173003` (the priest of `docs/phase-3/official-session-mining.md`, level 82). Six other captures hold no skill of a monster.

| Finding | Samples |
|---|---|
| **No monster is ever the caster of an s2c 0x19**: a skill of a field monster has no cast record | 0 of 616 |
| The skill comes with an ordinary swing: s2c 0x26 with type 5 and no skill, about 0.75 s later the skill **and no hit** | 50 of 50 |
| Mountain Harpie L60: 237 swings, 176 hits, 15 nothing, **46 `Curse I`** (29979225) | 19.4 % |
| Cunning Harpie L63: 25 swings, 21 hits, **4 `Curse II`** (29979224) | 16 % |
| Lizardman L61: 2 skills named `Seer` (29951106) on another player. A skill row named `Lizardman` exists and is not the one: **a matching name proves nothing** | 2 |
| Every victim gets s2c 0x14 with the skill | 52 of 52 |
| A curse: 0x14, then 0x08/0x03 (poison, inflicted), then 0x25/0x01 | 50 of 50 |
| Its steps: every 2 s; `Curse I` 11, 12 or 13, `Curse II` 23, 24 or 25, and in both now and then a curse that steps by 1 | 646 steps, 58 of 1 |
| **The defence does not matter:** the harpies' hits fell from a mean of 639 to about 400 when the priest's defence rose, the steps stayed | 17 and 534 steps |
| Curses of one harpy run side by side, each with its own amount | up to 6 steps in one moment |
| A curse ends at the step after its harpy's death: 0x08/0x03 (poison, cured) and 0x11 with `slot_flag` 3, the skill and `kind` 0, when it was the last | 7 of 7, 0.1 to 1.9 s after the death |

**The chance is per swing.** 50 of 262 swings are 19.1 % (95 %: 14.8 to 24.3). The template's wait between skills (1 to 20 s, mean 10.5) would give about 29 casts in the 325 s of these swings, not 50. HDKO rolls 20.

**The damage of a monster's spell** is the engine's formula F9 without the part that folds in the caster's attack and the target's defence. It also leaves out the constant part (a player's magic power of 100): the Snowman's skills show one straight share of the table value (2b). With a resistance of 80 it gives steps of 11 and 23 to 24; the priest's resistance is not known. For a player's spell nothing changed.

### 2b. 2026-12-22: the Snowman's turns

Client build 2026-12-17, a level 70 Snowman 62002 with 200 HP, 15 fights, 94 calls on its channel. **It is the only monster whose turns were ever recorded, and only 4 of its casts hit the recording player.**

| Finding | Samples |
|---|---|
| Area `Snowball Explosion` 29951060 (`CenterRegionSkill`): one `MultiCastAgreeAlanSkill` with the montage, one place and the skill; the damage 1.0 s later | 33 calls, 1 clear delay |
| Throw `Charcoal Throw` 29951061 (`FlaySkill`): `MultiCastAgreModePlayAnim` with the montage, 0.45 s later (median) `AIFlyAtack` with the skill, place and target pawn, `isTargetEffect` false; the damage in the same moment | 32 and 29 calls |
| No s2c 0x19 and no s2c 0x26 belongs to a skill | 0 |
| At the target: 0x14, own HP, 0x08/0x03 (**status `DOT`**, inflicted), 0x25/0x01, then a step every 2 s; the end is 0x08/0x03 (cured) and 0x11 | 4 of 4 |
| Damage: 23 or 24 of 100, 20 of 85, steps of 2 from 100 over 20 s | 4 casts |
| Each cast is a damage over time of its own; it ends with the monster | 1 |
| No stun, though the text of 29951061 promises one; it has no stun row either | 2 |
| No cast at full health; the first one with the first damage | 13 of 15 fights |
| Between two casts of a row 1.9 to 13.8 s, median about 4; the columns say 10 to 20 | - |

**The waits do not fit seconds.** Either the columns are read differently or the server scales them. One monster cannot tell which, so the server reads seconds times `MonsterTurnWaitPercent` (100, guessed; about 25 would fit the Snowman).

## 3. What the server does

- **The swing's skill** (`ai/turns.rs`, `instance/monster_skills.rs`): the rows of `content.npc_swing_skill`; each swing rolls once, and the skills of the monster share the roll. The swing is shown as always; the skill lands in the next tick.
- **A turn's cast** (`ai/turns.rs`): one clock per row. A health row casts when the health enters its share and again after each wait; a time row after its wait from the start of the fight. The monster stands, its call goes out (`npc/skill_calls.rs`), and the skill lands: a throw after `MonsterThrowDelayMs` (450, observed), an area where it was shown after `MonsterAreaHitDelayMs` (1000, observed), or after `MonsterAreaWarningMs` (3000, guessed; patch note 6.0.0 for two bosses) when its row names a mark on the ground. The areas thrown around a monster follow each other every `MonsterRandomAreaIntervalMs` (2500), while it fights on.
- **The calls:** every area uses the Snowman's area call, every skill at a target or at several players its throw calls (guessed for the modes 0, 2, 3 and 12).
- **The status** of a damage over time is poison for a skill of element 6 (the curses) and `DOT` for any other (the Snowman's fire); the split by element is guessed.
- **The skill's own cooldown holds no turn back**, and a turn starts none: the Snowman repeats its area after 2.7 s (median 4.3) at a cooldown of 18.3 s, and its throw after 1.9 s at 2.5 s. Only the waits of the row count. The skill of a swing keeps its cooldown.
- **The landing** (`magic/monster.rs`) is the engine's own validation and landing: range, target rules, damage, damage over time, stun, slow, buffs.
- **What stops it:** death, stun, freeze or sleep of the monster; a target lost, dead, hidden, blinking, in GM mode or out of range. A monster at rest starts all clocks and counts anew. There is no silence in the engine yet.
- **For Phase 7:** a turn that summons or flees is a new arm beside `TurnAim`; the health stage is `TurnMemory::stage`; the record of the stage is `tcp:0x84:actor_ai_hp_turn_update`.

## 4. Skills of field monsters

The rows are in [`npc_swing_skill.md`](../data/tables/npc_swing_skill.md) section 4: on are Mountain Harpie, Cunning Harpie and Lizardman (K241 (3)); the 43 proposals are on too since K280 (content 0178, the user, 2026-12-23), each `guessed` until a recording measures or corrects it.

A name proves nothing: Lizardman lands the skill named `Seer`, though a row named `Lizardman` exists. The strongest proposals are the harpies; the weakest are the fighters, giants and undead, matched by kind and level only. Young Amphibian 50003 has no spawner; Castle Of Defense Door, Hearth of the Castle and Oracle 100000 are objects.

## 5. Balance

Against a player of the monster's level (at most 85) scaled from the observed priest: HP 4,154 and defence 341 at level 82, every resistance 80. "Hit" is the monster's plain hit on it.

| Monster | Hit | Skill at once | Share of the HP | With its damage over time |
|---|---|---|---|---|
| **Bael** L79 (Death Valley) | 2,718 | area 2,918 | **74 %** | - |
| **Lizard Dragon** L68 (Protean) | 1,032 | fireball 1,483, every 3 to 5 s | **47 %** | 55 % |
| | | areas 1,215 and 976 | 39 %, 31 % | 46 %, 39 % |
| Undead King L71 (Death Valley) | 1,343 | areas 1,079 and 1,199 | 32 %, 36 % | - |
| Undead King L64, Lord of the Undead L77 (Haddar, Hagard) | 727, 2,278 | the same areas | 38 to 42 %, 29 to 32 % | - |
| Necromancer L69 | 1,127 | area 599, single 480 | 19 %, 15 % | - |
| Bloodspiller L78 (Haddar, Hagard) | 2,488 | area 664, single 536 | 17 %, 14 % | 21 %, 18 % |
| Death Valley's bosses L88 | **6,160** | 431 to 1,695 | 10 to 39 % | up to 44 % |
| Santa Claus L64 (Death Valley) | - | area 120, single 240 | 4 %, 8 % | - |
| Mountain Harpie, Cunning Harpie | 738, 733 | - | - | 11 and 23 every 2 s for each curse, until it dies |
| The proposals (on since K280) | - | 42 to 719 | 4 to 24 %, highest the giants' `Bash` | curses of 7 to 96 every 2 s |

**No skill kills in one cast. Two casts kill with Bael's area; the Lizard Dragon's fireball needs two and its burn.** A fireball needs a target within 20 m; Bael's area lands 1 s after it is shown. The bosses of level 88 kill with one plain **hit**: that is the guessed `damage` of their stat rows (content 0037), not a skill.

**The waits decide the difficulty**, and nothing else does. The user decided for the data's waits (K243 (2), `MonsterTurnWaitPercent` 100). At 25, the pace of the Snowman, Bael's area would come every 3 to 6 s and the Lizard Dragon's fireball about every second: neither could be fought alone.

**Spider Queen's stun throw can come back to back.** Her row waits 0 to 20 s between two throws, drawn evenly, below 50 % of her health; the stun lasts 3 s, so about one throw in seven follows while the player is still stunned. The data gives no reason for a longer least wait: the skill's cooldown of 2.5 s does not count (above), and the 40 of `health_trigger_wait_seconds` shows no effect on the Snowman, whose rows hold 30. A least wait would be ours, and the user's decision.

## 6. The multicasts of `NPC_C`

| Multicast | Served | Skills |
|---|---|---|
| `MultiCastAgreeAlanSkill`, `MultiCastAgreModePlayAnim`, `AIFlyAtack` | **yes** (section 2b) | every running turn |
| `MultiCastAlanEmiter` (a particle mark at places) | **yes** since P9-457 A3, never captured: after the area's call, one place (guessed) | 9: 29951057, 29951059 (Shallow Fever), 29951143, 29951144 (Overlord), 29951154, 29951155 (Spider Queen), 29951433 (Kaleb), 29951440 (Frosthorn), 29951442 (Gor'Khan), from `trigger_effect_path` |
| `MultiCastAlanNiagra` (the same as Niagara) | **yes** since P9-457 A3, as above | 5: 29951762 to 29951766 (Thalgor), from `trigger_niagara_path` |
| `Multi_PlayMontage`, `Multi_PlaySound` | no, never captured | none known |

**Consequence:** the 14 skills show their mark on the ground with the area (`npc/skill_calls.rs`); whether the official server sends the mark before or after the area's call, and with every place of a several-place area in one call, is not known.

## 7. Open

| Question | Effect today | Next source |
|---|---|---|
| What the wait columns count: seconds do not fit the Snowman | seconds, with a percent to change all of them | a recording of a boss fight |
| `is_debuff_agree_mode`, `RangeAgree`, `random_maximum_player_attack`, the 7 of `AtakSkill` | 53 rows held, one count unused | a recording of a boss fight; the RE peer has no body for them |
| A least time between two stuns of Spider Queen | none: 0 to 20 s as the row says | the user; a recording |
| The health share: the Snowman also cast at 95 % and 5 %, outside its 90 to 10 % (P9-576: the columns are read right, `HpPercent` 0.9 and `MinHpPercent` 0.1 of `MonsterInfoDb`, both ends included, no margin; at least two rules fit the four casts, see `docs/phase-3/guessed-values.md`) | the share as the row says, checked before every cast (guessed) | a recorded fight of a monster with a casting row of 0.5 to 0.1 (78 rows): a cast above 50 % or not |
| Thalgor's 20 areas take 50 s at 2.5 s each; the note on a like skill says 15 to 20 s for 7 | 2.5 s for every row | a recording |
| The calls of the modes 0, 2, 3 and 12, and the marks on the ground | as the Snowman's two; no marks | a recording of Overlord or Spider Queen |
| The 1-step curse, about one in eleven | not rolled: every curse steps by its amount | the resistance roll of the official server |
| The first step of a damage over time came 0.3 to 0.7 s after the Snowman's hit, ours after 2 s | up to one step less | more hits |
| `success_rate` 30 of the Oracle, Soothsayer, Black Mummy and Stun rows; whether `Stun` stuns (its rows hold no stun) | not read as a chance; damage only | a recording in Lunaskar |
| The swing's skill lands with the swing, not 0.75 s later | as our plain hits do | - |
