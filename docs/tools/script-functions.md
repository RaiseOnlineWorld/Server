# Script functions

Generated from `crates/ro-script/src/api`: `cargo run -p ro-script --example script_api_files`. Do not edit. How scripts work: `scripts.md`.

| Function | Gives back | Hooks | Arguments | What it does |
|---|---|---|---|---|
| `ctx:level()` | a number | all | – | The player's level. |
| `ctx:class()` | a number | all | – | The player's class, a value of Class. |
| `ctx:nation()` | a number | all | – | The player's nation, a value of Nation. |
| `ctx:has_item(id, count?)` | true or false | all | `id`: a whole number from 1 to 2147483647; `count`: a whole number from 1 to 1000000, 1 when left out | Whether the inventory holds at least that many of the item. |
| `ctx:quest_state(key)` | "none", "accepted", "completed" | all | `key`: a text of 1 to 200 characters | The state of a quest. |
| `ctx:progress(task)` | a number | all | `task`: a whole number from 0 to 99 | The counter of a kill task of this quest; the first task is 0. |
| `ctx:give_item(id, count?)` | nothing (a request) | accepted, turned_in | `id`: a whole number from 1 to 2147483647; `count`: a whole number from 1 to 9999, 1 when left out | Gives an item with the accept (only if the player holds none) or the turn-in. If it does not fit, neither happens. |
| `ctx:take_item(id, count?)` | nothing (a request) | accepted, turned_in | `id`: a whole number from 1 to 2147483647; `count`: a whole number from 1 to 9999, 1 when left out | Takes an item with the accept or the turn-in. If the player holds fewer, neither happens. |
| `ctx:add_progress(task, n)` | nothing (a request) | accepted, killed | `task`: a whole number from 0 to 99; `n`: a whole number from 1 to 10000 | Raises the counter of a kill task of this quest, up to its target. |
| `ctx:waive_task(task)` | nothing (a request) | can_turn_in | `task`: a whole number from 0 to 99 | Counts a task of this quest as done for this turn-in; its item is not taken. |
| `ctx:say(text)` | nothing (a request) | accepted, killed, turned_in | `text`: a text of 1 to 200 characters | Sends the player a system message. |
| `ctx:refuse(text)` | nothing (a request) | can_accept, can_turn_in | `text`: a text of 1 to 200 characters | Refuses the accept or the turn-in and tells the player why; the first call counts. |
