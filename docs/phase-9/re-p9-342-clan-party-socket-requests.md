# P9-342 — client Socket.IO request payloads the catalog lacks (clan + party-seek) (2026-12-25)

RE of the client's socket emits via BP Kismet (cue4parse `kismet`, `Ingame_1701.usmap`), per-emit
`SetStringField`/`SetNumberField` chain = the request keys ([[socketio-trace-setfield-chain]]).
Each emit's keys are the field consts set in its own Owner function before the `Emit`. Values shown as
a literal when a string const, else the source (LocalVariable / InstanceVariable / SwitchValue).

## Clan fetches
| event | emitting function | request keys |
|---|---|---|
| `get-clan` | `ClanOverview_C.FuncOverviewClanEmit` | `id` (var), `hash` (var) — fetch one clan by id+hash |
| `get-clans` | `ClanRankings_C.FuncRankEmit` | `type` = **"ranking"** — the clan ranking list |
| `get-clans` | `ClanRequestList_C.ClanGetRequest` | `order` = **"rand"** — a randomised clan list |
| `get-clans` | `ClanRequestList_C.FuncGetClansEmit` | `search` (var) — clan name search |
| `get-clans` | `ClanSearchFitre_C.GetClanList` | `min_grade`, `min_level`, `min_point` (vars) — filtered clan search |
| `get-clan` | `Dungeon_C.FuncDungeonEmit` | `self` = **"dungeon"** — the clan-dungeon view |
| `get-requests` | `ClanRequestList_C.FuncReQuestSennderEmit` | `sender` = **"me"**, `self` = **"self"** — my sent join requests |

## Guild boss (Dungeon_C)
| event | emitting function | request keys |
|---|---|---|
| `guild-boss` | `Dungeon_C.FuncGuildOpenEmit` | `action` = **"open"** — open the guild-boss room |
| `guild-boss` | `Dungeon_C.FuncJoin` | `action` = **"join"** — join the guild-boss room |
| `guild-boss-control` | `Dungeon_C.FuncDungeonClan5v5` | (no string fields captured; emitted from the clan 5v5 dungeon flow — any payload is numeric/variable, not a `SetStringField`) |

## party-seek (SekkingParty_C — full action set)
| function | keys |
|---|---|
| `SekkingPartyEmit` | `action`="new", `zone_id`, `zone`, `jobs` (instance), `title`, `type`, `min_level`, `max_level`, `role`, `current` (switch) — create a seek-party listing |
| `FucSekList` | `action`="list" |
| `SekkingpartyLevel` | `min_level`, `max_level`, `action`="list" |
| `SekkingPartyList` | `search`, `action`="list" |
| `SekkingPartyPage` | `page`, `action`="list" |
| `SekkingPartyZone` | `zone` (switch), `action`="list" |
| `SekkingPartyDelete` | `action`="delete" |

So `party-seek` is one event with an `action` of `new` / `list` / `delete`; the P9-342 note
(`action: new, current, jobs, min_level, max_level`) is the `new` form, which carries the full filter
set above.

## Already documented elsewhere
`item-recovery` and `item-failed-pool {action:list}` — see `re-k319-item-recovery-reclamation.md`
(commits `3bdb99556` / `aa9f2656c`): `item-recovery` list (no action) / `{action:"buy", buy_id,
buy_index}`; `item-failed-pool {action:"list"}`.

## teleport-event (GateWidget_C / WBP_GlobalServer_C)
| event | emitting function | request keys |
|---|---|---|
| `teleport-event` | `GateWidget_C.ServerGetRequest` | `action` = **"servers"**, `self` = **"gate"** — list the servers (the `self` value names the source; the global-server menu sends `self`="globalmenu") |
| `teleport-event` | `WBP_GlobalServer_C.ServerGetRequest` | `action` = **"teleport"**, `port` (var) — teleport to the chosen server by port |
| `teleport-event` | `GateWidget_C.ServerGetRequest_LoginGlobal` | `action` = **"teleport"**, `port` (context) |

## s2c reply shapes (the client's reply-handler GetField reads, Ingame_1701 kismet)
From the ubergraph reply parsers (GetStringField/GetObjectField/GetArrayField keys):
- **get-clan** reply = a `clan` object: `{id, clan, name, nation, leader, leader_name, points, grade,
  min_point, min_level, max_member, total_member, total_bp, application_type, requirements}` +
  `members[]` of `{character_id, name, class, level, role, awakelevel, is_online}` (ClanOverview_C).
- **get-clans** (ClanRankings_C) reply = `results[]` of `{id, name, ranking, grade, min_level,
  total_member, max_member, total_bp}`.
- **get-clans / get-requests** (ClanRequestList_C) reply = `results[]` of `{id, name, clan_name, flag,
  status, result, grade, min_level, min_point, max_member, total_member, application_type, total_bp}`.
(These confirm/extend the P9-040 clan-object keys.)
- **guild-boss** reply (Dungeon_C.ExecuteUbergraph, `clan` event): `{clan, guild_status, guild_boss,
  currency, price, controltype}`.
- **teleport-event** reply (GateWidget_C / WBP_GlobalServer_C): `results[]` of `{ZoneName, ZonePort,
  ZonePort2, gold, type}` (the destination server list; GateWidget variant carries gold + ZonePort2,
  GlobalServer variant carries type). Request SET keys: `action, port, self`.
- **party-seek** reply (SekkingParty_C, `list` action): top-level `page_count` + `results[]` of
  `{character_id, character_name, class, level, awakelevel, nation, title, type, jobs, role, zone,
  zone_id, min_level, max_level, current, seek_open}`. Request SET keys: `action, current, jobs,
  max_level, min_level, page, role, search, title, type, zone, zone_id`.

## Status — P9-342 fully resolved
All the catalog-gap events now have their client request payloads: `get-clan` ({id,hash} / {self:dungeon}),
`get-clans` ({type:ranking}/{order:rand}/{search}/{min_grade,min_level,min_point}),
`get-requests`, `guild-boss` ({action:open/join}), `guild-boss-control`, `party-seek`
(new/list/delete + filters), `teleport-event` ({action:servers}/{action:teleport,port}), and
`item-recovery`/`item-failed-pool` (in re-k319). Emitters span `ClanOverview_C`, `ClanRankings_C`,
`ClanRequestList_C`, `ClanSearchFitre_C`, `Dungeon_C`, `SekkingParty_C`, `GateWidget_C`,
`WBP_GlobalServer_C`. The catalog (R-PROTO-4) can take these; the owning phase wires the replies.

**Method:** cue4parse kismet + `Ingame_1701.usmap`; reusable AST walker extracts each emit's
`Set*Field` keys + event const. No player data, no addresses, no keys.
