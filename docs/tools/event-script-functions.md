# Event script functions

Generated from `crates/ro-script/src/event`: `cargo run -p ro-script --example script_api_files`. Do not edit. How event scripts work: `event-scripts.md`.

| Function | Gives back | Hooks | Arguments | What it does |
|---|---|---|---|---|
| `ev:code()` | a text | all | – | The event's code. |
| `ev:stage()` | a number or nil | all | – | The number of the running stage; nil for an event without stages. |
| `ev:time_left()` | a number or nil | all | – | Seconds until the end; nil for an event without a fixed length. |
| `ev:score(team)` | a number | all | `team`: a whole number from 1 to 2 | The score of a team as the hook began. |
| `ev:players(team?)` | a number | all | `team`: a whole number from 0 to 2, 0 when left out | The players inside: of a team, or all of them for 0. |
| `ev:alive(group)` | a number | all | `group`: a text of 1 to 80 characters | The living monsters of a spawn group of the event. |
| `ev:config(key)` | a number, a text, true, false or nil | all | `key`: a text of 1 to 80 characters | A number, text or switch of the event's configuration; nil when it is not set. |
| `ev:get(name)` | a number | all | `name`: a text of 1 to 80 characters | A number kept with ev:set in this run; 0 when none was. |
| `ev:set(name, n)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `name`: a text of 1 to 80 characters; `n`: a whole number from -9007199254740991 to 9007199254740991 | Keeps a number for this run, up to 32 of them. An event of a zone has it again after a restart. |
| `ev:add_score(team, n)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `team`: a whole number from 1 to 2; `n`: a whole number from -1000 to 1000 | Adds to the score of a team, or takes from it; it never falls below 0. |
| `ev:set_stage(number)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `number`: a whole number from 0 to 32767 | Goes to a stage of the event. |
| `ev:timer(name, seconds)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `name`: a text of 1 to 80 characters; `seconds`: a whole number from 1 to 86400 | Calls the hook timer after so many seconds, up to 16 timers at once. The same name starts again. |
| `ev:spawn(group)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `group`: a text of 1 to 80 characters | Brings a spawn group of the event. |
| `ev:despawn(group)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `group`: a text of 1 to 80 characters | Takes a spawn group of the event away, without loot. |
| `ev:notice(key, ...)` | nothing (a request) | all | `key`: a text of 1 to 80 characters; then up to 4 whole numbers | Shows a text of the event to everybody in it. The numbers stand in the places {1}, {2} of the text. |
| `ev:notice_team(team, key, ...)` | nothing (a request) | all | `team`: a whole number from 1 to 2; `key`: a text of 1 to 80 characters; then up to 4 whole numbers | Shows a text of the event to one team. |
| `ev:win_team(team)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `team`: a whole number from 1 to 2 | Ends the run: the team won. The first result counts; what it pays stands in the tables. |
| `ev:win_player(who)` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | `who`: a player this hook was given | Ends the run: the player won. |
| `ev:draw()` | nothing (a request) | started, stage, timer, player_entered, player_left, unit_killed, decide | – | Ends the run: nobody was better. |
