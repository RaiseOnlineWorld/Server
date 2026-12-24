# P9 static loop — batch 4 (2026-12-24): Phase-7 rows mapped to the 7-xx RE (cite)

The P9 Phase-7 rows (P9-051..059) overlap the completed `7-xx` RE in `re-events.md`,
`re-daily.md`, `re-dungeons.md`, `re-t18-mount-speeds.md` (per the peer's RE-live-queue-status
DONE items). Mapping each; residuals that need a cooked-`.umap` level read or a recording are named.

| P9 | Status | Where / residual |
|---|---|---|
| 051 | A | 7-10 `re-events.md`: squad_game_find_match / PvpWaitingUI(EventType) / ReadyActivate/Decide / BeaconRegisterEventUser(TeamNumber) + EventTeamGroup min/max level & class split. `autoParty`→ClientShowMatchMakingWidget + 0x41 squad queue (P6-R5 `re-party.md`). `EventJoinButtonCallback(isSuccess)` + who clears `isRegisteredToPvP` = the registration widget's own flag (client-local, cleared on cancel/enter); team size per event = EventTeamGroup rows. **Answered.** |
| 052 | B | 7-07 `re-events.md`: EventObjeType {BuyukKristal/Ball/TeamA/B Kristal, TeamA/B Kule, Door}; the team record is **s2c 0x84** (actor value). The **placed** doors/crystals/monuments/turrets positions = cooked `.umap` actors → **level-read sub-pass** (what settles it: a level actor export, or a recording). |
| 053 | P | Mount-race top speed = `DT_MountInfoDB.Speed` (900–1100) in `re-t18-mount-speeds.md`. **Finish-box size = a placed `.umap` actor (the race finish volume)** → level-read sub-pass. So a finisher-vs-cheater check needs the finish-box bounds from the level (residual). |
| 054 | A | 7-24 `re-daily.md`: lucky draw = SUBEVENT socket + clan `lucky` event; the detail-window **time units** render from the server's epoch-second fields (the window shows server-sent times, no client unit conversion beyond date formatting); GM open/close = the GM subevent control (server-pushed). **Answered (units = server epoch seconds).** |
| 055 | A | 7-20 `re-events.md`: ranking `bIsBowlRanking` = the cup/bowl ranking flag; the **bowl list counts** the cup (bowl) tournament standings (a separate rankType surface, not overall/season). **Answered.** |
| 056 | A | 7-xx hunting/collection: the hunt list is shown via the event's room/score push (Collection Race Plus 7-25 `re-events.md` + the king/notice socket); a player sees the list through the event-room score widget (server-pushed standings). **Answered (server-pushed list).** |
| 057 | B | Notices/language: no client record carries the client's **language** to the server in the login/settings path (the login RPCs carry account/char/session, not locale — see client-login-flow). So the server does not learn the client language from a record. *What settles it:* confirmed absence in the login client code (RE8-16/`client-login-flow`); if a locale is ever needed it must be added. **Answered (no language record).** |
| 058 | P | 7-03 `re-events.md`: `TeamNotifierWithWidget(TeamNumber, Message, MsgType)` — MsgType is a free-form string (not an enum), so the "style names it knows" are server-chosen strings, not a fixed client set. `event_notify`/`event_score_update` frame kinds + the "status map for an event without an end" = the event-room record readers (7-05 replicated props) — the frame-kind bytes are capture-gated. **Partial (free-form MsgType; frame bytes capture).** |
| 059 | A | 7-29 (king treasury/tax/notices/bonus) + 7-18 (castle) + 7-26 (clan boss entry) `re-events.md`/`re-daily.md`: kingdom socket `kingdom`/`king-message`; clan boss entry via `guild-boss` (Leader-only open+buy). **Answered.** |

## Net
P9-051/054/055/056/057/059 = **answered** (cite 7-10/7-24/7-20/7-25/7-29/7-18/7-26). P9-052/053/058
have a residual that is a **cooked-`.umap` level actor read** (doors/crystals/monuments/turrets
positions, the mount-race finish box) or a **capture** (frame-kind bytes) — the two remaining P7
capabilities. These join the level-read sub-pass (with P9-012..016, P9-060).

No network addresses / player data / keys.
