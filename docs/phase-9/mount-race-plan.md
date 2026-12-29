# The mount race in the event director (K390 (3))

Phase 9, group G1, branch `phase-9/g1-mount-race`. K390 (3): the event director runs the mount race. Before this work
the race's rules existed as pure functions (`ro_game::event::mount_race`, Phase 7 Task 18) but the director never
started it (`event::module::is_built` was false for `MountRace`).

## Sources

- Phase 7 plan Task 18; RE 7-13 (`docs/phase-7/re-events.md`): one run from the gate to the finish, places by finish
  order, 10 placement gifts; `PlayersRankTablosu` of `ClientUpdateRaceRank` is an int32 list compared with
  `PlayerState.GetPlayerId()`, first place first.
- `docs/phase-7/client-event-assets.md`: `L_MountRace` holds one `MountRace_StartPoint` and one `MountRace_EndPoint`
  (box volume at (-19670.6, -21743.7, 140.6) and (42961.9, -13043.8, 433.4)); no checkpoint, no lap object.
- P9-053 (`docs/phase-9/re-p9-041-052-053-060.md`): the fastest mount of `DT_MountInfoDB` runs 1100 UU/s; the finish
  box's size needs a level-actor export.
- RE g1-mr (`docs/phase-9/re-g1-mr-mount-race.md`, peer 40c017cfc and fbebe6d0e): the finish box
  (`MountRace_EndPoint`, `BoxComponent` extent 32 on each axis at scale 1); the race grants **no mount**, everybody
  rides its own; `EventRoom_Mount_C` is a timed event (`EventEndTime` 30, `WinningScore` 100). This corrects RE g1's
  reading of `ClientEventStartNotifyMount` as a timed event mount: it is the race's start notice with its seconds
  left.
- The rewards: the class default of `EventRoom_Mount_C` names one Epic Rune (701100200) as `WinGift` and one Basic
  Rune (701100300) as `LostGift`, but the room placed in `L_MountRace` (`EventRoom_Mount_2`, level export of
  2026-12-23) overrides `WinGift` with ten entries (three Royal Chests 385054000, seven Treasure Tokens 385065000):
  the placement rows the import already holds (RE 7-13). The placed room is what the official server runs, so the
  places keep these rows; the runes are not used.

## The official rules (G1-MR-Q3, researched 2026-12-28)

Sources: the event page `riseonlineworld.com/en/events/mount-race` (2022) and the GM guide
`forum.riseonlineworld.com/konular/binek-yarisi-mount-race.16917` (2023; the newer one wins where they differ).

| Rule | Source | Here |
|---|---|---|
| level 60 or more, and an active mount of one's own | guide, page | built: `minimum_level` 60 (seed) and the registration's mount check (`MemberRefusal::NoMount`, the rider owns a registered mount whose time has not passed) |
| daily at 10:00, 15:00, 18:00 and 06:00 (other sources also 03:00) | guide | the seeded calendar schedules, unchanged |
| 20 riders per map | guide | built: `configuration.maximum_players` 20 (content 0917, seed `MOUNT_RACE_RULES`) |
| everybody waits 30 s, then the gates open (1 min of preparation in all) | guide | built: `configuration.gate_wait_s` 30 is the run's preparation; the room's start wait before it stays `EventRoomStartWaitMs` |
| everybody starts with **Blink** (20 m forward, 20 s cooldown) | guide | built: the nine skills of `content.event_default_skill` (`L_MountRace`) are castable by the riders of the race room; Blink needs no item |
| **check points** give a random skill: Massive Slow, Slow (3 s), Thunderstruck (stun 3 s), Swap, Freezing Bolt (3 s), Speed (+25 %, 10 s); later Magic Barrier (10 s) and Dispel | guide | the eight are the other skills of the bar, matched by name in `MAGIC` (29960750, 29960745, 29960748, 29960747, 29960746, 29960749, 30024814, 29960742); each needs its use item (660001110 … 660001270), which a check point gives. **Built server-side** (RE c1cc5c485, fcd31dc66: the 12 `GiftBox_C` of `L_MountRace` overlap on the dedicated server, which gives one of `GiveItems` at random): a rider's step within a box's radius gives one of `configuration.gift_items` (the eight, content 0918) as an item into the bag, once per box and rider in a race; the boxes (`configuration.gift_boxes`, content 0919): the 12 `GiftBox_C` of the level export v11, each with its `Sphere` centre and radius 247 cm (observed) |
| NFT mounts are faster than Rise Cash mounts | guide | nothing to build: each rider is judged at its own mount's speed |
| places 1–3 one Royal Chest each, 4–10 a Treasure Token (9 tokens craft a chest) | guide | already so: the placed room `EventRoom_Mount_2` gives exactly these ten place gifts (K393 (5)); the 2022 gold pool (100 g entry, 5 % tax, 50/30/20) is gone in 2023 |
| obstacles: the Oracle stuns 3 random riders for 3 s at the start, Runic Golems and falling rocks, ice, slimes on the bridge, wind, a gate that sends forward or back 50/50, a cave, a labyrinth | guide | **not built**, listed: level Blueprint logic of the client's map (`YuvarlananTas`, `TasDestroy` and the rest); what the server must do for them (the Oracle's stun at least) needs RE |

