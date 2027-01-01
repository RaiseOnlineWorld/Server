# RE-3.1 — Skill-bar Save/Load record, and the 10-minute limit is server-side

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet of the SaveLoad/SaveSkill
widgets (cue4parse-export, usmap Ingame_1701). No client.

## Question (WP-3.3; user is waiting on this)

What is the record behind the H-menu Save/Load skill-bar window (entries 1#–4#), and is its
10-minute limit (F 20690) enforced client- or server-side?

## Finding

The skill-bar save/load window is the `SaveSkillProfil_C` / `SaveSkillLoadInfo_C` /
`SaveSkillSaveSystem_C` widget set (`MMO/Blueprints/UserInterface/KarakterDialogMenu/SaveLoad/`).
Its three buttons (`SaveCurrentstatusButton`, `LoadButton`, `DeleteButton`) drive **socket.io
emit events**:

| action | emit event |
|--------|-----------|
| save current skill bar | **`saveskillbar`** |
| load a saved profile | **`loadskillbar`** |
| delete a profile | **`skillbarremove`** |

(also the generic `skillbar` / `save` / `load` / `loads` keys in the same payloads.) So the skill-bar
**profiles (slots 1#–4#) are stored server-side** and fetched/applied through these events — this is
a server-backed record, not a local save.

### The 10-minute limit is NOT in the client

Scanning the entire skill-save BP (and the shared KarakterMenusu ubergraph it pulls in):

- **No time calls** — no `KismetMathLibrary:UtcNow`, no `VictoryBPFunctionLibrary:GetUnixTimeStamp`,
  no `Greater/Less` time comparison in any Skill/Profile save/load function.
- **No cooldown text/constants** — no "minute"/"dakika"/"wait"/"600"/"cooldown"/"too soon" string
  anywhere in the dump; no client-side timer or gate on the Save/Load buttons.

So the client does **not** enforce a 10-minute limit — it simply emits `saveskillbar` /
`loadskillbar` and applies the reply. (Contrast: the Lucky Draw join window *does* carry a
client-side `UtcNow`/`CanJoinRequestTime` timer — see E8/JoinableControl — so the absence here is
meaningful, not a dump gap.)

## Answer

- **Record:** server-backed skill-bar profiles via socket.io — `saveskillbar` (save current),
  `loadskillbar` (load slot 1#–4#), `skillbarremove` (delete). Widgets `SaveSkillProfil_C` /
  `SaveSkillLoadInfo_C` / `SaveSkillSaveSystem_C`.
- **10-minute limit: server-side.** The client has no time/cooldown logic on save/load, so the
  once-per-10-minutes limit (F 20690) is enforced by the **server** rejecting a too-frequent
  `loadskillbar`. → WP-3.3 should enforce it server-side (the RE-3.1(a) condition "only if the server
  checks it" is satisfied: the client does not).

**Open:** the exact `saveskillbar`/`loadskillbar` payload fields (slot index, the serialized bar) —
decodable from a capture or by decoding the emit's SetField chain in the ubergraph; not needed to
answer where the limit lives.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
