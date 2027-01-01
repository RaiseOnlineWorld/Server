# P11-101 — Titan's Arena (FiveClansTownArena / L_ClanBoss_5v5) client status: no single record/widget

**Answer:** there is **no dedicated Titan's-Arena status record or scoreboard widget** (no single "boss-HP
share + who-holds-each-base" event). The client assembles the arena's status from three existing channels:

**Build:** 2026-12-23. **Method:** cue4parse `kismet` of `BP_FiveClansGameMode`, `FiveClansTownArena`,
`PlayerTown` + SDK header (`FiveClanGameMode`, the FiveClan fields on the player). Offline. ("Titan's Arena"
= the five-clan base event on `L_ClanBoss_5v5`, class `FiveClansTownArena_C`; see `re-ta-1-4-titans-arena.md`.)

## 1. Boss / crystal HP — read the `FiveClanCrystal` pawn directly (no special record)
The boss is `FiveClanCrystal` (`MMO_Native_Player*`, field @0x2F0 on the player/native state) — a character
pawn, so its HP **replicates like any pawn's** and the client reads it straight off the pawn. Visibility of
its banner is `FiveClanCrystalVisability` (int @0x2C20); `FiveClanIsInTown` (bool @0x2C30) tracks whether the
local player is inside a base. The arena fires `FiveClansTownArena_C.OnBossDeath` / `OnBossRespawn` for
lifecycle. **There is no boss-HP-share event** (e.g. it is **not** sent via `ClinetroomTargetMaster` — 0
references in these BPs); the HP banner is the crystal pawn's own replicated HP + the visibility flag.

## 2. Per-base state — `FiveClansTownArena_C` gate state, not a clan-owner field
Each base is a `FiveClansTownArena_C` (one per `PlayerTown_C`; the map has 5). Its replicated state is the
**gate/firewall**: `OnRep_CurrentGateState` / `CheckGate` (open vs closed — the PN 10.0.0 firewall that
closes a base while the boss lives and lifts with 2+ players inside). There is **no `TownOwner` / `OwnerClan`
/ `CaptureTown` replicated field** — "who holds each base" is **not** a dedicated record; it is implicit in
the per-base gate state plus the clan data below.

## 3. Clan identities / rosters — over the game-mode ClanWebSocket (Socket.IO)
`BP_FiveClansGameMode_C` owns a `ClanWebSocket` (SIOC Socket.IO client) and handles
`RecvAllClansInterface` / `RecvAllClansUpdateInterface` / `RecvAllClansMembersUpdateInterface` /
`GetsClanCapeAllInterface` / `UpdateClansSkinInterface` / `ClansMembersRefreshInterface` / `ClearClans`. So
the five participating clans, their members and capes/skins arrive over the **clan socket**, not a gameplay
RPC.

## Verdict — **settled (negative)**: no single status record/widget
The client has no Titan's-Arena scoreboard widget and no combined status event to give a shape for. Its status
is: the `FiveClanCrystal` boss pawn's standard HP (+ `FiveClanCrystalVisability`), the per-base
`FiveClansTownArena_C` gate state (`OnRep_CurrentGateState`, `OnBossDeath`/`OnBossRespawn`), and the clan
roster/skins over the game-mode ClanWebSocket. There is nothing extra for the server to send as a dedicated
"base holders + boss HP" record — those are covered by pawn-HP replication, the arena gate replication, and
the clan socket.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
