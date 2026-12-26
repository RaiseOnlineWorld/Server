# Quest scripts

Quests run through Luau over the data (K16, K214). A **plain** quest is one call: the server does everything from `content.quest*`. A **detailed** quest adds hooks to that. Task: Phase 5, Task 12.

## Where they are

| Path | Content |
|---|---|
| `scripts/lua/quests/<zone>/<group>.luau` | plain quests, written by the generator; the comment above each call says title, level, nation, giver, what is asked, conditions and reward |
| `scripts/lua/quests-2026-12-17/` | the same for client 17.0.0 (853 quests), used when the server moves to that build. `quest_scripts_dir` names the folder in use; a folder fits only its own build |
| `scripts/lua/quests/special/<name>.luau` | detailed quests, written by hand. Empty today: all 727 quests are plain |
| `tools/quest-scripts/generate.py` | writes the plain registrations |
| `tools/quest-scripts/check.py` | checks all scripts against the data |
| `tools/quest-scripts/compare.py` | compares the quests of two builds: CSV and tables; with `--levels` also where NPCs, monsters, slots and areas stand ([quests-17-diff.md](../phase-5/quests-17-diff.md)) |
| `tools/quest-scripts/coverage.py` | whether each quest of build 2026-12-17 can be played on our server: zone, state and script of each quest, and the drop slots of the items only monsters give ([quest-coverage-17.md](../phase-5/quest-coverage-17.md)); the heavy test `ro-server::all_quests_17` checks the table |
| `tools/quest-scripts/official.py` | checks an export against the quests recorded on the official server (`official.json`) |

The comment is for people. **The data decides**: to change a count, a level or a reward, change the data, not the script.

**Every quest is registered exactly once.** A missing, unknown or doubled key stops the server's boot and the reload.

The key is the asset path without `/Game/MMO/Quests/` and without the repeated name: `Haddar/85Quest/Kesme/SweepingUndeads`.

**Limits.** The host's steps, times, memory and actions per call are the section `[quest_script_limits]` of the server's settings (P9-294; ours, `guessed`). Limits that do not fit together (a tick that cannot hold the steps of the two hooks of one accept or turn-in, which the instance reserves before the first, P9-363; a call with more than half of a VM's memory; a zero) stop the boot.

## A plain quest

```lua
-- Sweeping Undeads; level 75-76; kill 20x Undead King, ...
quest.simple("Haddar/85Quest/Kesme/SweepingUndeads")
```

The line really runs: at every accept and every turn-in the server runs the quest's file, and `quest.simple` hands the quest over to the data-driven Rust function. Kills are counted without Lua. So the call stands at the top of the file and depends on nothing.

## A detailed quest

An example, not a quest of the server: it wants another quest first, gives a second scroll with the accept, and says a word at the end.

```lua
-- scripts/lua/quests/special/sweeping_undeads.luau
local SCROLL = 910352000 -- Monster Tracker Scroll
local BEFORE = "Haddar/Kesme/DefeatUndeadKings"

quest.define("Haddar/85Quest/Kesme/SweepingUndeads", {
    needs = { items = { 910352000 }, quests = { "Haddar/Kesme/DefeatUndeadKings" } },

    can_accept = function(ctx)
        if ctx:quest_state(BEFORE) ~= "completed" then
            ctx:refuse("Defeat the Undead Kings first.")
        end
    end,

    accepted = function(ctx)
        if not ctx:has_item(SCROLL) then
            ctx:give_item(SCROLL, 1)
        end
    end,

    turned_in = function(ctx)
        ctx:say("The graves are quiet again.")
    end,
})
```

- The data still counts the kills and gives the reward. The hooks only add to it.
- Hooks: `can_accept`, `accepted`, `killed`, `can_turn_in`, `turned_in`.
- **The functions of `ctx` are listed in [script-functions.md](script-functions.md)**, with their arguments and the hooks that may call them. The server makes that page from its own table. The first task is 0. At most 8 requests in one call.
- `can_turn_in` runs before the tasks are checked: `ctx:waive_task(task)` counts a task as done for this turn-in, and nothing is taken for it.
- An item or quest that the quest's own data does not name must stand in `needs`.
- `give_item` and `take_item` belong to the same transaction as the accept or the turn-in. If the bag is full, or the player holds too few, neither happens.
- An item given at the accept is given only when the player holds none, and it is bound. So abandoning and accepting again earns nothing.
- Nothing is remembered between two calls. Globals cannot be written.

## Changing a quest, step by step

1. Write `scripts/lua/quests/special/<name>.luau` with `quest.define`.
2. Run the generator: it takes the plain line out of the zone file, because the quest is now registered by your file.
3. Run the check. It must say `clean`.
4. On a running server use the admin command `reloadlua` (below).

```text
python tools/quest-scripts/generate.py [--snapshot data/builds/<build>] [--dry-run]
python tools/quest-scripts/check.py    [--snapshot data/builds/<build>]
```

Both need Python 3.10 or later and the snapshot folder, which is not in git. In a worktree, name it with `--snapshot`.

**The generator never overwrites a file somebody changed.** Each generated file carries a check sum of its text; when it no longer fits, the file is yours. Then you also remove the plain line yourself. A new quest of that group goes to `<group>_added.luau`. To hand a file back to the generator, delete it and run the generator.

## Loading the scripts again while the server runs

`POST /cmd/reloadlua` on the admin API, without arguments. It reads and checks the whole folder (`quest_scripts_dir` of the configuration, `scripts/lua/quests`) and then puts it in use.

- **All or nothing.** One broken file, one quest without a line or with two, and nothing changes. The answer begins with `nothing was changed:` and names the file and the line, or the quests.
- The answer to a good reload has the number of files and quests and a `version`: 1 for the scripts of the boot, one more with each reload.
- Every instance takes the new scripts over at the start of one of its next ticks, a few hundredths of a second later. An instance that starts meanwhile ends with the new ones too.
- A player's accept that waits for script time in that moment is checked again from the start, with the new scripts. An accept or turn-in that a script has already answered keeps that answer.
- Two GMs may call it at once: the calls run one after the other, and each reads the files anew.
- Only the scripts are read. New quest data still needs an import and a restart.

## A new build

Import the snapshot, run the generator with `--snapshot`, then the check. New quests get their plain line; quests that are gone leave the generated files and are named if a hand-written file still has them.

**While the server still runs the older build**, the new scripts go to a folder of their own with `--scripts scripts/lua/quests-<build>`; copy hand-written scripts there first. When only the packages of the new build are read, two options help:

- `--quests FILE`: an export of the quest packages that is in no snapshot yet;
- `--base DIR`: the older snapshot, for tables the new one lacks (NPC registrations, item names).

Then the generated files say that NPC and on/off are those of the older build, and a new quest says that its registration is not read. Run the generator again when it is.

## What the check does not do

It is not a Luau compiler. It finds keys, item ids, unknown `ctx` functions and hooks, and open brackets. The test of the CI scope `quick` (Task 12) compiles every file with the server's own compiler.
