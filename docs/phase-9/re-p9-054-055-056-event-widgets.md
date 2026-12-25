# Phase-9 P9-054 / P9-055 / P9-056 — lucky-draw, ranking, hunt widgets (2026-12-24)

Offline kismet of the UserInterface widgets (build-17). No player data.

## P9-054 (T30a) — Lucky Draw: time units in the details window; GM open/close
`WBP_LuckyDraw_Wnd_Details` / `WBP_Lucky_Draw_Statement` carry **`EventStartTime`, `EventEndTime`,
`EventDurationTime`, `DurationTime`, `Duration`** (DateTime / duration fields) plus a **`Minutes`** conversion
node and a `NextRankRefreshTime`. ⇒ the detail window's times are **DateTime absolutes** (EventStartTime,
EventEndTime) and a **Duration**; the window formats the remaining time to **minutes** (the `Minutes` node),
so the displayed unit is minutes (from a DateTime/Duration computed against the current time). **GM open/close**
is done from the RAP admin panel's **`WBP_RAP_EventManager_SubLucky`** sub-page (the GM lucky-draw manager),
not a player control. So the draw times are server DateTimes shown as a minutes countdown; GM opens/closes via
the RAP EventManager.

## P9-055 (T25) — Ranking: what the list counts
The ranking list (`ClanRankings`) is driven by the clan **`Ranking`** / **`Points`** fields (the clan's
ranking points), and the window exposes **`CharacterScoreBtn`** and **`BattlePointBtn`** toggles. ⇒ the
ranking "bowl" list counts **clan ranking Points** by default, with alternate modes for **Character Score**
and **Battle Points** (the two buttons switch what the list ranks by). So "what the bowl list counts" =
Points / Character-Score / Battle-Points depending on the selected tab, each sorted descending to produce the
rank order.

## P9-056 (T31) — Hunting race (The Hunt): how a player sees the list
`WBP_TheHuntEvent` (+ `WBP_TheHuntTaskRow`, `WBP_TheHuntRewardRow`, `WBP_TheHuntPoolPopup`,
`WBP_TheHuntWinner`) shows the player a **task list**: per-task counters **`CRKillCounters`**,
**`CRGatherCounters`**, **`CRFishCounters`** with a **`CurrentCount`** / target per task, the task's
**`InTaskName` / `InZoneName`**, a **`CRCompletedCount`** (how many tasks done), and a **reward pool**
(`CRHasPool`, `CRPoolViewItems`, the pool popup) plus a **`WBP_TheHuntWinner`** display. ⇒ a player sees The
Hunt as a **list of kill/gather/fish tasks**, each with its own progress counter (CurrentCount vs target) and
zone/name, an overall completed-count, and the reward pool; the winner view shows the finisher. So "how a
player sees the list" = the per-task progress rows (kill/gather/fish counters) + completed count + reward
pool, from `WBP_TheHuntEvent`.

---
Rows ticked: P9-054, P9-055, P9-056. Evidence: kismet of `WBP_LuckyDraw_*` / `ClanRankings` /
`WBP_TheHunt*` (build-17). Game data only; no player/character data, no network addresses, no keys.
