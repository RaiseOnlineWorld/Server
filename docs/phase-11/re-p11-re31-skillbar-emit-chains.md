# RE-3.1 follow-up — skill-bar save/load emit chains (payload keys for the server build)

**Build:** 2026-12-23 / live client 3794. **Method:** offline BP kismet decode of
`SaveSkillProfil_C` / `SaveSkillLoadInfo_C` / `SaveSkillSaveSystem_C`. Supersedes the event-naming in
`re-p11-re31-skillbar-saveload-server-limit.md`.

## Service and event

All three ride the **clan socket** `SocketIOClient_Clan`, and the socket.io event is
**`character-shortcuts`** (namespace `/`). The strings `saveskillbar` / `loadskillbar` /
`skillbarremove` are **not** the event names — they are the **`self`** field (the client's
response-routing tag that the reply echoes so the client dispatches it to the right handler).

## Payloads (SIOJsonObject SetStringField chains)

### Save — `FuncSaveShorcutsEmit` (Save Current button)
Loops the `Infos` array (the skill-bar entries) and per bar emits:

| key | value |
|-----|-------|
| `action` | `ActionValue` (member; the save action) |
| `type` | `"save"` |
| `index` | `Conv_IntToString(Slot_Number)` — the profile slot **1#–4#** |
| `self` | `"saveskillbar"` (response tag) |
| `data` | `Infos` — the serialized skill-bar contents for that slot |

→ `SocketIOClient_Clan.Emit("character-shortcuts", {action, type:"save", index, self:"saveskillbar", data})`.

### Load — `Load` (Load button)
| key | value |
|-----|-------|
| `action` | `ActionValue` |
| `type` | `"load"` |
| `self` | `"loadskillbar"` (response tag) |

→ `Emit("character-shortcuts", {action, type:"load", self:"loadskillbar"})`. (No explicit slot in
the emit chain — load is driven by the selected row; the slot index is carried by the UI
selection / `ActionValue`, not a separate key here.)

### Delete — `Delete` (Delete button)
| key | value |
|-----|-------|
| `action` | `"skillbar"` |
| `type` | `"delete"` |
| `slot` | `Conv_IntToString(Slot_Number)` — the profile slot |
| `self` | `"skillbarremove"` (response tag) |

→ `Emit("character-shortcuts", {action:"skillbar", type:"delete", slot, self:"skillbarremove"})`.

## Reply shape

Replies come back on the clan socket and are routed by the echoed **`self`** tag
(`saveskillbar`/`loadskillbar`/`skillbarremove`); the load reply carries the saved bar `data` for the
chosen slot to repopulate the bar. (Exact reply field names weren't captured — no recording this
pass; the request keys above are authoritative from the BP. The 10-minute limit remains server-side
per the base RE-3.1 doc — no client timer.)

## For the server

Handle socket event **`character-shortcuts`** on the clan service; branch on `type`
(`save`/`load`/`delete`): save stores `data` at `index` (slot 1–4); delete removes `slot`; load
returns the slot's `data`. Echo `self` on the reply. Enforce the once-per-10-min limit here (client
has no timer).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
