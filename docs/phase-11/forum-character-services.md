# Character services after the forum research (forum WP-3, 2026-12-29)

Source: `docs/research/guide/forum-2026-12-29.md` Part 3 (rows "Character services", "Heroism Scroll", "Bag expansion",
"Stats, stat and skill reset, presets", "Skill bar save system") and the user's choices K411 (12) to (15).

## Built

| Rule | Source | Code | Status |
|---|---|---|---|
| A faction change moves every living character of the account that stands on a map of the nation it leaves to Dorion, in the change's transaction: zone 7000, channel forgotten, the first town point of the new nation in Dorion's default level | K411 (12) (the user's choice over F 31136, which refuses the change until the characters are in Dorion) | `ro_game::character_service::{NATION_MAPS, NATION_CHANGE_EXIT}`, `plan::nation_map_exit`, `ro_db::ServiceChange::Nation`, `ro_db::NationMapExit` (Postgres and memory repositories) | rule: user; landing point: guessed |
| A player that asks from such a map is saved there too when its session ends, also when it logs out, loses its connection or changes zone before the 5 s (a zone change into such a map is saved in Dorion instead of its destination; review instance-1) | K411 (12) | `Instance::remove_player`, `character_service::leave_old_nation_map` | guessed |
| The server ends the session after a faction change: 5 s after the result the player leaves as a kick (World ends the login session, the client returns to the login screen); no `ClientWasKicked` text. A logout, a lost connection or a zone change before the 5 s ends the login session too; a newer login that replaced the stay keeps its own (review instance-1) | K411 (13), F 31136 (official guide, 2026-11-18) | `NATION_CHANGE_SESSION_END`, `Instance::end_sessions_after_nation_change`, `Instance::remove_player` | rule: official; wait: guessed |
| A gender change gives the default look: the first position of the race's skin colour, eye and hair lists, no head tattoo (255), every morph slider 0, mask scalar 16, fade distance 1; the colours stay | K411 (14), F 31017 (2026-10-15), F 17293 (2023-03-25) | `ro_content::creation::default_appearance`, `Instance::reset_appearance` | rule: official; the field set: guessed (RE-3.3) |

| The H menu's Save/Load window: the clan socket's `character-shortcuts` (`action` `skillbar`): save stores `data` as profile `index` 1–4, load answers every saved profile (`results`), delete removes profile `slot`; answers `type` `success` / `Error` with the request's `self`. A load (the step that applies a profile: the window applies one of the listed profiles) is refused within 10 minutes of the last; a refused load keeps the wait | F 20690 (official guide, 2024-09-18); RE-3.1 and its follow-ups c64ae57ca, f3c3dbe73 (phase-4-item); K411 (15) | catalog `clan.c2s.character_shortcuts` and four s2c `character_shortcuts_*`; `ro_social::skill_bar`, `ro_server::skill_bar_desk`, `ro_db::skillbar_profile`, `ro_game::progression::skill_bar_profile::LoadGate`; table `game.character_skillbar_profile` (game 1010, **pending approval**) | keys verified; an entry per saved profile only, the per-entry `self`, the save and delete answers' keys, a save replacing the whole profile: guessed |

The maps of a nation are its kingdom and its castle: Karus Lunaskar Kingdom 2000 and Haddar Lighlands 3000, El Morad
Protean Kingdom 1000 and Hagard Castle 4000. The forum research reads F 31136 as "Lunaskar Kingdom, Hagard / Protean
Kingdom, Haddar"; the gate table (every gate to Haddar is Karus's, to Hagard El Morad's,
`docs/tools/level-data-17.0.0.md`) is followed.

The guessed values are registered in `docs/phase-3/guessed-values.md` (section "Character services", rows "P11 forum
WP-3.1" and "WP-3.2").

## Not built

- **The stat presets on the same event** (`action` `stats`): **built in BATCH17 (2026-12-30)** after K415 (3) approved
  `game.character_stat_preset` (game 1011) and RE af8fe7df3 settled the keys (RE A3 629f3ae50 was right, the sweep
  9210edc7e confused the action value `stats` with the data key): save `{type: save, index, self: save, data: [{str,
  sta, dex, cha, int}]}` as texts, load `type` `loads`, delete `slot`; load and delete echo the caller's `self`; the
  load answer lists `results[]` of `{self, slot, data: {...}}`, one entry per saved preset. Served by
  `ro_social::stat_preset` and `ro_server::stat_preset_desk`. The values are stored as sent; the ordinary stat commit
  judges a preset when the player applies it (`getStatRedistributionCost`). Our `AllStatPointPreset` path stays the
  UE RPC's (`progression/points.rs`); the window does not call it.
- **The Crafted Bag refusing items that do not stack** (F 17093, guide of 2023; RE-3.5 finds no client gate): not
  built. The official `ServerBagProcess_Impl` (`0x1457B52A0`, `docs/phase-4/re-bags.md` lines 61, 100, 130) marks
  only tab 2 (the Material Bag) stackable-only; tab 3 (the Crafted Bag) takes any item. RE-3.5 points to exactly this
  server move handler, which our port follows, so the rule stays as the official code has it until the user decides
  otherwise.
- **Carry weight 55 per STR** (F 18395 / F 18357, guides of 2023): ours is 50 per STR plus the level, read from the
  binary (`0x1457C177D`); the binary stays until RE-3.4. **BATCH17 (2026-12-30), RE-3.4 (438545761) read 7700 at
  STR 60 and level 80 and proposes 55 x (STR + level):** not built. The same 7700 is 50 x 140 raised by a premium's
  10 % (`MaxWeightBonusPercent` 10 in premium types 3, 4, 200 and 201 of build 2026-12-23), which our recalc already
  applies; and every official capture of a maximum weight is a multiple of 50 and none of 55 (`class_start.md`:
  3550, 4250, 3050, 6150, 15050, 19350, 17000; the level-57 and level-82 ones with all inputs sent by the server).
  The binary's 50 stays; a second live read should name the character's premium.
- **20 slots per bag** (F 17093, F 17294, guides of 2023): ours is 25, read from `ServerBagProcess_Impl` and the client
  widget; the binary stays.
- The Heroism Scroll (F 17064), the stat and skill reset (F 16486, F 16706), the stat presets (F 19181, F 31153), the
  gender, name and faction prices and the other faction change conditions match our server: nothing to change.
