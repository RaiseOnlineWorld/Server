# HDKO study: towers, time bosses and monuments (input for the Phase 7 plan)

**Task:** plan Task 7a (`docs/superpowers/plans/2026-12-11-phase-3-combat.md`), K132 Q12, D-10. **Gaps:** G-P3-03, G-P3-04 (`docs/phase-0/gap-list.md`).

**Status of every point below: inspiration, not evidence (K40).** HDKO is a Knight Online (KO) server. It models KO events (world bosses, castle siege, nation wars), not Rise Online. No value, timing, rate or position in this document is a Rise value. Rise values come from official observation (K33, spec 18.3) and from the client data already in the approved 14h tables. Nothing in Phase 3 code uses this study; Phase 3 spawns normal spawners only (D-10).

HDKO sources read (read-only): `C:\ko\hdko\Server\docs\server\{WorldBossCalendarSystem, EventScheduler, EventHub, ObjectEventSystem, MonsterAggression, WarSystem, SiegeSystem}.md`. The code files they cite (`hdko/game/events/`, `hdko/game/world/`) were not needed beyond what the documents state.

## 1. Terms

- **Time boss (Rise):** a boss that appears at fixed hours of the day or inside an hour window. Rise has `bossTimeSpawner_C` (fixed hours) and window bosses (`GetBosTime`) in Death Valley (`docs/data/event-spawn-model.md` 4, Cases 2 and 3).
- **Tower (Rise):** the 237 placed `AICharacter_ChildKule_C` actors (SSID 100000, "kule" = tower) in the level export. They are monsters placed without a spawner; `tower_nation` is a verified property, `target_area_radius` a guessed one (`tables/spawn_point.md` 2b, decision 5, open question 3).
- **Monument / crystal (Rise):** `monomentSpawner_C`, `BP_SevenfoldMonument_C`, crystals and doors are static level actors driven by an event module (`event-spawn-model.md` 7).
- HDKO has no "tower" in the Rise sense. The closest HDKO ideas are the **castle-siege monument** (an NPC whose death transfers ownership) and the **war flag** (a capture count). Both are described in section 4.

## 2. How HDKO models a boss calendar (inspiration)

Source: `WorldBossCalendarSystem.md`.

| Idea | HDKO shape | Remark for Phase 7 |
|---|---|---|
| One table, one system | `world_boss_calendar` rows `(proto, zone, position, interval_ms, chain_next_proto, note)` drive every recurring boss; nine published events are rows, not nine systems | Matches our model: one `event_definition` + `event_schedule` + `spawn_point_entry` set, no per-boss module |
| Cadence row | `interval_ms > 0`: due at boot, then again `interval` after each **death** | Rise differs: Rise counts the delay from the restart or the hour, not from the death (decision 4 of `event-spawn-model.md`, K64). Do not copy "after death" |
| Chain-only row | `interval_ms = 0`: appears only when its predecessor falls (`chain_next_proto`) | Rise has no known chain in the data. Rise has boss-triggered spawns through AgreeHpTurns (14f); a chain would need Phase 7 observation first |
| One live boss per row | a boss nobody kills stays up and its next appearance never comes | Rise: a field boss killed at start waits a fresh delay; a boss with ReSpawn false is removed. Different rule |
| Latch | a due row's next stamp is `now + interval`, never walked forward; a stalled tick releases one boss, not several | Good engineering idea for our scheduler: `event_schedule.missed_start` and the unique run per occurrence already cover it. Test it |
| The map must not own the clock | the spawner's own default respawn must be zeroed or it competes with the calendar | Our equivalent: a time boss row in `spawn_point_entry` must not also respawn through the normal respawn timer |
| Monotonic clock | durations only, never wall-clock hours | Our schedule uses wall-clock minutes in `event_time_zone` (K64); only durations inside a run should use the injected monotonic clock (R-ARCH-8) |
| Previous corpse cleared at the next placement | loot is created on the death path, so the body is not removed under it | Relevant to loot ownership of Task 30; keep the corpse until the loot window ends |
| Lock order | collect due rows under the system lock, place outside it | Not applicable: our tick has no locks (R-ARCH-3) |
| One proto on several maps | `AliveCountOf(proto)` instead of `IsAlive(proto)` | Needed if one boss npc id appears in several channels or levels (Rise time boss 21001 at 23 h on two levels, G-P3-04) |

