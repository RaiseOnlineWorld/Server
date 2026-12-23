# HDKO magic engine study: cast pipeline, magic types and buff model mapped onto Rise (K138)

**Task:** research for plan Tasks 24, 25, 28, 29 and 31 (`docs/superpowers/plans/2026-12-11-phase-3-combat.md`). **Decisions and rules:** K138, K40, K33, K53, K96, K111, R-PROTO-1/2/10, R-ARCH-1/2/3/8, R-RUST-3, R-DATA-6. Written 2026-12-12. No code, no catalog change.

**Status of every HDKO point: design reference, not evidence (K138, K40).** HDKO is a C++ Knight Online (KO) server that ports the KO "2369" reference server line by line. Its wire format is KO's and is never taken. Every value or formula below that comes from HDKO is `guessed (HDKO)` and needs a line in `docs/phase-3/guessed-values.md` when a task uses it (R-PROTO-10). Rise facts are cited from the Rise documents and data, with their own status.

**Short names.** `ME` = `C:/ko/hdko/Server/game/magic/MagicEngine.cpp`; `Upc` = `hdko/game/unit/Upc.cpp`; `Unit.h`, `Unit.cpp` = `hdko/game/unit/`; `CM` = `hdko/game/math/CombatMath.cpp`; `K/` = `hdko/game/common/constants/`; `hdko-doc/` = `hdko/docs/server/`. `blk3` = `docs/phase-3/blockers.md`; `off3` = `docs/phase-3/observation-offline.md`; `enum3` = `docs/phase-3/enum-review.md`; `proto3` = `docs/phase-3/observation-protocol.md`; `tables/` = `docs/data/tables/`; `ram/` = `data/builds/2026-12-04/dump_ram_*.jsonl` (the imported client tables). "2369 `:n`" is a line of the KO 2369 source as HDKO's comments quote it; that source is not on this machine.

**Verdicts.** Each item ends with one of: **take** (use the structure as it is), **adapt** (use the idea, change the named part), **do not take**.

## 1. Findings to read first

These change how the rest is read. Items 1 to 3 are new evidence found in this study; they are hand-offs, not catalog changes (section 9).

1. **The Rise client drives the cast phases, as a KO client does.** In the prototype's decoded official streams (`C:/riseonlinepoc/logs/decoded/*.jsonl`: the five zone TCP streams S2-D1, S2-D2, S2-L, D6A-L and D6A-V of `off3` §0; local files, only counts and client table ids are quoted):
   - c2s 0x19: 12 records for 11 casts. Ten `Sprint` casts (`CastTime` 0) send one record whose first byte after the opcode is 1. The one `Chosen` cast (`CastTime` 15, D6A-L) sends **two**: first byte 1, later first byte 3. Eleven s2c 0x20 successes answer the eleven casts. In D6A-L the cast-start s2c 0x19 is frame 31722, the second request frame 31946 and the result frame 31960 (`off3` §2). The stream counts of `off3` §2 are consistent with this: c2s 0x19 exceeds s2c 0x20 only by one or two, in streams that hold cast-bar casts (D6A-L 3 and 2, D4-D 7 and 6, D6B-D2 9 and 7).
   - s2c 0x19: 95 frames. The byte the catalog calls `hit_type` is 1 in 91 frames and 3 in 4. For three area damage spells of one other player (`Sun Blast`, `Hellfire`, `Fire Blow`; type 3, `CastTime` 15) the frames come in pairs: 1, then 3. The fourth 3 is a single-target damage spell (`Last Rage`) seen only at its landing. Buffs, cures, stealth and potions with a cast time show only 1 (33 frames); instant skills show only 1 (55 frames).
   - These are the values of KO's magic phase: 1 casting, 3 effecting. The Rise client enum `MagicOpcodeBluePrint` has the same names and values (`enum3:206`). `enum3:53-54` lists both bytes as open (`caster_type` "observed 1 and 3", `hit_type`).
   - Consequence: a cast-bar skill is opened by one request and landed by a second request that the **client** sends when its cast bar ends. An instant skill is landed by its only request. HDKO's cast state machine therefore fits Rise closely. Plan Task 25's `CastPhase::Casting { fires_at }` (a cast the server fires on its own clock) does not match this evidence (R-PROC-2: the controller decides).
   - Strength: the c2s pair is one sample; the s2c pairs are three. Session A's `Healing Spring` casts (`CastTime` 15, `proto3` `#a4`) will repeat it.
2. **`MAGIC.CastTime` and `MAGIC.Range` are not in the units `blk3:80` states.** `ram/MAGIC`: `CastTime` takes the values 0, 5, 10, 11, 13, 15, 16, 17, 19, 20, 30, 40; `Range` takes 0, 2, 3, 4, 5, 7, 10, 15, 20, 25 (471 rows), 28, 30, 33, 35, 45, 100, 2500, 10000, 300000. Seconds would give 15 s cast bars and centimetres a 25 cm spell range. The numbers are KO's: cast time in tenths of a second, range in metres (`tables/magic.md:31`: HDKO stores 15 and 43 for plain skill 109535, Rise 15.0 and 4.3). Only `ReCastTime` was rescaled to seconds (verified, `tables/magic.md:57`). The **radius** columns of `MAGIC_TYPE3/4/7` are centimetres where a text proves it (1000 = "10 meter radius", `tables/magic_type_3.md:42`). So one skill mixes metres (`cast_range`) and centimetres (`radius`). `tables/magic.md:212,215` keep both units open; two wire samples (15.0 → 1.44 s, 20.0 → 1.36 s) fit no single scale.
3. **The maximum MP formula is KO 2369's `INT + 30` form, not HDKO's code.** `off3:266` left it open. With `t = INT + 30` (base + item bonus): `coef.mp × level² × t + 0.1 × level × 2 × t + t / 5 + 20`, integer division in `t / 5`, result truncated. P57 (level 57, INT 79): 1814.81 → 1814, observed 1814. P82 (level 82, INT 83): 3034.92 → 3034, observed 3336 − 302 item = 3034. Two of two exact; float division gives 1815 and 3035 and fails. HDKO's code (`Upc:5474-5475`, no `+ 30`, no `× 2`) gives 871 and 1554. HDKO's own note names the `+ 30` (`hdko/docs/bot/10-legacy-25xx-behaviour.md:416`). Status: fitted to two points of one class, `guessed` until session B `#b4`.
4. **Speed: KO 2369's literal rule equals the verified client behaviour; HDKO's improved rule does not.** 2369 keeps one speed amount, assigns it on a speed buff and resets it to 100 when any speed buff ends (quoted at `ME:845-851`, `ME:896-908`). The Rise client has one speed percent, last write wins, and an end resets it to neutral "even while another effect is active" (verified, `docs/phase-1/gap-list.md` G-P3-14). HDKO replaced this with additive deltas (`Unit.h:722-726`). Take 2369's rule (section 4.6).
5. **Rise has no freeze buff rows.** `ram/MAGIC_TYPE4` has 0 rows of `BuffType` 22. Stun is `BuffType` 47: 76 rows, 75 of them 3 s. 74 stun rows belong to type-3-only skills that do not name type 4 (72 lightning, 2 fire). The enum `Type4SpeedType` still names 22 (`blk3:103`).
6. **Several KO meanings do not hold in Rise data.** `ItemGroup` is a weapon class (9 on 1507 of 1891 rows), not KO's potion marker. `UseStanding`, `HP` and `mStamina` are 0 in every row. Type 6 has one row and no skill. Type 5 has only kinds 3, 4 and 7. `DirectType` 5, warp types 26 and 30 and type-7 arm 1 mean something else (sections 3 and 7).
7. **`SuccessRate` is not a cast success chance.** HDKO never rolls it (`ME:3331-3333`). Rise rows carry 47 (`Chosen`), 50, 80 (`Healing Spring`); every captured cast of such rows succeeded. Only 14 of 714 descriptions with a value other than 0 or 100 name the number.

## 2. The HDKO cast pipeline, step by step

### 2.1 Entry and phases

One KO packet carries a phase byte, the skill, caster, target and seven shorts. `MagicEngine::Cast` (`ME:4224-4729`) switches on the phase.

