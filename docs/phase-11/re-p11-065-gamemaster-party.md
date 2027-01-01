# P11-065 (C22) — `ClinetSendGameMasterParty` (GM-made team party)

Row: a GM-made team party with a team number and name — which event/path triggers it.

## Client consumer (static) — BP tied
`MMOPlayerState_C.ClinetSendGameMasterParty` is a native RPC (`NativePlayerState.ClinetSendGameMasterParty`,
flags `0x1020CC0`, net `NetReliable | NetClient`, s2c). Its client consumer is the BlueprintEvent
**`MMOPlayerState_C.OnClinetSendGameMasterParty`** (G8 RE, `docs/phase-9/re-g8-party-rpcs.md`), which
populates the party/team member frames from a GM-created team.

## Settled param shape (catalog `udp/rpcs/mmo_player_state_c.toml`)

| param | type | meaning |
|-------|------|---------|
| `TeamID` | u8 (byte) | id of the GM-made team the member frames belong to (guessed width — see note) |
| `TeamName` | fstring | name of the GM-made team |
| `PartyFrame` | `TArray<MMOPartyFrame>` | the members of the team (verified, Phase 6 Task 2) |

Note on `TeamID`: the net-field dump omits the enum of a `ByteProperty` (a `TEnumAsByte` would be
narrower than 8 bits). `OnClinetSendGameMasterParty` takes it as a plain byte (`TeamId`), which points to
8 bits; the exact wire width stays guessed until a live read of the native RPC's `FProperty`.

## Which event / path triggers it
Server-authoritative GM action. The name ties it to a **GM creating a team-style party** (a GM organises
players into numbered named teams — used for GM-run events / tournaments), after which the server pushes
each assigned member's frame set to the clients with the team number (`TeamID`) and `TeamName`. There is
no client-side trigger: the client only consumes the push. Catalog `impl = none`; it was **not seen in
the 2026-12-22→26 official sessions** (no GM ran a team party during them). The concrete GM command /
panel action that fires it, and the `TeamID` enum/width, need a recording of a GM forming a team party
(or a live `FProperty` read of the native RPC).

## Verdict — **partly** (shape settled; trigger path + `TeamID` width need recording / live read)
Consumer (`OnClinetSendGameMasterParty`), the three params and their meanings are settled statically. The
exact GM action/path that emits it is server/GM-authored and the `TeamID` byte width is unresolved
offline — both need a recording of a GM team party (or a live reflection read).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
