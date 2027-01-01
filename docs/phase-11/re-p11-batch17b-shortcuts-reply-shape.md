# BATCH17-B — character-shortcuts: skill-bar load reply shape + stats preset keys (A3 confirmed, sweep corrected)

**Build:** 2026-12-23. **Method:** per-call argument parse of the BP bytecode (key = first string
arg of each Set/GetField; emit args; array iteration) — `saveskill.jsonl`
(SaveSkillProfil/SaveSkillLoadInfo) and `savestats.jsonl` (SaveLoadProfil/SaveLoadInfo/SaveLoadText).
No debugger.

## Q1 — skill-bar load reply (`results[]`): the client does NOT require 4 entries
The load-reply handler `ExecuteUbergraph_SaveSkillProfil` does:
`GetObjectArrayField("results")` → `Array_Length(results)` → loop `i = 0 .. length-1` →
`Array_Get(results, i)` → `GetNumberField("slot")`, `GetObjectField("data")`; the top level also has
`GetStringField("self")`.

So the reply is **`{ self, results: [ { slot:<number>, data:<object> }, … ] }`** and the client
**iterates `results` by its real length** — it does **not** assume four entries. Therefore:
- **A never-saved profile is simply OMITTED from `results`** (the server sends only the saved slots).
  It is **not** an empty-data array and **not** a null-data entry and **not** a missing-`slot`-key
  entry — it is just absent. The loader pre-builds its local slot array (SaveSkillLoadInfo uses
  Array_Clear + Array_Set up to its max, int const 30) and fills only the slots present in `results`
  (keyed by each entry's `slot`); unlisted slots stay default/empty.
- **Reply slot/profile key = `slot`** (a number) on each `results` entry.

If you prefer to always send four, an unsaved entry would need a valid (empty) `data` object so
`GetObjectField("data")` doesn't fault — but the client does not require it; omission is the natural
shape.

## Q2 — stats preset on `character-shortcuts` (A3 629f3ae50 confirmed; 2026-12-30 sweep wrong)
The stats preset uses the generic SaveLoadProfil widget; its emits:
- **Save** (`FuncShortcustDataEmit`): `action` = **`stats`** (literal; the same function also emits
  `skill`), `type="save"`, `index`, `self="save"`, **`SetArrayField("data", …)`** (array of
  `{str, sta, dex, cha, int}`).
- **Load** (`FuncShorcutsLoadsEmit`): `type` = **`loads`** (plural), `self` = caller-supplied.
- **Delete** (`Delete`): `type="delete"`, `self` = caller-supplied, `slot`.
- Reply (`ExecuteUbergraph_SaveLoadProfil`): `GetObjectField("data")`, `GetNumberField("slot")`,
  `GetStringField("self")`.

**Resolving the disagreement:**
- Allocation key is **`data`** (via `SetArrayField("data")`), **not `stats`**. The sweep confused the
  **`action` value** `"stats"` with the data key. → **A3 right.**
- Load type is **`loads`** (plural), **not `load`**. (`load` singular is the *skill-bar's*
  single-profile path, a different widget — see below.) → **A3 right.**
- **Reply slot key = `slot`** (number); the reply also carries `data` (object) and `self`.
- **self tags:** the stats widget hardcodes only **save → `self="save"`**; **load (`loads`) and delete
  pass `self` from a caller variable** — there is no fixed `loadstats`/`deletestats` literal, so the
  server simply echoes whatever `self` the client sent.

## Reference — skill-bar widget's own tags (distinct from the generic stats widget)
`saveskill.jsonl` (the skill-bar's own SaveSkill* widget): save `type="save"`, `self="saveskillbar"`;
single-profile **`Load` `type="load"`, `self="loadskillbar"`**; all-profiles `FuncShortcutsActionEmit`
`type="loads"`; `Delete` `action="skillbar"`, `type="delete"`. This is why "load" (singular) exists in
the data — it is the skill-bar's one-profile load, not the stats preset's `loads`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
