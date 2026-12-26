# Phase 7 values checked against the official web (2026-12-23)

The local web research of 2026-12-23 (git-ignored, not copied here) read the official patch notes (PN), the official
forum (F, posts by staff) and the official event pages. This page lists, per Phase 7 task, what our server holds, what
the newest official source says, and what was done. Every value stays `guessed` (R-PROTO-10). Where sources disagree
the newer official one is named first. PN pages are `https://www.riseonlineworld.com/en/patch-notes/<version>`, forum
threads `https://forum.riseonlineworld.com/konular/<id>`.

## Changed on this branch

| Task | Value | Was | Is now | Source |
|---|---|---|---|---|
| 15 Blood Valley | winning score | 1500 (client calendar text, PN 2.0.9 of 2022) | **750**, the placed room's own `WinningScore` | F 13020 (official guide, edited after PN 14.0.0 of 16 Jul 2026): 750, 20 minutes; the room's value agrees. The calendar text and PN 2.0.9 are older |
| 15 Blood Valley | draw and loser paid from | 750 | **375** | F 13020 (same edit); PN 2.0.9 had 750 beside the old 1500 |
| 16 surrender vote | `EventSurrenderVoteMs` 30 s | basis: the client's bar | the same value; basis adds PN 14.0.0 | PN 14.0.0 (16 Jul 2026): screenshot with 24 s left and the bar part-way down; silence counts as No |
| 16 surrender vote | the starter's voice | its request was no voice | **the request is its Yes**, and its window shows the choice | PN 14.0.0: the window reads "Current Yes:1, No:0" right after the start |
| 17 Deathmatch | who draws from the pool | every player inside | **only a player with 10 kills** (`pool_minimum_kills`); the places are paid to all | PN 12.0.0 (25 Dec 2025) |

Files: `tools/ro-import/src/level_spawner/settings.rs`, `migrations/content/0321_event_settings.sql` (not applied outside
test databases yet), `migrations/content/0540_event_duel_settings.sql`, `docs/data/event-configuration.md`, the expected
seed row in `tools/ro-import/tests/level_spawner.rs`.

## Confirmed, nothing to change

| Task | Our value | Official source |
|---|---|---|
| 15 Crystal Fortress War | 50 points, draw from 25 | F 12820, PN 2.0.9 (the event page's 100 is older) |
| 15 Inferno Temple | 50 points, level 84, gear score 3000, doors every 10 minutes | PN 9.5.0 (21 Aug 2024), PN 11.0.3, PN 12.0.1; F 18698 |
| 17 Deathmatch | 50 players, 1 minute of preparation, out after three leaves | PN 9.3.0, PN 10.0.3 |
| 21 Sevenfold | 120 minutes; 5 minutes for the clan of the last hit, 5 for its nation; 20 % more players | PN 11.0.0, PN 15.0.0 (8 Aug 2026), PN 12.0.0 |
| 23 Castle Defence War | hold the Hearth of the Castle 30 minutes within 60 | PN 12.0.1 (2 Jan 2026) |
| 28 spin board | 5,000,000 gold a spin, level 80, 50 spins | PN 9.2.2 (10 May 2024), PN 11.0.4 (13 Nov 2025: at most 5 times 10) |
| 30a lucky draw | 10,000 players at most, 10 s between two tickets | F 14797 (staff guide, 23 Sep 2022); F 17419 (6 Apr 2023) |
| 36 king's election | 1 day of nominations, 1 of votes, voters from level 80 | PN 7.0.0 (26 Sep 2023), PN 9.3.1 (30 May 2024) |

## Contradictions and open points for the user or the RE peer

| Task | Point | Sources |
|---|---|---|
| 36 king's election | Length of a reign: a month from the 15th (F 19669, staff, 15 Sep 2024) or 15 days (PN 7.0.0, 2023; PN 12.0.0 of Dec 2025 gives the king's sigils "every 15 days") | **decided (K279): monthly**, candidates on the 13th, votes on the 14th, the new king on the 15th |
| 36 king's election | Who may vote: XP, Battle, Farm and Craft premium (F 19669, 2024); we take every premium but Elite (shop texts) | **decided (K279): as built**, a known difference |
| 11b Kaleb | The Crystal of Balance is defended 400 s (F 18270, staff guide, 26 Jul 2023); the wave spawner of the level opens its door after 230 s | the client's level data counts; PN 6.1.1 rearranged that phase after the guide |
| 18 mount race | Every official text names checkpoints that hand out race skills; the level has one start and one finish (`re-partA-events.md` A10) | open: the checkpoints may be other actors |
| 31 hunting race | The official "The Hunt" event (PN 16.1.0, 24 Nov 2026) is a personal goal within a time limit with a guaranteed reward and a pool, not a ranked race; our weekly race (K233, K247) is our own | the user's decision stands; the official event is not built |
| 25 seasons | The newest official end of a season is the first week of each month at the maintenance (PN 11.0.3, 29 Oct 2025); we end it on the 1st at 22:00 (user's decision) | the decision stands |
