# Event scripts

Events run in Rust modules over the data; Luau adds what the data cannot say (K226 (2)). Task: Phase 7, Task 6. The functions: `event-script-functions.md`. The quests: `scripts.md`.

## Where they are

`scripts/lua/events/<code>.luau`, one file per event. `<code>` is `content.event_definition.code`. **Every event of the content is registered exactly once**, also one that is switched off or whose module is not built; a missing, unknown or doubled code stops the server's boot and the reload. An operator who adds an event adds its line.

The admin command `event_reload` reads the folder again while the server runs. A broken file changes nothing. Running events go on with the new scripts and keep scores, timers and numbers.

## A plain event

```lua
event.simple("crystal_fortress_war")
```

Its module runs it from the tables; no Lua ever runs for it.

## An event with hooks

An example, not an event of the server:

```lua
event.define("harvest_night", {
    texts = {
        wave = { en = "Wave {1} of {2}!", tr = "{2} dalgadan {1}. dalga!" },
    },

    started = function(ev)
        ev:timer("next", 60)
    end,

    timer = function(ev, name)
        local wave = ev:get("wave") + 1
        ev:set("wave", wave)
        ev:spawn("wave_" .. wave)
        ev:notice("wave", wave, 5)
        if wave < 5 then
            ev:timer("next", 60)
        end
    end,

    unit_killed = function(ev, unit, who)
        if unit:is_boss() then
            ev:win_team(1)
        end
    end,
})
```

| Hook | When |
|---|---|
| `started(ev)` | the fight begins, or an event of a zone came to a channel |
| `stage(ev, number)` | a stage began |
| `timer(ev, name)` | a timer of `ev:timer` is up |
| `player_entered(ev, who)`, `player_left(ev, who)` | after the fact |
| `unit_killed(ev, unit, who)` | once for each death; `who` is nil when no player did it |
| `decide(ev)` | the time is up or the score is reached: who won. Without an answer the data decides |
| `ended(ev, result)` | the end is written and paid; `"team_1"`, `"team_2"`, `"player"`, `"draw"` or `"nobody"`. Only notices |

`who`: `team()`, `class()`, `level()`, `nation()`. `unit`: `id()`, `is_boss()`, `group()`. Neither has a name or an account.

## Rules

- **A script pays nothing.** It can say who won; what that pays stands in the reward tables.
- **Requests** (`set`, `spawn`, `notice`, `win_team` …) are carried out after the hook, in order, and checked again. The first result counts; after it only notices go out.
- **An error** drops everything that call asked for. The event goes on; a failed `decide` leaves the result to the data. The log names file and line.
- **Nothing survives a call** but the numbers of `ev:set`: up to 32 for a run. An event of a zone has them again after a restart of the server; one of the whole server and a room do not.
- **In every channel** where an event runs, its script runs for itself.
- **Texts** stand in `texts`, `en` always. The client does not tell the server its language yet, so today everybody reads the English one.
- Limits: those of the quests, but 32 requests in one hook.