HDKO's positions for events without a published place were **borrowed from a random-boss table with a stated rule**. We do not do that: a Rise position comes from the level export or from observation, or the row stays disabled and `guessed`.

## 3. Appearance windows, respawn and the scheduler (inspiration)

Source: `EventScheduler.md`, `EventHub.md`.

- **Schedule rows:** type (war, vroom, room), zone, up to five fixed hour/minute pairs, seven weekday bits, enable flag, level gates. Awkward points HDKO itself lists: five fixed time columns, no dates, no time zone, no missed-start rule. Our `event_schedule` already fixes all four (`kind`, `weekday_mask`, `start_at`, `missed_start`, `event_time_zone`).
- **Dispatch gap:** HDKO rows for systems with no registered opener loaded cleanly and never fired. The fix was a registered opener per zone. Lesson for Phase 7: `event_definition.module` must exist in the module registry and boot must refuse a schedule whose module is missing (the spec 12 validation already says so); a silently inert schedule row is the failure to avoid.
- **One competitive event at a time:** HDKO enforces it with a hard-coded check and notes that gates are inline, not a central registry. Ours is `exclusive_group` with a partial unique index (decision in `event-spawn-model.md` 2). Keep the database rule.
- **Phases of a run:** HDKO opens an event, runs sign-up, play and finish windows from per-zone option rows, then finalizes and pays per-participant rewards in a pass that cannot be skipped by a missing reward row. Lesson: pay participation rewards outside the winner/loser branch (a reward row missing for a side must not drop the participant). Rise's reward shape is `event_completion_reward`; which Rise rewards are per participant is Phase 7 observation.
- **Missed hours:** a schedule that cannot open because an earlier event still holds the slot never opens. Our `missed_start` modes (`skip`, `run_late`, `run_if_within`) and `exclusive_group` must be tested together for the same case.

## 4. Kill hooks, rewards, and tower or monument ownership (inspiration)

Sources: `WorldBossCalendarSystem.md` 4, `SiegeSystem.md`, `WarSystem.md`, `ObjectEventSystem.md`.

**Kill hooks and rewards (boss).**
- A kill message is published on a bus; the calendar retires its live slot and re-arms the cadence. Extra rewards are paid only when the kill retired a live calendar slot, so the same monster killed elsewhere pays nothing extra.
- Rewards a drop row cannot express (a timed rental, an area grant to everyone near the corpse) are paid by the hook, not the drop table. Radius for the area grant was a server choice (the published rule gave none).
- Loot rights extend from the last hitter to the killer's party at the moment of the drop.
- Phase 7 mapping: a boss kill must produce a typed event (`Effect` or inbound message) that the event module consumes in the apply phase (R-ARCH-2); area grants are one effect per recipient. Our D-4 (kill credit to the top damage dealer) differs from "last hitter"; the official rule is Phase 7 observation.

**Monument capture (siege).**
- A castle monument NPC (type 61) is the win condition: whichever clan kills it during the war phase becomes owner; the last capture wins. The death path only **enqueues** the report; the maintenance tick applies it, so combat never mutates ownership directly. This is exactly our rule (R-ARCH-2): the kill produces an Effect and ownership changes in apply.
- Phase machine: idle, registration, war, idle; durations are constants; opening is manual (GM command) unless scheduled. Owner persists through a separate save seam.
- Rise status: we have no Rise data for ownership of towers or monuments. The 237 towers carry a nation and an attack area; whether a tower can be captured, what it gives, and whether it respawns is open (`spawn_point.md` open question 3).

**Nation war flag (war).**
- A flag object counts captures per nation; the war is decided at a fixed count (4 in HDKO). The war state is a per-zone registry on the world, with open/close and victory transitions; interactive objects (gate, lever, flag) check it.
- Phase 7 mapping: Blood Valley style events (`event-spawn-model.md` Case 4) would use `event_run` plus a module state. The count and the object classes come from the Rise blueprint bytecode, not from HDKO.

