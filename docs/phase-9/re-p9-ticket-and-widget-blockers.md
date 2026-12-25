# Phase-9 — ticket window (P8-17d) + the widget-blocked leftovers (2026-12-24)

Kismet over the ticket/skill widgets (`cue4parse-export kismet "Ticket|SkillTree|SkillPoint|SkillWindow|
SkillBook"`, build-17). Closes P8-17d; records why P9-007-gates / P9-019 / P9-106 stay widget-blocked.

## P8-17d — ticket badge + ticket window URL
Two ticket surfaces in the client:
- **`WebTicketSystem`** = the CEF web-ticket page (a very large shared HUD blueprint that hosts the web
  ticket view among many other panels).
- **`TicketSystemGame`** = the in-game socket ticket system (the clan/socket ticket flow), with
  `TicketGenerateResultInfo`, `TicketDetail`, `TicketRefreshInfo`, `TicketInitMessages`.

**The ticket URL is built at runtime, not a plaintext literal:** the kismet carries `sessionKey` and
`userID`/`UserID` string keys (no `https://…` literal in the ticket widgets), i.e. the web ticket page is
opened with **`?sessionKey=<...>&user_id=<...>`** query params (a session-authenticated URL). This
reconciles the earlier `GetURLToBrowserByType` finding: that switch is the **event-page/shop launcher**
(plaintext forum/shop URLs), a **separate** surface from the **ticket** URL, which `WebTicketSystem` assembles
with the session key + user id at open time. ⇒ P8-17d URL: runtime `base + ?sessionKey=&user_id=` (session
auth), opened by `WebTicketSystem`; the exact base is the server/CEF host (not a client literal).

**Badge:** the support-ticket count rides the ticket `Count` fields in these widgets; `Client_UpdateClientTicketCount`
is the lucky-draw ticket count (Phase-4 native-body RE), so the *support*-ticket badge is driven by the
`TicketSystemGame` refresh (`TicketRefreshInfo`/`TicketInitMessages`), not the lucky-draw RPC. ⇒ the two
"ticket" counts are distinct: lucky-draw (`Client_UpdateClientTicketCount`) vs support (`TicketSystemGame`).

## Widget-blocked leftovers (read-solvable, but the widget was not locatable by name)
These are BLOCKED on finding the specific WBP by its real package name (the names tried did not match):
- **P9-007 gates/reset** — the skill-window WBP (the `+`-button gates, reset callback codes). The regex
  `SkillTree|SkillPoint|SkillWindow|SkillBook` matched no widget package; the skill window has another name
  (the reset buttons live on `btnResetStatPoints`/`btnResetSkillPoints` → `ResetStatPointsCallback`, on an
  as-yet-unnamed WBP). Settle: locate the skill-window WBP (e.g. via the `btnResetSkillPoints` owner) and
  kismet it. (The skill-point *wire* — AllSkillPointChangeClinet/SkillPointChangeClinet/SendSkillPoint — is
  already DONE in live batch 3.)
- **P9-019 GM rounding** + **P9-106 iRewardType category map** — the **GM panel** WBP. No widget named
  `GameMaster`/`GmPanel` exists; the GM panel (Alt+J) has another package name. Settle: find the GM-panel WBP
  (the widget that calls `Server_GmGiveRewardEx` / the GM form pages) and kismet it, or a GM session on our
  server. (GmGiveRewardEx *shape* is DONE in live batch 3.)

These three are the only read-solvable rows whose widget I could not locate; every other RE-REMAINING row is
DONE, CITED, BLOCKED-with-a-capture/GM/decompile step, or CAPTURE (see re-p9-answered-map.md).

---
Rows ticked: P8-17d (ticket URL = runtime sessionKey/userID; two ticket surfaces; badge distinction).
P9-007-gates / P9-019 / P9-106 recorded as widget-blocked with the exact settle (locate + kismet the WBP).
Evidence: kismet of WebTicketSystem/TicketSystemGame (build-17). Game data only; no player/character data,
no network addresses, no keys.
