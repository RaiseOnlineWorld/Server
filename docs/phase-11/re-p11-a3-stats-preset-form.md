# A3 — stats preset on `character-shortcuts` (action:"stats"): payload and reply

**Build:** 2026-12-23. **Method:** offline BP kismet of `SaveLoadProfil_C` / `SaveLoadInfo_C`. No
client. Completes P11-019.

The stat-point preset shares the skill-bar transport: clan socket `SocketIOClient_Clan`, event
**`character-shortcuts`**. The emit function `FuncShortcustDataEmit` handles both skills and stats via
`ActionValue` (`"stats"` or `"skill"`).

## Save — `{action:"stats", type:"save", index:<slot>, self:"save", data:[…]}`

The `data` array element for a stats preset is the 5-stat allocation, each a **string** field:

| key | stat |
|-----|------|
| `str` | Strength |
| `sta` | Stamina |
| `dex` | Dexterity |
| `cha` | Charisma |
| `int` | Intelligence |

So `data = [ { str, sta, dex, cha, int } ]` (the saved point allocation for that slot `index` 1–4).

## Load — `{action:"stats", type:"loads", self:…}`

`FuncShorcutsLoadsEmit`: `action` = `"stats"`, **`type:"loads"`** (note the plural — skills use
`"load"`, stats use `"loads"`), `self` for routing. No slot in the emit — the reply returns all
presets (same pattern as skills).

## Reply

The load reply's `results[]` carry per slot `{ str, sta, dex, cha, int }` (read via `GetStringField`
for each), rendered in the window as slots `{1}#`–`4#` with the five stat values (labels Strength/…).
Empty slots show "- Empty -".

## Answer

Stats preset = `character-shortcuts`, `action:"stats"`: **save** `{type:"save", index:<slot1-4>,
self:"save", data:[{str,sta,dex,cha,int}]}`; **load** `{type:"loads", self}` (returns all slots);
reply `results[]` each `{str,sta,dex,cha,int}` + slot. Same event/transport as the skill bar
(RE-3.1), with stat fields instead of the `{Colum,slot,SkillID}` shortcut objects.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
