# Matrix-86 #73-86 — SSC c2s RPCs, NMT control messages, clan socket.io

Resolved by live read-only reflection (build 3794) + engine knowledge + catalog. Completes the
matrix-86 record set. Params = UFunction layouts; no secret values.

## #73-79 — SocialSystemComponent / SocialSystemNativeComponet c2s RPCs
The matrix labels these "SocialSystemComponent_C", but #73 and #79 are declared on the **native**
parent `SocialSystemNativeComponet`; #74/#75/#78 are BP RPCs on `SocialSystemComponent_C`.

- **#73 `Server_ChangeDamageOverrideByClassToClass`** (native, FUNC_NetServer c2s): one param
  `bValue` **bool**. A GM toggle that enables/disables the class-vs-class damage-override table
  server-side. **This is the real target of P9-465** ("GM damage switch body"): it is this c2s
  RPC's server handler on `SocialSystemNativeComponet`, NOT the vtable `+0x9F8` slot (which is a
  trivial `return 1` stub — see the P9-465 flag). The client only sends the bool; the switch
  logic is the server handler + wherever the override table is consulted in damage calc.
- **#74 `Server_CreatePrivateMessage`** (BP, c2s): `ToPlayerID` i32, `Message` string. Whisper
  send. (verified)
- **#75 `Server_ExecutePartyCommand`** (BP, c2s): `Command` Name, `Message` string. Party command
  dispatch (kick/promote/etc. keyed by Command). (verified)
- **#76 `Server_PartyLeaderGetRoll`** (c2s): see P9-559 — the leader roll request; the s2c result
  carrier and MinValue/MaxValue semantics are tracked there.
- **#77 `Server_PossesRiverSlot`** (c2s): see P9-510 — `PossesObject` is an `MMORiverArea*`
  (object, not a slot index); river-fishing possession.
- **#78 `Server_RaceTestCallback`** (BP, c2s): `Race` u8. Dev/test race set echo. (verified)
- **#79 `UpdateZoneBonusByZoneID`** (native, c2s): `ZoneID` i32, `eBonusType` enum(byte),
  `iBonusRate` i32. GM command to set a zone's bonus (xp/drop rate) by zone id. (Also exists as
  `ServerUpdateZoneBonusByZoneID` / `ClientUpdateZoneBonusByZoneID` on the online-beacon class.)

All are client→server requests; "receiver" = server; branch/result is in the server handler or a
separate s2c reply. #73/#79 are GM/admin-gated.

## #80-84 — NMT (engine control-channel NetMessages), s2c
These are Unreal's built-in control messages on the control channel, handled natively by the
engine (not Rise BP). All `guessed`/stub in the matrix because Rise does not override them; their
shape is the UE 5.8 definition:
- **#80 `NMT_Failure`**: FString error reason — connection/login failure the client shows then
  disconnects.
- **#81 NetGUIDAssign**: the NetGUID export path (object→NetGUID mapping bunch) the engine uses to
  resolve replicated object references; not a user-facing message.
- **#82 `NMT_SecurityViolation`**: FString — server-reported security violation on the connection.
- **#83 `NMT_GameSpecific`**: (uint8 MessageByte, FString MessageStr) — the generic game-specific
  control message hook.
- **#84 DestructionInfo**: the actor-destruction bunch (engine tears down a replicated actor).
These are engine-internal; Rise's gameplay rides the zone-TCP opcodes (K33), so none carries Rise
protocol semantics. never_sent candidates in the Rise sense (the custom server does not emit them
as gameplay).

## #85-86 — clan socket.io events
- **#85 `clan.s2c.shout_monster`** (observed): the clan socket broadcast carrying monster
  spawn-shout info. The client receiver is `MMOPlayerController_C::ShoutMonsterSpawnInfoClanSocket`
  (clan-socket generic-event handler); it posts the monster-spawn shout to clan members. Payload
  fields come from the emit's SetField chain (clan socket), same pattern as the other clan events.
- **#86 `clan.c2s.character_shortcuts`** (guessed): see P9-564 — the clan socket's
  character-shortcuts emit (keys built by the sender's SetField chain in the shortcuts UI); its
  exact keys still need that emit trace or a clan-socket recording.

## Matrix completion note
With this doc, matrix-86 records #1-86 are all documented: TCP #1-11, ReloadZone/beacon #12-15,
MMOPlayerController #16-25, MMOPlayerState #26-30, ModularPlayerCharacter #31-59, NPC #60-64, SSC
#65-72 (+leftovers), and #73-86 here. Remaining non-matrix open items are the native handler
BODIES (e.g. #33/#37/#38/#40/#52/#53/#64 virtual, and #73's server damage-override logic), the
unnamed opcodes 0x8f/0x3f (P9-540/541), and items blocked on the live castle war (CW-DOOR) — all
tracked in their own rows.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
