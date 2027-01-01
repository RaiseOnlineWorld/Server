# G1-MR — mount-race HUD id + finish volume + event mount (2026-12-27)

Two peer questions on the mount-race event. Offline sources: the 12-23 level-actors export
(`data/builds/2026-12-23/data/levels/level-actors.jsonl`) + SDK; the BP-dependent parts are flagged for a
bp-dump. No player data.

## G1-MR-Q2 — the finish blocking volume (done) + the event mount (pending)
- **Finish volume:** `MountRace_EndPoint_C` (placed as `MountRace_EndPoint_2` in `L_MountRace`) carries a
  `BoxComponent` (`Volume`) with **`BoxExtent = {X:32, Y:32, Z:32}`** at `RelativeScale3D {1,1,1}`. UE box
  extents are half-sizes, so the finish trigger box is **64×64×64 uu** (small, a line-crossing trigger, not
  a large wall). The race zone itself (`ChatAreaMaradon_C.Volume`) is the big area box
  (BoxExtent ~{468050, 551458, 195718}); the finish volume is the 32³ `MountRace_EndPoint` box.
- **Which mount the event gives — NONE; it gives runes (bp-dump of `EventRoom_Mount_C`):** the event
  grants **no mount** and references no mount DataTable row. Its default props are a timed competitive event
  (`EventEndTime 30`, `WinningScore 100`, `KillPlayerPoints 1`, `WidgetType 1`) whose rewards are gift items:
  **`WinGift` = `[{ItemId 701100200, "Epic Rune", Count 1}]`** and **`LostGift` = `[{ItemId 701100300,
  "Basic Rune", Count 1}]`** (both `EventGift` structs). So players race on **their own mounts**; the event
  rewards an Epic Rune to the winner and a Basic Rune otherwise (the win/lose/draw text is in the BP:
  "No gift for you." for losers, draw → collect gold from the auction house). The premise that the race
  grants a specific mount is not supported — correct the row to "rewards = runes, no mount granted."

## G1-MR-Q1 — the race-HUD id compared with PlayerState.GetPlayerId() (pending)
**RESOLVED (live reflection, build 3794, read-only):** `ClientUpdateRaceRank` is on **`MMOPlayerState_C`**
(not a widget), and its single param is **`PlayersRankTablosu` : `TArray<int32>`** ("players rank table" —
an array of int32 player ids in rank order). So the HUD/PlayerState matches the local rider by comparing
each entry against `GetPlayerState()->GetPlayerId()`: the ids are the **engine `APlayerState::PlayerId`**
values. That resolves the puzzle — even though no *custom* PlayerID property replicates, UE's **built-in
`APlayerState::PlayerId`** is net-assigned/replicated by the engine, and `GetPlayerId()` returns it. The
server fills `PlayersRankTablosu` with each rider's engine PlayerId in rank order; the client finds "me" by
matching `GetPlayerId()`. **For the node server:** assign/replicate the engine net `PlayerId` consistently
per connection and send those ids in the rank array. (Confidence: high on the param shape + MMOPlayerState_C
owner; "GetPlayerId = engine APlayerState::PlayerId" assumes the stock getter, which is the UE default.)

**LIVE CONFIRM (build 3794, read-only `read_instance` on the local MMOPlayerState_C):** `PlayerId` = **3**
(IntProperty at off 684, a real non-zero value — **not** the class default), and `PendingGuildInvitePlayerID`
= -1.

**CAPTURE CORRECTION (decisive — 3 official sessions 2026-12-25/26, `udp_properties` + `udp_unread`):**
MMOPlayerState_C is replicated over the wire with **only** `{Owner, PlayerNamePrivate, RemoteRole, Role}`
(6 property updates per session). `PlayerId` (handle 17) **never appears** — not in the open, not in any
update, not even as an unresolved handle in `udp_unread`. So **`PlayerId` is NOT wire-replicated** in Rise's
protocol (the net cache lists it with `value_source=cdo`; `GetLifetimeReplicatedProps` evidently drops it).
My earlier "match viable via replicated engine `PlayerId`" mechanism was therefore **wrong** — corrected here.

What this means: the client's live `PlayerId` = 3 is set **client-side**, not from the wire. Since 3 equals
the player character's server-DB id (a blind per-session engine counter would not), it is derived from the
character data the client receives (login/char-select payload carries the char id); the official client's own
race HUD works without any wire `PlayerId`, which only makes sense if it sets `PlayerId` locally from that
char data too. **The rank match is still buildable, but the mechanism is:** the server fills
`PlayersRankTablosu` with **character DB ids** (which it knows), and each client's locally-set `PlayerId`
(= its char DB id) is matched via `GetPlayerId()`. It is **NOT** built by replicating engine `PlayerId` over
the wire — the client never reads that from the wire. (A server writer that "never sets PlayerId" is thus
correct and consistent: PlayerId is not a wire field here.) Open, low-priority: pin the exact client-side
`PlayerId` write site (char-data-derived vs counter) in the dump/Ghidra for certainty; the capture + the
live value (3 = char DB id) already make char-data-derived the strong reading.

---
_Original open note (superseded):_
`ClientUpdateRaceRank` matches riders by comparing some number against `PlayerState.GetPlayerId()`, but
neither our PlayerState nor the official one replicates a PlayerID. Ruled out: `WBP_CollectionRaceMain` (the only "race"-named widget) is the **CollectionRace**
HUD and has **zero** `ClientUpdateRaceRank` / `GetPlayerId` references (wrong event). `EventRoom_Mount_C`
shows its HUD via `WidgetType = 1` (a type→widget mapping, no direct class ref in the BP), so the mount-race
rank HUD class isn't named there either. Next step: resolve the `WidgetType 1` → widget-class mapping (a
central event-HUD factory) or find the widget that handles `ClientUpdateRaceRank`, then read its
`GetPlayerId` compare. (Also ruled out: `WBP_Event_Reward` — the catch-all event UI — has `Rank`/`PlayerId`
functions but **zero** `ClientUpdateRaceRank`/`RaceRank`, so the mount-race rank HUD is a distinct,
still-unlocated widget.) Working hypothesis (unverified): it compares the engine `APlayerState::PlayerId`
(net-assigned per-connection id, set engine-side even with no game-level PlayerID replicated) against a
rider id in the rank payload.

Both pending parts go in the next bp-dump batch (RAM now healthy).