**Gates and levers.** HDKO treats a map object as two halves, a placement row and a damageable body, and says "destroying a gate IS opening it". Rise has `GateActor_Child*_C` and levers as level actors (`event-spawn-model.md` 7); their state machine is Phase 7 and needs the Rise bytecode.

**Passive aggression and leash.** HDKO's damage-ledger and leash rules (`MonsterAggression.md` 4 and 6) are already used as guessed defaults for Phase 3 AI (D-4, D-5). Boss-specific aggression is not described there and is not assumed.

## 5. What Rise data already covers

| Need | Rise source (approved 14h tables) | Covered |
|---|---|---|
| Time boss hours and positions | `spawn_point` of class `bossTimeSpawner_C` (4 locations each), `event_schedule` rows -1..-3 (daily 09:00, 17:00, 23:00; random delay from `MaxRegTime`), `event_definition` -1 | hours and positions from the level export; row status `guessed` for the load flag |
| Window boss (random respawn) | `spawn_point_entry` respawn 3600..14400 s, 69 locations (Bloodspiller); window bosses event -4 | respawn bounds from the level; hours `GetBosTime` not in the client |
| Towers | 237 `spawn_point` rows (SSID 100000) with `tower_nation`, `target_area_radius` | placement and nation verified; behaviour unknown |
| Server-only actors | `npc_server_template` (towers, event crystals, PvP actors) | class guessed (G-P3-03) |
| Event stages and spawn lists | `event_stage`, `event_spawn` (`add`/`suppress`, `despawn_on_end`) | structure; contents per event are Phase 7 |
| Schedule engine rules | `event_schedule` (`kind`, `missed_start`, `exclusive_group`, `channel_scope`) | yes |
| Boot after downtime | `event-spawn-model.md` 3 (close open runs, compute last occurrence, `missed_start`) | yes |

## 6. What needs Phase 7 observation (not answerable from HDKO)

1. Official hours of the window bosses (`GetBosTime`) and the real respawn after a kill versus the level values (`IsLoadDB` override) (G-P3-04).
2. Whether the delay counts from death or from the hour, and what a restart does, checked against the official server (decision 4 assumes the Rise blueprint reading).
3. Time boss 21001 at 23 h on the two levels named in G-P3-04, and the boss channel rule (10 percent) and `IsGolbalMainZone`.
4. Tower behaviour: attack, area radius, nation hostility, respawn after destruction, rewards, capture or ownership if any (`spawn_point.md` open question 3).
5. Kill credit and loot rights of bosses (top damage, last hit, or party) and area rewards.
6. Chains between bosses, if Rise has any.
7. Event-actor class of the ten templates missing in MonsterInfoDb and the user enum names of `EventObjeType` (G-P3-03; needs the exporter or the catalog).
8. Announcement timing before a boss or event (`clinetPortalEventNotification`).

Each point is captured through the proxy and screen readings only, never by injecting into the official client (spec 18.3).

## 7. Ideas worth carrying into the Phase 7 plan

- One scheduler, rows not modules per boss; boot refuses a schedule row whose module is unknown.
- A latch test: a stalled tick releases one run, not several.
- A boss kill is an inbound event; ownership or reward changes happen only in apply.
- Participation rewards outside the winner/loser branch.
- `AliveCountOf` for a boss id present in several instances.
- Tests that pin "chain or hour rows never appear on a clock of their own" when such rows exist.

## 8. What not to carry over

- Any HDKO number, interval, radius, rate, reward item or flag count.
- "Interval counted from death" as a rule.
- Guessed positions borrowed from another table.
- Manual-only opening as the default; Rise events are scheduled (K64).

## 9. Gap list link

Task 41 adds one row to the Phase 3 gap list pointing here: "towers and time bosses: HDKO study done, Rise behaviour needs observation (points 6.1 to 6.8), Phase 7". Nothing in Phase 3 depends on it.
