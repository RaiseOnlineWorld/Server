# The skill matrix tool

`tools/ro-skill-matrix` writes the [skill matrix](../protocol/skill-matrix.md) (K224): one row per skill of `content.magic`, with its users, what the server does with it, its state, and its text compared with the engine.

## Where the answers come from

| Column | Source |
|---|---|
| what the server does | `ro_game::audit`: it calls the functions a cast uses and holds no list of its own. Building an effect there changes the matrix |
| users | the imported content: skill tree, skill quests, items and how they are had, sets, events, `npc_stat`, `npc_agree_mode`, spawn points |
| tested | the coverage markers of the registered tests: `// covers-skill: <kind> [<kind> …]` directly above the test, by the rules of the protocol matrix (`tools/ro-codegen/src/matrix.rs`) |
| source, phase, proposal, questions of a kind | `data/skill-matrix/kinds.toml`, by hand |
| check, fixed, verified, played | `data/skill-matrix/reviews/<package>.toml`, by hand |
| the monsters seen to use a skill | `data/skill-matrix/observed-users.toml`, by hand |

What no pure function can tell (does a slow change a monster's step, does a passive change the defence) is bound to a running instance by the tests `ro-game::audit`: they fail when the engine and the audit part.

## When an effect is built

| What is built | What to do in `crates/ro-game/src/audit` |
|---|---|
| an amount in `AppliedAmounts` | the pattern in `buffs.rs` (`single_amounts`) does not compile until it is named; `reaches` must know its reader if the recalc or the damage fields do not show it |
| a change of `VitalChange` (type 3), a column of a weapon hit (type 1) | the `match` in `rows.rs` (`vital_parts`), the pattern in `rows.rs` (`melee_part`) |
| a buff that writes no amount (a gate, a share, a chance) | name it in `buffs.rs` (`acts_elsewhere`); a test fails until then |
| a trigger, a set proc, a monster's turn | `trigger::executes`, `regen::casts_skill`, `audit::monster_skills` |

Then put `// covers-skill: <kind>` above the test that proves it, add a `[[fixed]]` entry for the skills a check had found open, and write the pages anew.

## Write it anew

After a change of an effect, a kind, a review or the import (needs `RO_TEST_DB_URL` and the build snapshot):

```powershell
$env:RO_SKILL_MATRIX = 'write'; cargo nextest run -p ro-skill-matrix --test matrix
```

The same test without the variable is the check of the CI (scope `heavy`): it fails while a committed page differs. All problems of the hand-written files are listed at once: a kind without an entry, an entry without a kind, an unknown skill, a marker above no test.

## Check, repair and tick off a skill

In `data/skill-matrix/reviews/<package>.toml`, the package being the page the skill stands on:

```toml
# What a check of text, rows and code found. finding: correct, correct-on-branch, cannot-judge,
# text-against-data, missing, wrong. All but `correct` say what.
[[check]]
ids = [30159965]
finding = "wrong"
what = "works on bosses"
where = "magic/type3.rs"
client = "17.0.0"
date = "2026-12-23"
by = "Task 38b"

# A missing or wrong part is repaired. The skill is then to be checked again.
[[fixed]]
ids = [30159965]
date = "2026-12-23"
evidence = "commit and test"

# Compared with the official source as well: a recording, the client's files or a test of that client.
[[verified]]
ids = [30159979]
client = "17.0.0"
date = "2026-12-23"
by = "controller"
evidence = "recording and frames"

[[played]]
ids = [30159979]
date = "2026-12-21"
record = "Phase 4 plan, Task 19"
```

- The state comes from the engine. A check never raises it. An open `missing` or `wrong`, or a text that differs, keeps a skill from `verified`.
- `verified` is accepted only for a skill that is `tested`. `by` is a role, never a person's name.
- `played` never changes the state.
- Where a person checked the text, that finding counts before the automatic comparison.

## A new client version (K254)

`client` in `kinds.toml` is the version that counts today. Raise it with every patch and write the pages anew: every check and every `verified` of another version then shows as `to check again`, and `verified` falls back to `tested`. Do not change the version of an old entry; add a new one. The skill tables stand in the memory of a running client only, so a new version needs its memory dump first.