| HDKO step | HDKO file:line | Rise record that carries it | Open points |
|---|---|---|---|
| Request arrives; unknown skill is dropped silently | `ME:4226-4229` | c2s 0x19 `tcp:0x19:skill_cast`: first byte = phase (finding 1), `cast_mode` (`MagicSendType`: 1 target, 2 ground point, 3 self, 4 party; `blk3:81`), skill id, target or point | The first byte's catalog name and enum link (Task 16). All 12 decoded requests (`Sprint`, `Chosen`) carry mode 2 with a zero point, so mode 2 is not only a ground cast. Rise: an unknown skill is also a violation (R-SEC-3) |
| Target normalised: own id or none → self; an area skill (`Moral` 10 to 13) always becomes a ground cast | `ME:4238-4268` | `cast_mode` selects the form; Rise `SkillMoral` adds 35, 36, 37 as area forms (`catalog/enums/rise/combat_skill.toml:211-247`) | Which Rise morals are ground casts |
| One clock read for the whole pass | `ME:4282-4286` | — | **take** (R-ARCH-8: the injected clock, read once per request) |
| Phase 1 CASTING: validate, charge nothing, show the cast to the neighbourhood | `ME:4289-4300` | s2c 0x19 `skill_damage_hit` with second byte 1, to caster and observers. All 223 captured s2c 0x19 carry a skill id, never a damage value (`off3:219`) | The record's name says "hit"; on the evidence it announces a cast phase |
| Phase 2 FLYING (projectile released): validate; archery pays MP and all arrows once and records them | `ME:4301-4368` | Never captured. Candidates: c2s 0x19 with first byte 2; c2s 0x21/0x01 and 0x21/0x02 (`server_player_magic_attack_arrow_targeted`, `…_no_target`), s2c 0x21 `magic_attack_arrow_apply` (`blk3:92`) | The whole projectile leg; the Priest has no projectile skill (`proto3` §10) |
| Phase 3 EFFECTING: validate, charge, run the effect rows, stamp the cooldown, consume the item, announce | `ME:4369-4662` | c2s 0x19 with first byte 3 for a cast-bar skill; for an instant skill the phase-1 request lands it. Server records in section 2.4 | One c2s sample |
| Cancel own effect (heal over time, buff, transform, stealth; never a debuff) | `ME:4669-4724` | No Rise carrier known | Whether the client can cancel a buff |
| Expiry notice per ended buff | `ME:1932`, `Unit.h:1179-1191` | s2c 0x11 `bp_u8_u32_u8_update` with `slot_flag` 4, the skill id and the `BuffType` (`off3:230`) | — |
| Failure reply with a reason code | `ME:1397` | s2c 0x20 `magic_attack_result`: `is_success` 0, `failed_type` = `SkillFailedType` 0 or 1 (`blk3:74`) | Section 2.5 |

### 2.2 The validation chain, in HDKO's exact order

`MagicEngine::Validate` (`ME:3573-4222`) is **one** function run for all three phases (`ME:4293`, `:4304`, `:4433`). It charges and mutates nothing (`ME:3610-3612`), so a refused cast costs nothing at any phase. The order below is the code's order.

