# RE-3.1 part 2 — skill-bar payload/reply shapes (for R-PROTO-1)

**Build:** 2026-12-23 / client 3794. **Method:** offline BP kismet of `SaveSkillProfil_C` /
`SaveSkillLoadInfo_C` / `SaveSkillSaveSystem_C`. Completes the base RE-3.1 + part-1 emit docs.

Service = clan socket `SocketIOClient_Clan`, event **`character-shortcuts`** (namespace `/`), reply
routed by the echoed `self` tag. (See re-p11-re31-skillbar-emit-chains.md.)

## 1. `action` (and `type`)

`action` = **`"skillbar"`** on all three (Delete sends the literal `"skillbar"`; save/load send the
`ActionValue` member, which holds the same `skillbar` feature tag). The **real discriminator is
`type`**: `"save"` / `"load"` / `"delete"`. So treat `action:"skillbar"` as the feature selector and
`type` as the operation.

## 2. `data` form — a JSON object-array of shortcuts (not an EncodeJson string)

`CreateShortCutObject` builds each shortcut as a JSON object with 3 **string** fields:

| key | value | from |
|-----|-------|------|
| `Colum` | `Conv_ByteToString(SKILLSHOTCUT.Colum)` | bar column (0–3 = row 1; ≥4 = row 2) |
| `slot` | `Conv_ByteToString(SKILLSHOTCUT.slot)` | slot within the bar |
| `SkillID` | `Conv_IntToString(SKILLSHOTCUT.SkillID)` | the skill id (0 = empty) |

`data` = `SetArrayField("data", [ {Colum,slot,SkillID}, … ])` — a **JSON array of these objects**,
one element per occupied shortcut. On **save** it is sent inline (one emit per bar). It is **not** an
EncodeJson string on the wire (the `EncodeJson` call in `SaveSkillProfil` ubergraph only stashes the
object locally into a UI string property, `ObjectValue`).

## 3. Which profile a load names — none; the reply lists all four

The **load** emit carries no `index`/`slot` (`ActionValue` does not carry the slot). The **reply**
returns **all profiles**: `results[]`, one entry per slot, and the window ("Load Skill Bar All",
labels `{1}#` → 1#–4#) renders all of them; the user applies the chosen one, which repopulates the
bar from that entry's `data`.

Load-reply handling (`ExecuteUbergraph_SaveSkillProfil` + `Init`): loop `results[]`, per entry read
`self`, `slot` (`GetNumberField "slot"`, used as `slot-1` 0-indexed), and `data`
(`GetObjectField "data"` → the shortcut array). `Init` walks `data`'s object array and per element
reads `slot`, `Colum`, `SkillID` (`GetStringField` → `Conv_StringToInt`) to rebuild each
`SKILLSHOTCUT` (Colum ≥4 selects the second bar row).

## 4. Reply keys

Replies on `character-shortcuts`, routed by echoed `self`
(`saveskillbar`/`loadskillbar`/`skillbarremove`). Observed reply keys:

- `type` (echoes save/load/delete), `success` (load handler branches on `type=="success"` vs
  `"Error"`), and for load **`results[]`** each `{ self, slot (number), data: [ {Colum,slot,SkillID} ] }`.
- Save/delete replies carry at least `type`/`success` + the echoed `self`; the load reply is the
  one that carries the `results[]` payload. (No explicit "too-soon"/rate-limit key seen client-side;
  the 10-min limit is server-enforced — the client shows the generic `Error` branch.)

## For the server (R-PROTO-1)

Event `character-shortcuts`, `{action:"skillbar", type, …}`:
- `type:"save"` → store `data` (array of `{Colum,slot,SkillID}`) at `index` (slot 1–4); reply
  `{type:"success", self:"saveskillbar"}`.
- `type:"load"` → reply `{type:"success", self:"loadskillbar", results:[ {slot, data:[…]} ×4 ]}`
  (all profiles).
- `type:"delete"` → remove `slot`; reply `{type:"success", self:"skillbarremove"}`.
- On failure reply `type:"Error"`. Enforce the once-per-10-min limit server-side.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
