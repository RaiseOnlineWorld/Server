# P9 static loop — batch 10 (2026-12-24): Kaleb level (P9-014) + support tickets (P8-T1)

## P9-014 — Kaleb's Dungeon placed actors  [actors resolved; Crystal/waves server-spawned]
Exported `L_KalebDungeon.umap` (39 MB). Gameplay actors:
```
dungeonSpawner_C        x36   monster-wave spawners
ObjetRandomPoint_C      x44   random object/puzzle spawn points
NPC_C                   x12
CinematicTrigger_C      x10   cutscene triggers
EvennRoomActorSpawner_C  x1   the event-room actor spawner (spawns the room's gameplay actors at runtime)
EgyptionEventSpawner_C   x1   themed event spawner
KalebDoor_C              x1 + TekliDoor_C x2   the dungeon doors (incl. the defence-timer door)
GroupDungeon_DynamicTownLocation_C x9, LocationPoint_C x9, SafeTownPoint_C x5, PlayerTown_C x2  (teleport/spawn anchors)
TriggerVolume x2 + TriggerBox x1
```
**Key: there is NO placed "Crystal of Balance" actor** in the level. So the Crystal of Balance
(K1–K5) is **server-spawned at runtime by `EvennRoomActorSpawner_C`** (the event-room spawner), not a
placed level actor — its class, HP, and the "what its loss does" / wave-timer / "waves attack it"
rules are **server-side** (consistent with the castle crystal + NPC-stats-server-only pattern). The
doors are `KalebDoor_C` / `TekliDoor_C` (the defence-timer door is one of them); the waves are
`dungeonSpawner_C` ×36 driven by the room spawner; the puzzle actors are `ObjetRandomPoint_C` ×44 +
`CinematicTrigger_C`. So the client holds the placement + door/spawner actors; the Crystal + wave/
timer logic is the server's (K6 verified earlier; K1–K5 = server-spawned).

## P8-T1 — support tickets (K301 (3))  [ANSWERED]
**Yes, a player can open a support ticket — via a web window, not a chat command or a ticket-text RPC.**
- The **support button** (MainMenu / Row_Left_Top_Menu `support` icons) opens **`WebTicketSystem`**
  (`UserInterface/WebShop/WebTicketSystem`). It is a **CEF web page** exactly like the web shop:
  `ShopWebInterface` with `OnInterfaceEvent` / `OnBeforePopupEvent` / `OnUrlChangedEvent` + a
  `sessionKey`. So the **ticket text is entered and read in the web page over HTTP** (the
  session_key/user_id bridge), and there is **NO game RPC that carries ticket text** — same model as
  the web shop (B9/L6 `re-premium.md`).
- **No `DT_ChatCommands` entry** for ticket/support (checked the 77-row chat-command set, re-a1) — so
  no `/ticket`-style command.
- **`TicketSystemGame`** (`UserInterface/WebShop/TicketSystemGame`) is a **different feature: the
  clan-tickets socket** — it emits the clan websocket **`clan-tickets`** event (`open`/detail/reply via
  `FuncEmit_TicketDetail`, `RefleshTicketInfo`, `TicketInitList`, `InitClanTicket`), i.e. the guild
  ticket system (7-26 `re-daily.md`), not general player support. **Corrected 2026-12-26
  (`docs/phase-8/re-clan-tickets.md`):** its bytecode lists the account's tickets, shows one and replies to
  it (hint text "add precise and accurate informations about players and incidents"); it opens none. It is
  the game's own window of the support tickets, served from the same store as the web window.
- **`Client_UpdateClientTicketCount(NewTicketCount)`** is a server→client count push on the social
  component; neither ticket widget's graph reads it directly (it drives a ticket-count badge, a
  player-facing unread/available-ticket counter — not GM-only, since the player owns the web ticket +
  clan-tickets windows). The exact badge widget is a top-menu notification element; the count is just
  an int the server pushes.

**Net:** player support = a web ticket window (HTTP, sessionKey), no in-game RPC for the text; the
in-game `TicketSystemGame` is clan-tickets; `Client_UpdateClientTicketCount` is a player-facing count
push. So on our server, support tickets are served by the ticket **web endpoint** (like the shop),
not a zone/TCP RPC.

Evidence: `L_KalebDungeon.umap` export + kismet of `WebTicketSystem`/`TicketSystemGame` + SDK header
+ re-a1 chat commands (build-17 PAK). Game data; no network addresses / player data / keys.
