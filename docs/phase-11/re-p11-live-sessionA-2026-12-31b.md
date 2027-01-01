# RE-LIVE section A (client up, build 0ae1d1a37 = BATCH21 part 1) — results

## K419 event notice (deathmatch, live) — part 1 confirmed; partial dedupe; full dedupe deferred
Read from the live `EventJoin_C` window (one live instance; outer MMOInstance_C):
- On the notice, `EventsArray[0]` = `{ EventId=10, EventName="Deathmatch", EventEndSeconds=239 }` — the
  server's FinishTime (seconds_left=239) is stored **verbatim** as `EventEndSeconds` (confirms
  event_notify-in-seconds). `ActiveEventID=10`, `EventRegEndSeconds=133.0` (double; the registration-close
  countdown), `isEventRegistered?=false`, `EventType=0`.
- Server **event_id = -10** → client stores **EventId = 10** (the sign is dropped; magnitude kept).
- **Partial dedupe:** throughout the open window the live `EventJoin_C` instance count never exceeded 1 (no
  duplicate window ever created), and `EventsArray` stayed count=1 with `EventEndSeconds` unchanged at 239
  across reads spanning the 16:42:29 one-minute pre-start line (seconds_left=59) — i.e. the open window left
  itself alone, no new entry, no reset.
- **At registration close (~16:43:28):** the window cleared — `EventsArray` → count=0, `EventRegEndSeconds`
  → 0; `ActiveEventID` lingers at 10. So the join list empties at reg-close.
- **Full duplicate-notice dedupe** (a true second join-notice for the same open EventId) still needs the
  **zone-arrival** re-send on the next event: the level-up path was refused (user re-equipped a stat-gated
  item) and a second server start is refused server-side.

## P11-015 opcode→handler map: NOT dumper-reachable (confirmed) — needs a breakpoint
The zone-TCP dispatcher is native (FMMOClinetSocket), not a UObject — `read_search_objects` for the socket/
dispatch returns nothing, and the dumper reads UObjects/UProperties, not an arbitrary native function-pointer
table. With the K385 finding (the opcode→handler map is built at run time; the .pdata read was wrong; no
static table), there is no object to read it from. So P11-015 is **not resolvable with the read-only dumper**
— it needs a read-only breakpoint on the recv dispatch (x64dbg), which this client self-terminates under.
Stays a breakpoint item.

### P11-015 static re-scan (Ghidra, analysis at 430,373 funcs) — anchor corrected, table still not static
Re-tried statically. The memory-note anchor `FMMOClinetSocket::HandleLogin @ 0x14562E2F0` is **stale** (a
23-byte thunk, no refs). Fresh string anchors place the real socket code in **0x14569xxxx**:
`FMMOClinetSocket::HandleLogin %s` @ str 0x14a08b550 (used at 0x14569f08b), `HandleReceiveInfo Error`
@ str 0x14a08b5d0, `HandleWalk continue` @ 0x14a08b630, `ConnectServer` @ 0x14a08b720, plus `RecvPacketTown`
@ 0x149fd3f50. But the recv dispatcher (`HandleReceiveInfo`) reaches its bad-opcode path through **exception
thunks** (FUN_148c7fa10/FUN_148c7fa90, both just log "HandleReceiveInfo Error" and don't return) that are
referenced only from **unwind/.pdata data at 0x1539bedd8/0x1539bede4** — i.e. the dispatch is tangled with
C++ exception handling (exactly the K385 "the .pdata reading was wrong" note), and the 0x14569xxxx handler
bodies are still undefined (analysis `analyzing:true`). So the opcode→handler map is **still not a clean
static switch/table**; it needs either a later re-scan once analysis finishes defining 0x14569xxxx, or a
read-only breakpoint on HandleReceiveInfo. (Advance this pass: the socket functions are now correctly located
at 0x14569xxxx for that future breakpoint/re-scan.)

## P11-018 clan rename code→text: result text is NOT a client-extractable per-code map — needs a recording
Live-confirmed against the loaded WBP_MasterHLM: its inline text strings are confirm/title labels
("Change Clan Name", "Change Clanname", "Change Username", the stat/skill-reset confirms, battle-point
messages) — none is a per-code rename RESULT error (length / name-taken). The rename-result switch branches
on codes 0-5 (6 codes), but the per-code message is not an inline client string (shown via a server-provided
message / a warning path, not a local StringTable the BP ties to each code). So which code → which text
(1=length/3=taken vs the reverse) cannot be read from the client — it needs a recording of a few rejected
renames (too-long, duplicate) to map each code to its on-screen text. Firm fact: it is a 6-code switch, so
modelling only 1 and 3 is incomplete.

## P11-003 attack speed (live read, character L85, unbuffed)
Read live on the player pawn (ModularPlayerCharacter_C): the attack-speed stat is **`m_fRAttackSpeedMult`**
(FloatProperty @ offset 7464) = **1.0** at base (no attack-speed buff active). Related: `iTotalAtackPower`
= 3109 (@4796), `AtackTime` = -1 (idle, not mid-swing), `DefaultPlayerSpeed`/`OyunPlayerMaxSpeed` = 450
(movement, not attack). So the "MeleAtackSpeed" the row asks about is the `m_fRAttackSpeedMult` multiplier
(base 1.0, scaled by buffs/weapon). The stun-during-cast and the 17.0.0 "locked" flag parts of P11-003 still
need a cast/stun capture (trigger-gated, not a solo idle read).

## Remaining section-A items (trigger-gated — not solo-readable)
P11-025 (pawn fields on a user cast, emote/whisper shape), P11-023 (gathering buff effect), P11-022 (GM test
calls), P11-010/009 (river-fishing msg / an FText record), /ch summon (2nd char), and the showroom (user opens
H>Trade>View) all need the peer to teleport/spawn/give-a-buff/start an action or the user to act in-game — they
can't be read from an idle client. Deferred to when those triggers happen.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
