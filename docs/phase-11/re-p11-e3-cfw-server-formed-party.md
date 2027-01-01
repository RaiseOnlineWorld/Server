# E3 / RE-A2 — CFW room entry: does the client expect a server-formed party, and a mixed-nation wire mark?

**Build:** 2026-12-23 (live client 3794). **Method:** offline — builds on the established party RE
(`docs/phase-6/re-party.md`), SDK header, catalog socketio. No client.

## Question (WP-A 10 / RE-A2)

Does the client expect a server party at the Crystal Fortress War room entry (party window filled
from the usual party update), and does anything on the wire mark a room party (mixed nations,
PN 9.2.0)?

## Finding

### 1. Party membership is fully server-replicated — the client accepts a server-formed party

Per `re-party.md` (Q8/R2), the in-world party is **native, server-replicated**, not client-formed:

- `MMOPlayerState` carries `PlayerPartId` (`>-1` = in a party), `isPlayerPartLeader`, and the
  member container `PartObject.PartUser[]` (each `.NativePlayerPawn` + `.GetPlayerId()`).
- These fill via **RepNotify** — `OnRep_PartyID` / `OnRep_PlayerPartId` / `OnRep_PlayerPartyLeader`.
- **No client writer exists** for them: authoritative party membership is server-owned; the client
  only renders what replication pushes.

Therefore the client **does** expect/accept a server-formed party. A CFW room party the server
builds at entry fills the normal party window through the exact same replicated path — no
client-side party creation and no invite/accept handshake is required. The player-invite path
(`ClinetStatePartyInvite(LeaderName, partyId)`) is just one way the server populates that container;
a room/auto party populates the same `PartObject.PartUser[]` / `PlayerPartId`. (Compare `autoParty`
/ squad matchmaking, which also yields a server-filled party.)

### 2. Mixed-nation wire mark

The party system is already **per-member nation-aware**: the s2c `chat_party_message` carries
`user_nation:u8` per sender (`re-party.md`), so party chat tags each member's nation individually
rather than assuming one party nation — consistent with a mixed-nation room party being
representable without protocol changes.

No dedicated "room party" / "mixed-nation" boolean marker is visible in the reflected properties or
the socket.io party data. If such a flag exists it lives in the **native replicated `PartObject` /
`MMOPlayerState` party layout**, whose exact per-member element widths are not reflected (they're
the deferred native-layout item in `re-party.md`).

## Answer

- **Yes** — the client expects a server-formed party at CFW entry. Party membership is entirely
  server-replicated onto `MMOPlayerState` (`PartObject.PartUser[]`, `PlayerPartId`,
  `isPlayerPartLeader` via `OnRep_*`); the client has no party-formation authority and simply
  displays the replicated roster, so a server-built room party appears in the normal party window.
- **Mixed nations:** nothing in the reflected/socket data is a dedicated room-party marker, but the
  party protocol is per-member nation-aware (`chat_party_message.user_nation:u8`), so a mixed-nation
  party is representable as-is.

**Open (native/capture):** whether the replicated `PartObject`/`MMOPlayerState` party layout carries
an explicit room-party or per-member nation field (and its widths) — needs the native replicated
layout (Ghidra, once analysis completes) or a CFW-room capture. This is the same deferred party-layout
item noted in `re-party.md`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