## What runs

| Part | How | Status |
|---|---|---|
| Schedule | the seeded `mount_race` event (−8) and its calendar schedules, as for every room event | unchanged |
| Entry | registration as a free-for-all room (`Places::Free`): at least `EventMinimumTeamSize`, at most `maximum_players` (20) riders, placed on the level's start points; level 60 and a mount of one's own | guide F 16917 |
| Course | the finish box of `content.event_definition.configuration.finish` (content 0911, seed `MOUNT_RACE_COURSE`): `MountRace_EndPoint`, half extent 32 × 32 × 32 cm | RE g1-mr |
| Mounts | none from the event: everybody rides its own, and the movement check judges each step at the rider's own speed (its mount, its sets' bonus, its buffs) | RE g1-mr |
| Steps | each accepted client move of a room member goes to the run's module once a tick (`Events::note_step`, `EventModule::on_player_step`) with the speed it was judged at; a crossing sooner than the straight way at the fastest the rider's own mount ran in the race is a `SpeedExceeded` violation and no finish; a rider whose speed is unknown is not judged | Phase 7 Task 18 rules, RE g1-mr |
| Ranking | `ClientUpdateRaceRank` when the order changes, at most once a second; finishers by time, then the others by the way they made, then who has not moved | interval guessed |
| Rider id | each rider named by its character id | RE ca60ee7d1: the client's local `PlayerId` is the character id (never replicated) |
| End | the run's time limit (30 min, K88), or when every rider inside is through | Phase 7 Task 18 |
| Result | the first finisher still inside wins; finishers still inside get the reward of their place (`ResultKey::Placement`, the imported rows 1 to 10 of the placed room: three Royal Chests, seven Treasure Tokens) and take part in the pool draw | Phase 7 Task 18, K226 (3), RE 7-13 |
| Records | `ClientEventStartNotify` and `ClientEventStartNotifyMount` (the race's start notice, its seconds left) at the start, `ClientUpdateRaceRank`, the room's paid result (`ClientGameEnded`, gift windows) | as every room |

## Not built

- The obstacles (see the rules above).
- A taken check point stays visible on the client (this server replicates no `GiftBox_C`, so it cannot destroy
  it there).
- The refusal of dismounting (Phase 7 Task 18): no source names it.
- `GiftBox`, `skyActor` and the rolling stones of the level (what they do is not known, RE).
- The gate: the run's preparation is the wait at the gate; the level's own `OpenTheGate` timer is the client's.

## Tests (not run here, K383)

- `event::mount_race::tests`: each rider is judged at its own mount; `event::module::tests`: the first rider through
  wins and the race ends when everybody is through; a finish faster than the own mount allows is a violation and no
  place; a race without a course does not take place; the ranking goes
  out when its order changes, at most once a second.
- `tests/events`: `a_mount_race_sends_the_order_of_its_riders` (`// covers:
  rpc:MMOPlayerState_C.ClientUpdateRaceRank`).
- `ro-import`: `the_later_migration_holds_the_course_of_the_mount_race`; the seeded configuration in
  `tests/level_spawner.rs`.