| # | Gate (fails if …) | HDKO file:line | HDKO reply | Rise input | Verdict and open points |
|---|---|---|---|---|---|
| 1 | Event or zone forbids the skill (six KO rules; two stand here, before the cast bar can open, the others after gates 3 and 7) | `ME:3580`, `:3600`, `:3661`, `:3697`, `:3774`, `:3794` | fail | `content.map_region_skill_rule` (blocked and enabled lists per class and area), `map_region.region_info` | **do not take** the KO lists; **adapt** the position: the area rule runs first |
| 2 | Cast-bar interrupt. At phase 1 the caster's position is stored; a moving caster latches a failure for the next phase; at the landing phase the position must be within 30 cm of the stored one. Only for skills with a cast bar | `ME:3620-3643`; `Upc:10424-10432`, `:10462-10518`; `K/Magic.h:2515` | fail (casting) | Position from the movement stream; `cast_time` > 0 | **take** the two gates; the tolerance is guessed. Rise adds an open rule: being hit may break a cast (`AnimBreakSuccessRate`, `tables/magic.md:65`); HDKO has none |
| 3 | Caster state, in this order: cannot use skills (frozen, stunned), silenced, dead (except a resurrection), class, level, learned points | `ME:3648-3655`; `Upc:9375-9490`, `:9097-9105` | fail (no effect) | `skill_page_id / 10` = class, `% 10` = category, `required_skill_points` (`tables/magic.md:50-51`, `:98-104`); a player's points per category | **take** the order. Rise's category rules (5 to 7 up to the level, 8 master) replace KO's tab rule |
| 4 | Cast time. Phase 1 stamps the start. Phase 2 or 3 fails if less than `CastTime × multiplier` ms passed (85.2 at phase 3, 88.3 at phase 2, 80 for long casts; 100 would be exact). No stamp → allowed. An archery phase 3 is exempt | `ME:3708`; `ME:3324-3461`; `K/Magic.h:2376-2381`, `:2429` | fail only if the skill has a cooldown, else silent | `cast_time` | **adapt**: unit open (finding 2). A literal 85.2 floor would refuse the recorded 20.0 → 1.36 s cast; register the floor as guessed and log instead of refusing until session A explains it |
| 5 | Skill belongs to the other nation | `ME:3716-3719` | fail | `skill_page_id / 1000` = nation (`tables/magic.md:102`) | **adapt** (KO reads it from the id) |
| 6 | Skill needs standing and the caster moves | `ME:3723-3726` | fail | `use_standing` is 0 in all rows | **do not take** (no data) |
| 7 | Caster or single target is blinking (KO: frozen or in the entry grace) | `ME:3734-3753` | fail | K111 `can_attack()` / `can_be_attacked()`; `PlayerAbnormalType` 4 | **take**; whether an attack ends the blink is G-P3-13 |
| 8 | Weapon requirement of the skill | `ME:3807-3810`; `Upc:9592` | fail | `item_group` 1 dagger, 7 bow, 11 staff; 0 and 9 open (`tables/magic.md:54`, `:214`) | **adapt**; client reason `SkillHata` WeaponError is local only (`blk3:79`) |
| 9 | A buff of this `BuffType` is already on the single player target (not at phase 1, not for area casts, not for debuffs); a speed buff while a slow is active | `ME:3823-3827`; `ME:3518-3571` | fail | `magic_type_4.buff_type` | **adapt**: Rise stacking is open (`tables/magic_type_4.md:152`). Position matters: before any charge |
| 10 | Transform prerequisites | `ME:3833-3836`; `ME:3463-3516` | fail | no type-6 skill exists | **do not take** now |
| 11 | Potion rules: a "no potions" debuff; one shared 2.4 s lock for HP and MP potions | `ME:3870-3878`, `:3892-3901`; `K/MagicUnit.h:103` | fail | Rise potions are `direct_type` 111, 112, 114; a health potion at full HP is refused (observed, `off3:288`) | **do not take** the KO tests (they key on `ItemGroup` 9); the full-HP refusal is Rise's own rule |
| 12 | Skill is on cooldown. Type 9 is never refused | `ME:3929-3936`; `Upc:10179-10185` | fail; silent for four spam-clicked heals | `cooldown_seconds` | **take**; the type-9 exemption is guessed |
| 13 | Per-type throttle: a second skill of the same type slot inside a short window | `ME:3943-3976`; `Upc:10327-10422`; `K/Magic.h:1209-1212` | silent, or fail | — | **do not take** in Phase 3 (not observable; flood control is the I/O layer's, spec §10) |
| 14 | Target relationship (`Moral`): self, friend, party, enemy, corpse | `ME:3989-3996`; `ME:1638-1827` | fail | `target_type` (`SkillMoral`), nation, the zone's PvP rule (Task 24 `ZoneRules`) | **take** the router: one function maps the moral to a relationship test; an area cast skips it here and filters each candidate later |
| 15 | Event targets (monuments, bosses) | `ME:4010-4068` | fail | — | **do not take** |
| 16 | Required item is missing (presence only). Exempt: archery (pays at release), a resurrection (the corpse's stones) | `ME:4082-4089` | fail | `required_item_id`; 1 = not an item (132 rows) | **take**; KO's "resolved consume item" rule (`BeforeAction` as a class stone) **do not take** |
| 17 | Not enough MP (presence only; archery only at phase 1) | `ME:4108-4113` | fail (casting) | `mana_cost`; the MP drop equals `Msp` in four captured skills (`off3:287`) | **take** |
| 18 | Stamina | `ME:4122-4126` | fail | `stamina_cost` is always 0 | **do not take** |
| 19 | Range to the single target. A cast-bar skill at phase 3 is checked against twice its raw range, so a target may walk a little during the cast. A party buff on a party member has no range | `ME:4139-4186`; `K/Magic.h:915-943` | fail | `cast_range` (metres; 0 = self or weapon range; 10000 and 300000 = any distance); reply `failed_type` 1 `RangeFailed` | **adapt**: take the phase-3 doubling idea and the "0 disables the check" rule; the KO bonus ladder (+9 m, melee 12/18 m) is guessed |
| 20 | Ground point of an area cast or a blink lies farther than range + 24 m from the caster (HDKO's own gate; 2369 has none) | `ME:4187-4220`; `K/Magic.h:1005` | fail | `cast_mode` 2 position | **take** (R-PROTO-7: never trust a client point); the slack is guessed |

At phase 3, `Cast` adds these steps around the chain (`ME:4369-4662`):

| # | Step | HDKO file:line | Rise | Verdict |
|---|---|---|---|---|
| a | A row without a first effect type returns before any charge | `ME:4427-4429` | 79 rows have `Type1` 0 (passives, placed skills; `tables/magic.md:142`) | **take** |
| b | The chain of 2.2 | `ME:4433` | — | **take** |
| c | The first effect row must exist, else return before any charge | `ME:4441-4443`; `ME:3275-3322` | 44 skills lack their first row, 15 their second (`tables/magic.md:143`) | **take**: boot loads them; a cast of one is refused, not a crash |
| d | Charge MP (and KO's HP cost) | `ME:4467-4514` | s2c 0x08/0x01 (own MP) | **take**; `health_cost` is always 0 |
| e | Run the first effect type. If it refuses, stop: no cooldown, no item, no second effect; the MP stays spent | `ME:4564-4576` | — | **take** |
| f | Stamp the cooldown: now + `ReCastTime × 90 ms` (the column is tenths of a second; 90 instead of 100 is a 10 % grace so the server is never stricter than the client) | `ME:4577-4599`; `K/Magic.h:1170-1196` | `cooldown_seconds`; `Client_UpdateSkillCooldownReduceOrAdd` (layout open) | **adapt**: seconds; keep a grace, as a `MechanicKey`, guessed |
| g | Run the second effect type; its refusal is ignored | `ME:4606-4609` | `Type2` ∈ {0, 1, 3, 4, 9, 25}; 25 has no table | **take** |
| h | Consume the item, also when the effect was resisted | `ME:4626-4643` | Task 19 `consume` / a Consume transaction (D-1) | **take** |
| i | Announce once if any effect row produced something | `ME:4644-4658` | section 2.4 | **adapt** |

### 2.3 Cast time and interruption in our tick

HDKO keeps per-caster state between the client's phases (`Upc:10424-10460`): the position at phase 1, a "moved at phase 1" latch, and one start stamp per skill with two flags. It has no timer: every check runs when the next packet arrives.

Our form: a field of the caster's combat state, changed only in apply.

- `OpenCast { magic, opened_at, anchor, moved_at_open }`. Set by the effect of an accepted phase-1 request of a cast-bar skill. Cleared by the phase-3 request (landed or refused), by death, by a teleport, and by a timeout the tick checks (guessed: a few seconds past the nominal cast time).
- The phase-3 request is judged against it: same skill, elapsed time against the cast-time floor (gate 4), anchor distance (gate 2). A phase-3 request with no open cast is HDKO's "no stamp → allow" case; in Rise it should be refused and recorded, because the phase-1 request always precedes it on one ordered TCP stream (guessed).
- The Phase 2 speed window (`crates/ro-game/src/movement/cast_window.rs`) opens only on a request that landed (Task 25), which is the phase-1 request of an instant skill or the phase-3 request of a cast-bar skill.

### 2.4 Hit, effect and the records of one cast

HDKO sends one phase-3 packet for the cast and one per victim of an area effect, plus each victim's HP packet. Rise splits this over several records. Observed order, own casts (decoded streams of finding 1):

- Instant self buff (`Sprint`, 10 of 10): s2c 0x19 (phase 1) → 0x08/0x01 (MP) → 0x13/0x02 (stats) → 0x23 (buff) → 0x20 (result, last).
- Cast-bar party buff (`Chosen`, 1): at phase 1 s2c 0x19; at phase 3: 0x08/0x00, 0x08/0x01, 0x15/0x02 (+2000, new maximum), 0x08/0x00, 0x13/0x02, 0x23, 0x20.
- Instant weapon skill that kills (`Superior Impact`, `off3:99-106`): s2c 0x19 with a secondary target, 0x14 on the target, 0x34 (durability), 0x15/0x02, 0x20, 0x08/0x01, in one frame.

| Effect | HDKO | Rise record |
|---|---|---|
| Damage to a target | victim's HP packet; target HP and number to the caster (`ME:4877-4885`) | s2c 0x15/0x02; 0x84 to observers (Task 20); 0x06 only for basic attacks |
| Area damage landing | cast-level packet with the ground point | s2c 0x19 with second byte 3 (carries a position) |
| Heal, cure, potion | HP packet | s2c 0x14 `actor_skill_effect` (`effect_flag` open) and the HP records |
| Buff or debuff | per-victim packet with duration and speed | s2c 0x23 per target; stats 0x13/0x02 |
| Damage over time, stun | status tint packets | s2c 0x25 sub 1, 2, 3 (never captured; `blk3:93`) |
| Trigger charges | none | s2c 0x81 sub 1 to 4 (never captured; `blk3:94`) |
| Result to the caster | the phase-3 packet's success flag | s2c 0x20, the last record of the cast |

### 2.5 Fail paths

| HDKO | HDKO file:line | Rise |
|---|---|---|
| Fail with reason "casting" (interrupt, MP) or "no effect" (most gates) | `ME:1397`; reasons per gate in 2.2 | s2c 0x20 with `is_success` 0; `failed_type` 1 for range, 0 otherwise. The client's detailed `SkillHata` reason has no wire carrier (`blk3:79`) |
| Silent drop (cooldown of spam heals, throttle, cast-time on a skill without cooldown, archery faster than the release floor) | `ME:3935`, `:3963`, `:3388`, `:4313` | Open: whether the client keeps the skill locked until a 0x20 arrives. Until known, answer every refused request with 0x20 (guessed); the captured refusal is a 0x20 (`off3:288`) |
| Effect row refuses (duplicate buff on a single target) | `ME:6298-6303` | s2c 0x20 failure (guessed) |
| Resist: no packet at all for a single-target debuff; the cast still costs MP, item and cooldown | `ME:6199-6207`, `ME:4626-4630` | Open; not observable with the Priest |
| Miss of a weapon skill: announced, with a "zero damage" marker | `ME:5023-5029` | Open; session A reports misses (`proto3` §8.2) |
| Impossible request (other class, unknown skill, no open cast) | fail packet only | Also a typed `ViolationKind` (R-SEC-3) |

### 2.6 Projectiles and arrows

HDKO's rule set, all `guessed (HDKO)` for Rise:

- Archery pays MP and **all** arrows once, at release, because the client fans N arrows and only some hit (`ME:4316-4362`).
- The release pushes one ledger record per paid arrow (`Upc:10199-10205`). Each landing consumes one record; a landing without a record deals nothing (`ME:5068-5085`, `Upc:10207-10222`). Records expire after 2.5 s (`K/Magic.h:1229`). This bounds a volley to what it bought and closes "repeat the landing packet for free damage".
- A corpse takes no damage: arrow 1 kills, arrows 2 to 5 must do nothing and must not repeat the reward (`Unit.cpp:357-369`; plan Review Focus 3).
- A landing after a release floor of 250 ms; the bow wears per landed hit (`ME:5147-5154`).

Rise: `content.magic_flying_effect` gives each projectile a velocity (2400 to 5555) and a life (`tables/magic_flying_effect.md:39-42`), so the server can bound a landing by distance ÷ velocity instead of a flat 2.5 s. 107 type-3 and 82 type-2 skills have a `FlyingEffect`. The carrier is open (2.1).

## 3. One section per magic type

Counts of skills per type: `tables/magic.md:128-140`. "Rows read" names HDKO's columns by their Rise column name where one exists.

Table and unit differences that cut across the types (`impl` = `hdko-doc/MagicEngine-implementation.md`):

| Subject | KO / HDKO | Rise |
|---|---|---|
| Skill number | plain; the number encodes nation and class (`ME:3716`) | XOR-obfuscated on the wire and in every key (`tables/magic.md:92`); class and nation are in `skill_page_id` |
| Cast time | tenths of a second (`impl:118`; `K/Magic.h:2429`) | the same numbers; unit open (`tables/magic.md:56`, `:212`) |
| Cooldown | tenths of a second (`impl:119`; `K/Magic.h:1170-1196`) | seconds (`tables/magic.md:57`) |
| Range of the base row | metres, × 100 into centimetres (`K/Core.h:274`) | the same metre numbers (`tables/magic.md:61`); 0, 10000, 300000 are special |
| Radius of the effect rows | metres (`ME:480`, `ME:5294`) | centimetres where proven (`tables/magic_type_3.md:42`, `tables/magic_type_4.md:39`), with unexplained small values |
| Base-row columns only in KO | `t_1`, stamina, `skillcheck`, the ice/lightning rate, the operator flag (`impl:106`, `:115`, `:125-126`) | absent; two exist as empty operator settings (`tables/magic.md:175-176`, `:187-189`) |
| Base-row columns only in Rise | — | `AnimBreakSuccessRate` (`tables/magic.md:65`) |
| `Moral` values | 1 to 15, 25, 26, 31, 37 = enemy party (`impl:128-130`) | used: 1, 2, 3, 4, 6, 7, 10, 19, 25, 32, 35, 36, 37; 37 = area, enemy players only; 19, 32, 35, 36 are not in HDKO's list (`catalog/enums/rise/combat_skill.toml:232-246`) |
| Type 1 and 2 extras | two percent columns, against players and against monsters (`impl:134-143`) | per-target-class columns (`tables/magic_type_1.md:46-57`, `tables/magic_type_2.md:42-46`) |
| Type 3 extras | the same two percent columns (`impl:147-150`) | `Angle`, `EndDamage` (`tables/magic_type_3.md:38`, `:40`) |
| Type 4 extras | a buff/debuff flag in 2369 only (`impl:159-162`) | five `special_<class>_amount` columns (`tables/magic_type_4.md:66-70`) |
| Effect types | 1 to 9; 10 is named by rows but has no table (`ME:4797-4805`) | 1 to 9 and 18; 25 is named by two skills and has no table (`tables/magic.md:139-140`) |

### 3.1 Type 1: weapon skills (Task 25)

- **HDKO:** `ExecuteType1` (`ME:4894-5034`), per victim through `ApplyWeaponSkillDamage` (`ME:4842-4892`).
- **Rows read:** `attack_type` (only as "0 = relative hit roll, else flat roll"), `hit_rate`, `hit`, `additional_damage`, the type-1 `Range` as area radius, and two KO-only percent columns (damage against players, against monsters).
- **Formula:** `hitB = attack × 200 / (target defence + 240)`, at least 1 (`CM:145-151`). Hit roll: flat `hit_rate > rand(0..100)` or relative `(hit ÷ evade) × hit_rate / 100` through the nine hit bands (`CM:68-81`, `:179-185`, bands `CM:32-42`). Damage `trunc(hitB × hit / 100) + 0.3 × rand(0 .. that / 10) + 0.99` (`CM:153-161`). Then `+ additional_damage`, **after** the defence division and also on a miss (`ME:5002-5011`). Between players the flat part is divided by 3, single target only (`ME:4984-4989`). Then the KO percent column (`ME:5014`). A result of 0 is a complete no-op: no HP record, no aggro (`ME:4850-4852`).
- **Rise:** `content.magic_type_1` (`tables/magic_type_1.md:37-57`). 276 rows.
- **Differences:**
  - Rise has six `hit_against_<class>` and six `additional_damage_against_<class>` columns; KO has one value plus the two percent columns. Those two exist in Rise only as operator settings (`magic_type_1_server_setting`, `tables/magic.md:177-178`). Which column applies to a monster is P-DMG check 2 (`proto3` §8.3: `hit` 290 or 300 for `Superior Impact`).
  - `attack_type` 10 and 12 return HP to the attacker (`combo_damage` percent), 11 is stronger against a low-HP target (`tables/magic_type_1.md:37`, `:43`). HDKO loads the combo columns and never reads them.
  - `area_range` is 500 on 8 rows (centimetres by the type-3 rule, guessed); KO's is metres.
  - Skill wear: one capture shows −3 durability for one skill hit (`off3:273`); KO wears 2 to 5 per hit.
- **Verdict:** **take** the executor shape (per-victim loop, hit roll per victim, flat part after mitigation, zero = no-op, shared damage path with kills). **adapt** the column choice. **do not take** the stomp, golem and GM special cases.

### 3.2 Type 2: arrows and thrown weapons (Task 25)

- **HDKO:** `ExecuteType2` (`ME:5036-5156`) and the release arm (`ME:4301-4368`).
- **Rows read:** `hit_type`, `hit_rate`, `additional_damage` (a percentage), `additional_range`, `required_arrow_count`.
- **Formula:** base = `hitB`, or the raw attack when `hit_type` is 1 (penetration, no defence); `trunc(base × additional_damage / 100)`, then `× 1.8`, then `× 0.6 + rand(0 .. hit / 10) + 0.99` (`CM:163-177`). Hit roll: `hit_type` 1 or 2 flat, 0 relative (`CM:187-194`). Reach = the bow's range × `additional_range` / 100 (`ME:5056-5102`). One landing = one victim; no area sweep.
- **Rise:** `content.magic_type_2` (`tables/magic_type_2.md:37-46`). 86 rows; `additional_damage` 110 to 1300 (a percentage also by the texts, `:39`); `additional_range` always 100; arrows 0, 1, 3, 5; all 82 skills have a cast time (10, 13, 15) and a `FlyingEffect`.
- **Differences:** `hit_type` 4 ("Explosive Bolt", whose explosion is type-3 `direct_type` 201); five per-class damage columns; the wire leg is open (2.1). No Priest observation exists, so every number stays guessed (`proto3` §10).
- **Verdict:** **take** the arrow ledger, pay-at-release and bow requirement. The `× 1.8` and `× 0.6` constants are `guessed (HDKO)`.

### 3.3 Type 3: HP and MP, at once and over time (Task 25; potions arrive through Task 19's `Effect::CastItemMagic`)

- **HDKO:** `ExecuteType3` (`ME:5253-5419`) → `ExecuteType3Direct` (`ME:5423-5740`) when `duration_seconds` is 0, else `ExecuteType3Durational` (`ME:5741-5819`); the formula `GetMagicDamage` (`ME:5821-5966`); ticks in `Unit::TickEffects` (`Unit.h:1127-1193`).
- **Rows read:** `direct_type`, `first_damage`, `damage_over_time`, `radius`, `duration_seconds`, `element`.
- **Formula:** the amount is `first_damage`; a damaging row of direct type 1 or 8 cast by a class skill (plain number below 400000) runs the magic formula instead (`ME:5366-5371`; section 5 F9). Over time: the first hit lands at once; if the target survives, a slot is armed with `per_tick = total / ticks`, `ticks = duration / 2`, one tick every 2 s, and the caster's id for the kill credit (`ME:5783-5804`; `K/MagicUnit.h:78-80`). An area heal always includes the caster (`ME:5329-5349`). Positive amounts clamp at the maximum.
- **Rise:** `content.magic_type_3` (`tables/magic_type_3.md:37-44`), direct types `:74-94`. 665 rows. `damage_over_time` is the total, not the step ("500 HP every 2 seconds for 20 seconds" = 5000, `:41`); most texts say every 2 seconds, some per second (`:100`). `element` 1 fire, 2 ice, 3 lightning, 4 magic, 6 poison match KO's order.
- **Direct types:**

| Rise value (rows) | Rise meaning | KO arm of the same number | Verdict |
|---|---|---|---|
| 1 (545) | HP: damage, heal, also over time | same (`ME:5437-5484`) | **take** |
| 2 (26) | MP of the target | same (`ME:5486-5508`) | **take** |
| 8 (10) | damage that returns HP to the caster | caster absorbs by the target's HP percent (`ME:5541-5558`) | **adapt**: the idea, not the arithmetic |
| 9 (4) | percent of the target's HP ("Drain 10% HP") | percent form off the maximum HP (`ME:5560-5569`) | **adapt** |
| 5 (6) | damage plus a small part over time | HP by percentage (`ME:5529-5539`) | **do not take**: different meaning |
| 0, 26, 35, 51, 111 to 115, 201 | curses, placed effects, repair, percent area damage, potions, sacrifices, explosion | none | Rise's own; no KO model |
| — | — | 3, 4, 11 to 14, 16 to 21, 255 | no Rise row; **do not build** |

- **Stun and slow rows the skill does not name.** 74 type-3 lightning and fire skills own a type-4 stun row although `Type2` is 0 (`tables/magic.md:144` counts them among the 146 unnamed rows); 69 type-3 skills name a type-4 slow as `Type2` (counts from `ram/MAGIC`, `ram/MAGIC_TYPE4`). The s2c 0x25 records tie stun and damage over time to type 3 (`blk3:93`). KO's counterpart is the lightning and ice status roll with a per-skill rate column that Rise does not have (`tables/magic.md:175`); HDKO runs such rows as a third executor for named ids only (`ME:4610-4624`). Lead from the data: `SuccessRate` is 3 to 30 on 64 of the 74 hidden stun rows and 2 to 30 on 62 of the 69 named slow rows. Status: open (`tables/magic.md:213`); the chance source is one registered guess.
- **Verdict:** **take** the instant/over-time fork on `duration_seconds`, the slot with an owner, the 2 s tick as a `MechanicKey`. **do not take** HDKO's potion gates.

### 3.4 Type 4: buffs and debuffs (Task 28)

Section 4 holds the model. Handler: `ExecuteType4` (`ME:6036-6394`). Rows: `content.magic_type_4` (`tables/magic_type_4.md:38-70`), buff types `:102-145`. 740 rows, 92 buff types.

- **What the handler does per victim, in order:** resist roll for slows and stuns on players (`ME:6199-6207`, `ME:5968-6034`) → remove the old entry of the same buff type if the new one is a debuff (`ME:6208-6258`) → compute the stat changes from the columns this buff type names (`ME:6259-6266`, `BuildType4Buff` `ME:625`) → set the end time → refuse a second buff of a type already active (`ME:6298-6303`) → apply (`ME:6323`) → remember a scroll buff of a player (`ME:6354-6362`) → push the player's stats (`ME:6363-6371`) → announce.
- **Order rule worth keeping:** remove the replaced entry **before** reading the stats a percent column scales (`ME:6208-6226`). HDKO's first version did it the other way and a re-applied curse got weaker each time (`hdko-doc/MagicEngine.md:42-51`).
- **One buff type, one set of columns.** A buff applies only the columns its type names; HDKO's first version applied attack, defence and HP of every row to every type (`hdko-doc/MagicEngine-implementation.md:477-479`). Rise states the same need: a column changes meaning with the buff type (`tables/magic_type_4.md:45-52`, `:104`).
- **Buff types shared with KO by number and meaning** (Rise descriptions): 1 maximum HP, 2 defence, 4 attack, 6 speed, 7 stats, 8 resistances, 10 magic attack, 11 experience, 13 and 14 weapon scrolls, 16 gold, 29 and 30 debuff immunity and reflection, 40 slow, 45 dagger defence, 47 stun, 55 battle points. For these HDKO's column choice is a starting point (`ME:633-909`). **Different or unclear:** 5 (Rise: monster curses; KO: attack speed), 20 (Rise: blind; KO: "disable targeting", with 21 as blind), 22 (no Rise row), and the 68 types from 165 up, which carry Rise's own meanings (KO uses some of these numbers for other effects).
- **Rise-only columns:** the five `special_<class>_amount` columns (`tables/magic_type_4.md:66-70`).

### 3.5 Type 5: cure and resurrection (Task 31; the revive path is Task 26's)

- **HDKO:** `ExecuteType5` (`ME:6396-6455`), `ApplyType5ToUnit` (`ME:6457`), `RegeneByMagic` (`ME:6602-6643`). Kinds: 1 strip damage over time, 2 strip debuffs, 3 resurrect another (stones taken from the **target**), 4 and 6 self revive, 5 strip the maximum-HP buff, 7 HDKO's own "cure ailments".
- **Formula:** a skill revive restores full HP, sets MP to 0, and refunds `lost experience × experience_recovery_percent / 100` only if a monster killed the player; the death record is cleared so a second revive refunds nothing (`ME:6602-6643`).
- **Rise:** `content.magic_type_5` (`tables/magic_type_5.md:37-39`): kinds 3, 4 and 7 (5 only on a row without a skill). Kind 3: `Resurrect` (recovery 75, 30 stones) and `Revive` (50, 4 stones), both `Moral` 25 (corpse of a friend, KO's meaning). Kind 4: `Resurrection Scroll` (self, recovery 99). Kind 7: `Dispel`, `Dispelling Aura`, `Concentration`, and `Miracle` (`Moral` 6, `Range` 2500). The stone item is 379006000.
- **Differences:** kinds 1 and 2 do not exist; Rise's 7 "remove negative effects" covers them, scope open (`tables/magic_type_5.md` question 2). The revive requests are Rise's (`Regene(regene_type, MagicId)`, `blk3:122`).
- **Verdict:** **take** the dead/alive filter (a cure skips corpses, a resurrection skips the living, `ME:6422-6424`), "debuffs and damage over time only, never a normal buff", the refund gate. HDKO warns that a skill revive and a town revive are two client flows and must not answer each other (`hdko-doc/DeathSystem.md:114-128`); keep them apart in Rise too. The 0 MP rule is guessed.

### 3.6 Type 6: transform (Task 31)

- **HDKO:** `ExecuteType6` (`ME:6654-6822`), prerequisites `ME:3463-3516`. A transform is one timed entry whose stat changes are "form value − live value", so expiry restores the exact old values.
- **Rise:** one row, no skill names it, all stat columns 0, `transform_id` 2200 unknown (`tables/magic.md:135`; `tables/magic_type_6.md:40`, `:93`).
- **Verdict:** nothing to execute. Task 31 refuses a type-6 cast and registers it; G-P3-18 stays unwired (K96). **do not take** the KO class mask or item rules.

### 3.7 Type 7: taunt and sleep (Task 31, with Task 21's AI hooks)

- **HDKO:** `ExecuteType7` (`ME:6823-6937`), forked on `target_change`: 1 = raw damage to a non-player, 2 = faint.
- **Faint:** `fainted_until = now + duration` on the monster and a check at the top of its think step. The monster keeps HP, target and damage over time; it only makes no decisions (`ME:6883`; `hdko-doc/MagicEngine-implementation.md:543-548`).
- **Rise:** `content.magic_type_7` (`tables/magic_type_7.md:42-47`): `target_change` 1 = the monster attacks the caster (taunt, aggro), 2 = sleep; duration 9 to 60 s; radius 0 or 1200 to 2400; `damage` 10 on taunts (aggro amount or damage: open).
- **Differences:** arm 1 means something else. HDKO's faint does not end on a hit; the plan's "sleep until hit" is Rise's.
- **Verdict:** **take** arm 2's shape (a deadline field read by the AI, players never affected). **do not take** arm 1.

### 3.8 Type 8: teleport skills (Task 31)

- **HDKO:** `ExecuteType8` (`ME:6990`), per target `ME:7102`, the switch `ME:7121-7511`.
- **Rise:** `content.magic_type_8` (`tables/magic_type_8.md:40-41`, `:70-82`).

| Rise `warp_type` (rows) | Rise meaning | KO arm of the same number | Verdict |
|---|---|---|---|
| 1 (12) | to the resurrection point, alone or with the party | to the bind point (`ME:7121`) | **take** the idea; path = Phase 2 town return |
| 12 (6) | bring a party member to the caster | same (`ME:7184`) | party is Phase 6 |
| 20 (1) | 20 m forward | KO warps to the raw client point; HDKO bounds it (`ME:7503`, `ME:4196-4204`) | **adapt**: the server computes or bounds the point |
| 25 (3) | caster jumps to a party member or friend | caster to the target (`ME:7253`) | **take** the idea |
| 26 (3) | swap places with the target | blink to a ground point (`ME:7306`) | **do not take**: different meaning |
| 30 (4) | step back | Kurian rush (`ME:7348`) | **do not take** |
| 15, 35, 59 | jump to a nearby party member, bring the whole party, event jump | none | Rise's own |

- **Verdict:** **take** two rules: a dead target is not warped, and every destination that comes from the client is bounded by gate 20. Our paths: `teleport_within_zone`, `Transfer`, anchor re-seed.

### 3.9 Type 9: stealth and detection (Task 31)

- **HDKO:** `ExecuteType9` (`ME:7564`); stealth state `ME:7648-7650`; breaking `Unit.h:1031-1048`, `ME:3194-3217`.
- **Rule:** the state number chooses what breaks the stealth. State 1 breaks on a move; state 2 breaks on attack, cast or damage and survives a move. A move removes only state 1; an attack or a cast removes both. Only casts of types 1, 2, 3 and 7 break it; a buff, cure or teleport does not (`ME:4742-4744`).
- **Rise:** `content.magic_type_9` (`tables/magic_type_9.md:43-48`): 1 = invisible until moving (`Vanish`), 2 = invisible until attacking (`Camouflage`), 4 = the party sees invisible enemies (`Sharp Eye`), 5 = party invisible (`Invisible Curtain`); 5 to 80 s. Carriers: s2c 0x84 `actor_invisibility_update` (never captured), `PlayerAbnormalType` 0, `SteahSkillInitTye` (`enum3:214`).
- **Differences:** KO's states 3 and 7 to 13 (summons) have no Rise row; 5 is new.
- **Verdict:** **take** the "state = what breaks it" rule; Rise's descriptions say the same.

### 3.10 Type 18: actors, mounts, pets, emotes, dashes (Task 31)

No HDKO counterpart (`tables/magic.md:164`). Rows: `content.magic_type_18` (`tables/magic_type_18.md:38-40`, `:72-82`): 1 placed actor (33), 2 mount (44), 3 pet (39), 4 emote (100), 5 dash (4), 10 monster summon (1), 255 open (2). From HDKO only general patterns apply: a summoned or placed thing gets a despawn deadline checked by the tick, inherits its owner's nation (else it is hostile to its owner; `hdko-doc/MagicEngine-implementation.md:535-539`), and has a cap of live instances per caster (`ME:2971`). Types 2 and 3 are refused until Phase 4 (K113 Q9).

## 4. Buff model

### 4.1 Slots

- **HDKO:** each unit has a list of timed entries and a list of damage-over-time slots (`Unit.h:693-814`). An entry is keyed by its buff type; type 6 and type 9 use keys outside the type-4 range. There is no numbered slot and no count limit.
- **Rise evidence:** s2c 0x23 carries the skill id and `kind` = `BuffType` (317 of 317 frames, `off3:221-228`); the end notice carries both again (`off3:230`). That fits "one entry per buff type". Whether two skills of one buff type coexist is open (`tables/magic_type_4.md:152`).
- **Our form:** `BuffSet` in `Unit`, a small map from the buff type to `Buff { magic, kind, ends_at, caster, values }` (plan Task 28), plus a separate list of over-time slots. Changed only in apply.

### 4.2 Stacking and replacement (all `guessed (HDKO)`)

| Case | HDKO rule | HDKO file:line |
|---|---|---|
| A buff of a type already active, single target | refused before any charge; the old one keeps running | `ME:3560-3564`, `ME:6298-6303`, `Unit.h:845-851` |
| The same in an area cast | that victim is skipped silently | `ME:6302` |
| A debuff of a type already active | the old one is removed, the new one applied: a refresh | `ME:6227-6257` |
| Buff or debuff? | by the type and the sign of its columns, not by a column | `ME:152-416` |
| Speed buff while a slow is active | refused; the reverse is allowed | `ME:3565-3569` |
| Stat change bookkeeping | every entry stores the exact amounts it added; removal subtracts the same amounts | `Unit.h:845-917`, `Unit.h:1427-1475` |

The last row is the invariant to keep: a percent buff is turned into an absolute amount when applied, stored in the entry, and subtracted on removal. Otherwise an equipment change between apply and expiry corrupts the stats. HDKO found this as a real bug: a recompute clamped HP against the unbuffed maximum and a player lost exactly the buff's HP (`hdko/docs/research/2026-08-03-phase1-combat-exp-hp.md:105-123`). Plan Review Focus 5 names the same risk.

### 4.3 Duration and expiry

- **HDKO:** `ends_at = now + duration`; the unit's effect pass removes ended entries, reverts their amounts and reports the ended types; the caller then sends the notices outside the unit (`Unit.h:1179-1191`, `Unit.cpp:558-709`).
- **Rise:** `duration_seconds`; s2c 0x23 `duration` is the remaining milliseconds, so a unit entering view gets the rest (`off3:228`); the end came 10.05 to 10.63 s after a 10 s `Sprint` (`off3:230`), which fits an expiry check about twice a second.
- **Our form:** the compute phase reads `ends_at` against the tick's clock and emits `Effect::RemoveBuff`; apply reverts and writes the 0x11. No timer object.

### 4.4 Saved buffs

- **HDKO:** only buffs that survive a relog are saved: scroll skills (plain number above 500000) on players, and the transform (`ME:6354-6362`, `Unit.h:986-1005`). The save stores the skill and the **remaining seconds**. At login each is replayed through the normal effect rows with no validation, no cost and no cooldown; entries with 5 s or less, or 8 h or more, are dropped (`ME:2976-3015`; `K/Magic.h:1477-1478`). The login announce carries the remaining time.
- **Rise:** `game.character_saved_skill` stores `expires_at` (`tables/character_saved_skill.md:39`); whether it is the end instant and whether time runs offline is open (`:71`). The longest Rise duration is 28800 s (`tables/magic_type_4.md:40`), HDKO's upper bound. `Server_RecastSavedMagic(strPlayerName, BuffType)` (`blk3:105`) has the parameter of KO's "recast the saved buffs of one buff type" (`ME:3017-3058`), which 2369 runs after a cure removed a debuff of that type; a player-name parameter points to an operator command, not to the login path. Open.
- **Verdict:** **take** "replay through the normal effect rows with the remaining time and no charge". Which buffs are saved is open; the plain-number rule above 500000 is guessed.

### 4.5 Dispel, cure and death

| Event | HDKO rule | HDKO file:line |
|---|---|---|
| Cure | removes debuffs and damage over time, never a normal buff | `Unit.h:953-984`, `ME:6457` |
| Death | every over-time slot goes; type-4 entries go, except the saved kind | `Unit.h:986-1000`, `Unit.cpp:485-500` |
| Player cancels | only own buffs, never a debuff | `ME:4669-4724` |
| Stealth | by state, see 3.9 | `Unit.h:1031-1048` |

Rise: `magic_trigger.reset_charge_after_death` is 1 in all rows; what a death removes is session A `#a11`.

### 4.6 Speed and freeze, against the Rise evidence

| Point | KO 2369 (as HDKO quotes it) | HDKO's change | Rise evidence |
|---|---|---|---|
| Speed buff (type 6) | assigns the one speed amount to the row's `Speed`; removal resets it to 100 | stores `Speed − 100` as a delta and sums deltas (`ME:845-851`, `Unit.h:722-726`) | one client speed percent, last write wins, removal resets to neutral even while another effect is active (verified, G-P3-14 to 16) |
| Slow (type 40) | assigns `amount / 100 × Speed` in integers, which is `Speed` from a neutral or raised amount; removal resets to 100 | the same delta (`ME:896-908`) | 0x23 `speed` = the row's `Speed` in 317 of 317 frames (`off3:224-226`) |
| Both active | two entries (types 6 and 40); the amount is whatever was assigned last; a speed buff is refused while a slow runs | deltas add | "two speed ids, not one overwriting slot" as buff entries (`blk3:107-110`); the arithmetic of both together is the one open piece |
| Freeze, stun | freeze (22) blocks skills and marks the unit blinking; stun (47) only changes speed (quoted at `Upc:9031-9050`) | stun also blocks casting (`Upc:9097-9105`) | one freeze slot on the movement component: flag, causing skill, end = now + clamp(duration, 1, 5) s; a new one overwrites (`blk3:106-108`). No type-22 row exists; stun rows last 3 s |

Reading for Task 28:

1. **Two layers.** The buff layer has one entry per buff type, so types 6 and 40 are two entries with their own duration, 0x23 and end notice. The movement layer has one speed value. This reconciles "two speed slots" (`blk3`) with "one slot, last write wins" (G-P3-14).
2. **The movement value follows 2369's rule:** each applied speed entry writes its `Speed`; each removed one resets to neutral. Keep this in one pure function from the buff set and the last change to the `SpeedSlot`, so the open arithmetic changes one function.
3. **The freeze slot is separate** and single: `Stopped` until its own deadline. It is driven by type-47 rows (and any row the client routes there); the 1 to 5 s clamp is the client's.
4. Other rows with a `Speed` other than 100 in `ram/MAGIC_TYPE4`: type 47 with 44 (2 rows), type 210 `Meditate` with 1 (2 rows), and type 6 with 60 (2 rows: a slow under the speed type). Type 40 ranges from 1 to 80, type 6 from 125 to 200.
5. Every change pushes s2c 0x24 and `Effect::SpeedAnchor` as Phase 2 built it; HDKO's lesson is the same: a speed check that ignores buffs kicked honest players (`Unit.h:427-434`).

## 5. Damage, hit and miss formulas as starting points

Every row is `guessed (HDKO)` unless marked. "Confirms" names the check of `proto3` §8 or the session step. Constants go into `content.mechanic_setting` (D-7), each with a register line.

| # | Formula | HDKO file:line | Inputs in Rise | Confirms |
|---|---|---|---|---|
| F1 | Attack power = `0.005 × D × (S + 40) + c × D × level × S + 3 + max(base S − 150, 0)`; S = STR (DEX for rogues; INT with `c × 1.7` for a priest with base INT above 240) | `Upc:5347-5355` | weapon `Damage` D, `class_coefficient` weapon factor c | **Observed** for the club, 4 of 4 exact (`off3:264`); other weapons and classes: B `#b4`, else guessed |
| F2 | Defence = `coef.ac × (level + armour Ac)`, then percent bonuses | `Upc:5356` | `defense_factor` 1.0 in every row | **Observed** for P57 (`off3:263`); P82's ×1.18 has no known source: B `#b4` |
| F3 | Maximum HP = `coef.hp × level² × STA + 0.1 × level × STA + STA / 5 + 20 + items`, integer `STA / 5` | `Upc:5472-5473` (float division there) | `health_factor` | **Observed** 2 of 2 with integer division (`off3:265`) |
| F4 | Maximum MP: finding 3 | not HDKO's code | `intelligence_mana_factor`; classes with `stamina_mana_factor` use STA | Fitted 2 of 2; B `#b4` |
| F5 | Hit rate = `1 + coef.hit × level × DEX`; evasion = `1 + coef.evasion × level × DEX` | `Upc:5468-5469` | `class_coefficient.hit_rate`, `evasion_rate`; monsters: `npc_stat.hit_rate`, `evade_rate` | Not on the wire. Miss rate of A `#a2`, `#a4` (reported, not tested) |
| F6 | Basic attack: `hitB = attack × 200 / (defence + 240)`; rate = hit ÷ evade, + 1.0 for a player attacker; tier from nine bands (fail chance 2 % at rate ≥ 5 up to 50 % below 0.2); damage = `0.85 × hitB + 0.3 × rand(0 .. hitB)`, at least 1 | `CM:85-138`, bands `CM:32-42` | F1, `npc_stat.defense` (fitted θ) | **P-DMG**: N1 = 100 R hits, A `#a2`, `#a3`; range [0.85, 1.15] × hitB is check 2, the shape is check 3. **P-LB**: the 12 lethal hits |
| F7 | Monster hits a player: F6 without the + 1.0; a "great" tier multiplies by 1.5 | `CM:109-111`, `:125-127` | `npc_stat.attack` (fitted), F2 | **P-HIT**: N3 = 60, A `#a4` |
| F8 | Type-1 skill: section 3.1 | `CM:153-161`, `ME:4971-5014` | `hit` or the class column, `additional_damage` | **P-DMG**: N2 = 30 `Superior Impact` hits, A `#a3`; check 2 picks the column |
| F8b | Type-2 skill: section 3.2 | `CM:163-177` | — | none with the Priest; guessed (`proto3` §10) |
| F9 | Magic damage: `total = first_damage`; mages `ceil(total × CHA / 102.5)`; `× magic power / 100`; `485 × total / (resistance + 510)`; non-mages fold attack and defence in; spread `rand(0 .. d / 2) × 0.1 + d × 0.85 − magic power`; warrior ÷ 2; against players ÷ 3; cap 32000 | `ME:5821-5966`; `K/Magic.h:1407-1412`, `:1437` | `element`, the six resistances of `npc_stat` and items | none with the Priest; guessed |
| F10 | Heal: the row's amount, clamped | `ME:5207-5210` | `first_damage` | A `#a4`, `#a8`: only capped heals of 1000 on 766 HP; the uncapped value stays a register line |
| F11 | Over time: 2 s step, `ticks = duration / 2`, `per tick = total / ticks`; a damaging row scales by F9 | `ME:5756-5796` | `damage_over_time`, `duration_seconds` | s2c 0x25 and HP records of any over-time effect (none planned) |
| F12 | Resist of slow and stun on a **player**: `resistance (cold for slows, lightning else) capped 250 → percent`; roll 0 to 10000 against the skill's status rate. Monsters never resist | `ME:5968-6034`; `K/Magic.h:1383-1384` | no rate column in Rise (3.3) | PvP only; guessed |
| F13 | Sitting: HP `trunc(level × (1 + level / 30)) + 3`; MP `(max MP × 5) / ((level − 1) + 30) + 3`. Standing: MP only | `K/Combat.h:504-549`, `Unit.cpp:602-655` | level, maximum MP | Standing MP **observed** (`off3:279`). **P-REG**: R1 = 10 sitting ticks each, A `#a7` |
| F14 | Monster regeneration: `ceil(3 % of maximum HP)` every 15 s, also in combat | `Unit.cpp:656-675`; `K/Npc.h:13-14` | `npc_stat.maximum_health` | Any monster left wounded in session A |
| F15 | Death by a monster costs 5 % of the level's experience requirement; none below level 6; a player kill costs none | `K/Combat.h:500-502`; `hdko-doc/DeathSystem.md:52-72` | level table | **P-EXP** death sample, A `#a11` |
| F16 | Swing interval = the weapon's `Delay` in hundredths of a second, never below 900 ms | `Upc:9839-9842`, `:9900-9908`; `K/Combat.h:14` | item `Delay` (149 on both clubs, `off3:45`) | A `#a2`: spacing of the hits on one Beast |
| F17 | Melee reach = 15 m + weapon range ÷ 10 | `Upc:9926-9930` | item `Range`, `npc_stat.attack_range` | A `#a2`; the unit of the item range is open |

## 6. Translation table: HDKO construct → our architecture

| HDKO construct | What it does there | Our form |
|---|---|---|
| Three client packets handled on the caster's own thread strand | each phase mutates the caster at once | Each c2s 0x19 becomes an inbound command (Task 15 seam). Compute validates read-only and emits effects; apply mutates (R-ARCH-2) |
| `Validate` returns a bool and sends the fail itself | reply inside the gate | `magic::cast::request(…) -> Result<CastPlan, CastRefusal>`; the refusal maps to the 0x20 reply and, if impossible, to a `ViolationKind`. One function, a `stage` argument, as HDKO's one gate for three phases |
| Start stamps, anchor and latch on the player object | read when the next packet comes | `OpenCast` in the unit's combat state (2.3); a timeout checked in the tick |
| Cooldown map `skill → ready at`, written when the effect lands | per player, no lock | `Unit.combat.cooldowns`, written by `Effect::StartCooldown` in apply; read in compute against the tick clock |
| Per-entity mutex; the engine never holds two | attacker and victim locked one after the other | Not needed: compute reads a snapshot, apply is the single writer (R-ARCH-3) |
| Effect rows call the victim's methods (`TakeMagicDamage`, `ApplyBuff`, `AddDot`) | immediate mutation, result struct back | Effect rows return `Vec<Effect>`: `Damage`, `Heal`, `ApplyBuff`, `RemoveBuff`, `ApplyDot`. Kill detection lives in the `Damage` apply arm, which emits one `Kill` per death (plan Task 24) |
| A kill inside a spell calls the reward at once | synchronous call into the reward system | `Effect::Kill` → `Effect::KillCredit` (declared by Task 24). The over-time slot stores its owner so a later tick can still credit the kill; HDKO needed a special event for exactly this (`hdko-doc/MagicEngine-implementation.md:783-795`) |
| The unit's effect pass under a map lock, results reported in a struct, packets sent by the caller | ticks, expiry | The compute pass over units with buffs or slots; effects out; apply writes the records. Use an activity gate like D-6 so idle units cost nothing (HDKO's own: `Unit.h:1194-1205`) |
| Regeneration timer field `next regen at` per unit | stamped each pass | The same field, in `Unit`, written in apply by `Effect::Regenerate` |
| Monster casts split into "inline under the lock" and "deferred events" because of locking | two code paths | One path: a monster cast is the same request with `owner = None` (Task 25's signature) |
| Announce by OR of the two effect rows | one packet or none | The effect list is the announce: each effect's apply arm writes its own record; the 0x20 goes to the caster last |
| Server-wide random generator, injected in tests | hit, spread, resist | The injected RNG of the instance (R-ARCH-8); every roll takes it as an argument |
| Wall clock `NowMs()` read once per cast | cooldown gate and stamp agree | The tick's clock value, passed down; never read twice in one request |
| Skill id lists in code (stomps, drains, minor heals, Kurian stuns) | KO content rules | None. A Rise special case is a table row or a `mechanic_setting` key with a source |
| Fail without a packet | silent anti-spam | A typed violation with a rate-limited log (G-Q-48 style); the reply rule of 2.5 |

## 7. Do-not-take list

1. **Wire:** the KO packet, its phase packet layout, the seven shorts, the caster id field, target id −1 as "area", reason codes, status tint packets, the state-change packet, the regene packet. Rise records only (K40).
2. **Durability:** KO's 2 to 5 per hit (`hdko-doc/AttackValidation.md:84-86`). Rise: exactly 1 per landed basic hit (`off3:271`).
3. **Regeneration interval:** HDKO's 6 s (`K/Combat.h:509`). Rise: about 5 s (`off3:280`).
4. **Maximum MP:** HDKO's code form (finding 3).
5. **Speed deltas** that add up (finding 4).
6. **`ItemGroup` tests:** 9 as "potion", 255 as "item effect" (`ME:3620`, `:3892-3893`). Rise: weapon class.
7. **Id arithmetic on the skill number:** nation = id ÷ 100000, the thresholds 300000 and 500000 on the raw id. Rise ids are XOR-obfuscated (`tables/magic.md:92`); class and nation come from `skill_page_id`. Only the client-proven threshold "plain number 400000" exists (`tables/magic.md:94`).
8. **Type-3 direct types** by number except 1 and 2; **warp types** 26 and 30; **type-7 arm 1**; **type-5 kinds** 1, 2, 5, 6; **buff types** 5, 20, 22 and everything from 165 (section 3).
9. **`SuccessRate` as a cast roll** (finding 7); KO's status-rate column does not exist in Rise.
10. **Stamina, HP cost, `UseStanding`, the class-stone item resolution of `BeforeAction`:** the Rise columns are constant 0 or have another range.
11. **The client-claimed swing interval and distance** of KO's attack packet: Rise's toggle carries neither; the server swings.
12. **The GM one-shot damage, event and zone rule lists, the per-type throttle, the Instant Magic exemption, the archer "captain" windows.**
13. **Party, clan, siege, pet and summon arms.** Party is Phase 6, pets and mounts Phase 4.
14. **Freeze as a buff type that grants "blinking".** Rise separates spawn protection (K111) from the freeze slot.
15. **Half refund of resurrection stones, life-stone revive, bind stones.** No Rise evidence.

## 8. Per-task checklist

### Task 24: combat core

Read first: `hdko-doc/AttackValidation.md`; `Upc:9793-9942` (`ValidateAttack`); `Unit.cpp:118-260` (`Unit::Attack`); `CM` whole file (196 lines); `hdko/docs/research/2026-08-03-phase1-combat-exp-hp.md` P1.1.

- [ ] Gate order for a swing: attacker state (sitting, dead, cannot act) → rate → weapon → range by server positions → target state. Sitting refuses an attack (`Upc:9803-9806`).
- [ ] A swing that fails a later gate still uses its interval slot (`Upc:9835-9842`). In our timer form: schedule the next swing one interval ahead before judging range, so a failed swing is not retried every tick.
- [ ] The corpse guard and the spawn-protection guard live in the damage path, not only in the request gate, because monsters, skills and area effects do not pass the request gate (`Unit.cpp:128-149`, `:357-369`).
- [ ] One hit function for players and monsters with an "attacker is a monster" switch (F6, F7).
- [ ] Hostility is decided by the target (nation, zone PvP rule); a refused target shows the swing and deals nothing (`Unit.cpp:188-200`). Rise decides whether a refused swing is shown.
- [ ] Zero damage is not an event (no record, no aggro). Damage is at least 1 only for a landed basic hit (`CM:133-135`).
- [ ] `CombatProfile` inputs: F1 to F5, with the buff amounts added as separate terms (section 4.2), so Task 28 can attach without changing the formula.
- [ ] Do not take: client-claimed delay and distance, wear 2 to 5, the 15 m base reach as a fact.

### Task 25: cast flow, types 1 to 3, triggers

Read first: `hdko-doc/MagicEngine.md` (cast-bar gates); `hdko-doc/MagicEngine-implementation.md` §1.4, §3, §4.1 to 4.3, §5; `ME:4224-4729` (`Cast`), `ME:3573-4222` (`Validate`), `ME:3324-3461` (`CheckCastTime`), `ME:4842-5156`, `ME:5253-5419`, `ME:5741-5966`; `Upc:10179-10222`, `:10424-10518`.

- [ ] Decide with the controller: phases come from the client (finding 1). Model `OpenCast` (2.3) instead of a server-fired `Casting { fires_at }`.
- [ ] One validation function with a stage argument; it never mutates. The chain order of 2.2, minus the "do not take" rows.
- [ ] Charge order at landing: MP → first effect type → (refused: stop) → cooldown → second effect type → item → records, result last (2.2 a to i, 2.4).
- [ ] A missing effect row or `Type1` 0 returns before any charge.
- [ ] Resist or miss still costs MP, item and cooldown.
- [ ] Cooldown is stamped at landing, not at the request; a refused or interrupted cast leaves none. This also closes G-P3-20.
- [ ] Area casts: the caster's point is bounded (gate 20); each candidate is filtered by the moral, alive, not protected; each valid target once.
- [ ] Projectiles: the ledger of 2.6; a landing on a corpse does nothing.
- [ ] Over-time slot with an owner id; the 2 s step as a setting.
- [ ] Hidden type-4 rows (3.3): look the row up by `magic_id`, not only by the named types; the chance is one registered guess.
- [ ] Triggers have no HDKO model. Per-unit charge state as tick-driven fields: count, first hit time (`charge_lifetime_seconds`), last hit time (`charge_cooldown_seconds`), cleared on death (`tables/magic_trigger.md:37-46`).
- [ ] Units: `cast_range` metres, radius columns centimetres, cast time open (finding 2). Convert once, at content load, into typed fields (R-RUST-4).

### Task 28: buffs and type 4

Read first: `hdko-doc/MagicEngine.md` "ExecuteType4"; `hdko-doc/MagicEngine-implementation.md` §4.4; `ME:6036-6394`, `ME:625-910` (the column choice per buff type), `ME:152-416` (buff or debuff), `ME:3518-3571`, `ME:2976-3058`; `Unit.h:693-917`, `:986-1048`, `:1127-1193`, `:1427-1475`.

- [ ] `BuffSet` keyed by buff type; exact amounts stored per entry; removal subtracts them (4.2).
- [ ] Remove the replaced entry before reading the stats a percent scales (3.4).
- [ ] A per-buff-type function chooses the columns; an unknown buff type applies nothing and is registered (R-PROTO-1), never "all columns".
- [ ] Duplicate rule and debuff refresh as guesses with register lines; the test `same_buff_type_replaces_per_the_evidence` decides.
- [ ] Speed: two layers and one pure fold function (4.6); the freeze slot separate.
- [ ] Expiry by comparing `ends_at` in compute; the end record from apply; remaining milliseconds for a unit entering view.
- [ ] After a change of maximum HP or MP: clamp, then push, in the same tick (Review Focus 5; HDKO's −770 HP bug).
- [ ] Saved buffs: replay through the normal effect rows with the remaining time, no cost, no cooldown; drop ended ones (4.4).
- [ ] Death removes over-time slots and non-saved buffs (guessed); cures never remove normal buffs.

### Task 29: regeneration and sitting

Read first: `hdko/docs/research/2026-08-03-phase1-combat-exp-hp.md` P1.5, P1.6; `Unit.cpp:558-709`; `K/Combat.h:504-549`; `hdko-doc/StateChangeValidation.md`.

- [ ] One "next regeneration at" field per unit; the pass is gated by posture (F13). Standing: MP only (observed).
- [ ] The posture request is validated separately from the server-side setter: dead refuses; only the standing and sitting values are client-settable; other states come from the server (`hdko-doc/StateChangeValidation.md:67-71`).
- [ ] Sitting blocks the basic attack (Task 24's first gate). Whether a cast or a move stands the player up is R3-10's.
- [ ] HP after regeneration is clamped against the **effective** maximum, buffs included.
- [ ] Monsters: F14 as a guess; no record for a monster's regeneration in HDKO; Rise's observer carrier is R3-10's.
- [ ] Do not take: the 6 s interval, the mage low-MP bonus as a fact (class-specific, not observable with the Priest; register it or leave it out).

### Task 31: types 5 to 9 and 18

Read first: `hdko-doc/MagicEngine-implementation.md` §4.5 to 4.9; `hdko-doc/DeathSystem.md` "revival-point trap"; `hdko-doc/SkillIdLadders.md` §4, §5 (for what not to copy: id tables); `ME:6396-6643`, `ME:6823-6937`, `ME:6938-7120`, `ME:7564-7700`; `Unit.h:1015-1048`.

- [ ] Type 5: kinds 3, 4, 7 only; the dead/alive filter; refund gate; skill revive kept apart from the town revive (3.5).
- [ ] Type 6: refuse and register (3.6).
- [ ] Type 7: sleep as a deadline the AI reads; taunt from Rise data (3.7).
- [ ] Type 8: the table of 3.8; client points bounded; anchor re-seeded through the Phase 2 paths.
- [ ] Type 9: the state decides what breaks it; a move breaks only state 1; attacks and casts of types 1, 2, 3, 7 break both (3.9).
- [ ] Type 18: placed actors with a deadline, owner nation, a live cap; mounts and pets refused (3.10).

## 9. Open points and hand-offs

| # | Point | Evidence | Owner |
|---|---|---|---|
| H-1 | The first byte of c2s 0x19 and the second byte of s2c 0x19 behave as the magic phase (1, 3), not as a caster type or hit type | finding 1 | Task 16 (catalog names, enum link to `MagicOpcodeBluePrint`); peer for `blk3` R3-06 and `enum3:53-54`. Task 15a's TCP walker can repeat the count on the streams not decoded here (S1, S3, D4, D6B) and measure the time between the two requests, which also settles the cast-time scale of H-2 |
| H-2 | `blk3:80` gives `CastTime` in seconds and `Range` in centimetres; the table data contradicts both | finding 2 | peer (R3-06); session A for the cast-time scale |
| H-3 | Plan Task 25's server-fired cast phase versus client-driven phases | finding 1 | controller (R-PROC-2) |
| H-4 | Maximum MP formula fits; `off3:266` still says open | finding 3 | Tasks 22 and 27; register line |
| H-5 | The projectile leg (phase 2, c2s and s2c 0x21) was never captured | 2.1, 2.6 | needs a Rogue or Mage capture; else guessed |
| H-6 | Chance source of hidden stun and slow rows | 3.3 | observation (`tables/magic.md:213`) |
| H-7 | Buff stacking, the speed arithmetic of types 6 and 40 together, which buffs are saved, what death removes | 4.2 to 4.6 | session A `#a8`, `#a11`; R3-07 |
| H-8 | Whether a refused cast needs a 0x20 to unlock the client's skill | 2.5 | R3-06 (handler of 0x16 `send_remove_skill_lock`) |
| H-9 | `Server_RecastSavedMagic`: login path or operator command | 4.4 | R3-07 |

This document is not yet in `docs/README.md` (R-PROC-5); the index line is the controller's.
