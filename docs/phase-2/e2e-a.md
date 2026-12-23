# Phase 2 E2E-A: two clients on two PCs in Dorion (Task 26)

The method is the one of `docs/phase-1/e2e-1.md`. The user runs the checkpoint on two PCs and
reports what each screen shows. The evidence comes from the server log (JSON lines) and the
development wire log, given as counts, record names, ids and times only.

Neither log is quoted here: no credentials, no chat text, no player or account names, no payload
lines (K120). The players are **PC A / character A** and **PC B / character B**. The server log
numbers characters, so A is character id 3 and B is character id 4. All times are server local
time on 2026-12-11.

Setup: release build of phase-2-world at e736fe26 (Tasks 12, 14 and 18–21 merged). Dorion channel 1
on the LAN, with game-server rows that advertise the LAN address (`docs/phase-2/two-pc-setup.md`).

## Round 1 (03:07–03:14)

### Checkpoint (user)

| Check | Result |
|---|---|
| Each player sees the other appear (name, nation, appearance, equipment) | OK |
| The arriving player blinks for the other; the blink ends after about 15 s | OK |
| Walking and turning look smooth on the other screen | OK |
| General chat both ways: Say (1), Yell (2), Global (8) | OK. Party (4), clan (5) and alliance (12) are logged, as Phase 2 rules (K126) |
| Whisper both ways | **FAIL**: the sender got "unknown or offline name". The target was filled in by clicking the other player |
| Sprint (magic 30323821, +50 % for 10 s), then walk away 90 m and back | **FAIL**: character B froze on PC A's screen and never left interest, so the 90 m check was invalid |
| NPCs at a distance | The user expected far NPCs to vanish, as on the official server (see "NPC distance" below) |
| PC B logs out → it disappears on PC A | OK, at once |
| PC B pulls its network cable → it disappears on PC A after the timeout | Not done in round 1 |

### Server log (`logs/ro-server.log.2026-12-11`, 03:05–03:15)

- **Entry.**
  - "player entered the instance": 2 lines.
    - Character B at 03:07:26: actor id 1025, session slot 1.
    - Character A at 03:09:34: actor id 1026, session slot 2.
  - "session replaced by a new login": 3 lines, 03:06:41–03:09:26 (re-logins before the test).
  - The UDP join is written and the session is attached twice.
- **Blink.** "spawn protection ended" once per character: B at 03:07:55, A at 03:10:14.
- **Seeing each other.** The client's c2s 0x03/0x05 actor list requests were all answered:
  - 5 requests;
  - `players: 1` in three of them, with A and B each asking for the other;
  - NPC entries 8, 1, 9 and 8;
  - `unknown 0`, `not_visible 0`, `without_entry 0`, `over_bound 0`.

  The log level of this build had no interest (appear/disappear) lines, so visibility is shown by
  these answers and by the user's screens.
- **Movement.** "move refused": 54 lines, all for character B, 03:07:51–03:11:15.
  - 53 were `speed_exceeded`: up to 11 633 cm against limits of 562.5 cm per 1 s window, and more
    for longer intervals.
  - 1 was `unexpected_message`: an owner timestamp that was not newer.
  - The run (Phase 2 before Task 22) only logged refusals; it neither corrected nor applied them. So
    B's position stayed where the last accepted move put it, and PC A saw B frozen.
  - The client's skill messages in the same span were c2s 0x19 `skill_cast` and 0x18/0x01
    `skill_use_ack`, 6 each (wire log).
- **Chat** (service `chat`, by `message_type` only):

  | Outcome | Types |
  |---|---|
  | "chat line delivered" | 1 (twice), 2 (once), 8 (once) |
  | "chat line logged, delivered from Phase 6" | 4, 5 and 12 (once each) |
  | "chat line not delivered" | 6 (whisper) twice, reason "unknown or offline name", once from each side (03:10:15 and 03:13:07) |
- **Leaving.**
  - "udp session closed": 2 lines, "the client closed the connection", at 03:13:41 and 03:14:05.
  - "zone tcp connection closed": 3 lines.
  - "player left the instance": 3 lines, reason `disconnected`, each with "final save queued" and
    "player left" (`final_save: saved`).
  - The last leave was at 03:14:09.
- **Not served (expected for Phase 2).**
  - "client call not served in Phase 1" (debug): 75 lines. They are the RPCs below.
  - "tcp message not served in phase 1 dropped": 7 lines.
  - "client clean status report (not verified)" (0x82): 14 lines.

### Wire log (`logs/wire.log.2026-12-11`, lines 27–174, 03:07:39–03:13:56)

The wire log records stubs and records that are not implemented (Task 41). It holds 144 records in
the window, by record:

- `rpc:MMOPlayerController_C.E106F975E` (phase 8, not served): 39.
- `tcp:0x82:client_clean_status_report` (stub): 14.
- `rpc:ModularPlayerCharacter_C.ChangeCapeSkinBonusType`, `ServerHideHelmet` and
  `HelmetHidingEquip_Server` (phase 4, not served): 8 each. `ServerhideWing`: 4.
- `tcp:0x19:skill_cast` and `tcp:0x18:skill_use_ack`: 6 each. These are the Sprint casts.
- Clan Socket.IO `get_server` → `server_info`: 5 pairs. There were 4 Socket.IO upgrades.
- The login-time stubs of both players, 2 each:
  - `ClientRecvEventStatusMap`, `UpdateAcceptedCompletedQuests`, `ClientReciveAnimalsInfo`,
    `ClientReciveCraftInfo`, `ClinetRecvSkillOpen`, `ClientExternalBonusInfo`, `ClinetSendNft`,
    `Client_SetAutoLootingOptionsResult`;
  - c2s `ServerSetSpectatorLocation`, `Server_SetMyMacAddressAndHardwareID`,
    `ServerGetEventStatusMap`, `GetServerQuest`, `Server_GetDailySignInRewardData`,
    `ServerGetStatus`, `autoParty`, `ClinetGameEventEnter`, `Server_SetDisableXPGain`,
    `actor_self_setup_complete`.
- 1 each: `tcp:0x27:party_invite`, `SendServerTradeTarget`, `ServerTradeCancelWait`.

There is no `ServerMove*` and no record with an unknown index.

### Defects and their fixes

| # | Defect | Cause | Fix |
|---|---|---|---|
| A1 | Whisper: "unknown or offline name" both ways | The client addresses a whisper by the recipient's numeric player id in `RMP`, not by its name | 2c0ca52b (merged 8ca6c288): the whisper is routed by the recipient's player id |
| A2 | Sprint: 54 refused moves, the mover frozen on the other screen, the 90 m check invalid | The speed check did not know the cast skill's speed effect (+50 %); combat applies it only in Phase 3 (K96) | Task 22 fix rounds 1–3: a speed-up on the skill bar opens a window for its content duration in which the check judges with `Speed / 100` (×1.5 for Sprint). The fix also brings the correction on refusal and the move history (G-P2-11) |
| A3 | NPC distance: the user expected far NPCs to vanish | Resolved by evidence, not a defect. Official session 2 (the Task 16b walker): placed NPCs (`NPC_C` level actors) keep their actor channel at any distance, as our server does; only spawned NPCs (monsters and moving NPCs, `BP_NPC_Base_C`) are closed for relevancy | Placed NPCs keep their channel once opened: dfa4206f (merged in official-align, 1145ab6b) reverts the interim close-and-reopen of 384bf81c. Spawned NPCs come with Phase 3: gap G-P3-21 |

## Round 2

Build of phase-2-world at 1145ab6b: whisper by player id, the Task 22 speed window and corrections,
placed NPCs as on the official server, `zoneChannelInfo` as on the official server. The session was
not run on that build. Task 28 (channel change) merged before the user started, so the dev server
was restarted at 12:32 on e1ee1991 and rounds 2 and 3 ran as one session with one checklist
(numbered 0–15). The results are under round 3. The round 2 checks map onto it as follows:

| Round 2 check | Where it was answered |
|---|---|
| Whisper both ways | Round 3 item 1: FAIL, a new defect (A4) |
| Sprint run, then 90 m away and back | Round 3 item 2: disappearing at 90 m works |
| Running speed after Sprint (no refusal while it lasts) | Round 3 item 3: no pullback while walking. The Sprint window itself was not reported separately |
| NPCs at a distance (placed NPCs stay) | Not reported separately; the official-session evidence (A3) stands |
| Network drop: PC B pulls its cable | Deferred to the final phase by the user (round 3 items 14 and 15) |
| Chat both ways: Say, Yell, Global | Round 3 item 11: FAIL (A5); closed in round 4 |

## Round 3

Build of phase-2-world at e1ee1991 (Tasks 23, 25, 27, 28 and 29 merged; K131 not yet). The checklist
had items 0–15; item 5 was not reported. Item numbers below are the user's; the labels come from the
checklist as the controller recorded it.

### Checkpoint (user)

| Item | Check | Result |
|---|---|---|
| 0 | GM run (fast run of a GM character) | **FAIL**: the GM was pulled back (19 refused moves, character 4). Fixed by K131 (A6) |
| 1 | Whisper both ways | **FAIL**: the whisper came back to the sender only; the receiver saw nothing (A4) |
| 2 | Walk 90 m away: the other player disappears | OK |
| 3 | Walking: no pullback | OK |
| 4 | Gate Dorion → Lunaskar | At first nothing happened: the level was too low (level 1 against the destination's minimum 25) and the refusal was silent (A7). The characters were raised to level 80 and 100 M gold; **round 3b** then worked on the real client. A relog after the gate returns to the same place in Lunaskar (destination persistence, user OK) |
| 6 | Town return | OK |
| 7 | The 3 s town-return refusal message | OK, the message came |
| 8 | Channel change | OK, the channel changed |
| 9, 10 | The client is not locked after a channel change; a change after 30 s works | OK |
| 11 | Chat: GM notice, Say, Yell, Global | **FAIL**: the GM notice was seen only by the GM; Say, Yell and Global did not reach the other player (A5) |
| 12 | GM summon | OK |
| 13 | GM go to player | OK |
| 14, 15 | Connection tests (network drop, restart with clients in game) | Deferred to the final phase by the user |

### Server log (counts only)

- Character 4 had 19 `move refused` lines from the GM fast run (item 0).
- Chat lines of types 1, 2 and 8 were not logged at all: they never reached the chat handler. The
  whisper (type 6) was delivered per the log but only the sender showed it.
- The GM notice went out as s2c 0x27/0x27 to 2 players; the client showed it to the GM only.
- The gate to Lunaskar was refused without any answer while the level was too low.

### Defects and their fixes

| # | Defect | Cause | Fix |
|---|---|---|---|
| A4 | Whisper: the receiver saw nothing | The s2c shape of a whisper was never captured; ours is a guess. Probably the same client gate as round 4, which hides cross-nation lines for a GM viewer | Open as a guess: the s2c whisper shape (gap list); routing is correct (round 4) |
| A5 | Say, Yell, Global did not arrive; the GM notice reached only the GM | Chat lines 1/2/8 never reached the handler (client or socketioxide, unresolved). 0x27/0x27 is never used by the official server; the notice is a clan-socket `notice-message` banner (`{type, message, event, position}`) | ac0b7d46, 43e58cc0, 66dc15c0, c8889e4c, 569a2cb1, f4f0f89f (merged b5f0c959): every chat line is logged on entry with outcome and recipients; the GM notice is the clan-socket banner to everyone; 0x27/0x27 dropped |
| A6 | A GM's fast run was pulled back | The speed check applied to full GMs | K131 (65cdc54b, merged be46f109): a full GM (authority 0) is never corrected; its refusals are logged at most once per second |
| A7 | A gate refused for the level was silent | The official server answers a level-range refusal with s2c 0x27/0x15 text (`write_log_from_server`: "You are not allowed to enter this gate at your current level Min=%d / Max=%d") | bce904b6, 75c5a699, aa3823c0..7469e207 (merged c36f362b): the text is sent, catalog fact for the template, golden test byte-exact |

## Round 4

Build of phase-2-world at b5f0c959 (K131, the gate level text and the chat fixes merged). Both
characters are GMs: character 3 (nation 1) and character 4 (nation 2), the test accounts of the
earlier rounds.

### Checkpoint (user)

| Check | Result |
|---|---|
| GM fast run (K131) | OK, no pullback |
| GM notice | OK, reached everyone as the clan-socket banner |
| Gate level-range refusal text (s2c 0x27/0x15) | OK, the text shows |
| Chat: Say, Yell, Global, Whisper | The receiver showed nothing (see below); accepted as client behaviour |

### Server log (counts only)

- Each Say, Yell, Global and Whisper line from character 4 was logged on entry and delivered to both
  bound chat sockets: recipients `[4, 3]`, sockets 2. The routing, binding and delivery logs agree.
- No violation, no unbound socket.

### Chat receive: why the receiver shows nothing

Peer RE (`docs/phase-2/blockers.md` "chat receive / isGM", a786d853): the client's `GetMessageInfo`
holds a hardcoded "Different nation. Message blocked." gate. `isGM` of the incoming message is not
read on receive. The gate also checks the message's nation against the viewer's, whether the viewer
is in a PvP zone, the level name and the type. By elimination it applies when the **viewer is a GM**:
in round 1 the viewers were not GMs and saw cross-nation chat (character 3 nation 1, character 4
nation 2); in round 4 both viewers were GMs and saw none. A live test with one viewer set to a
normal player (authority 1, account 6) was prepared; the user accepted the evidence without it and
the authority was restored to 0.

**User decision (2026-12-11):** accepted as evidence. Cross-nation chat lines to a GM viewer are hidden
by the client; our routing is correct and the item is closed. A re-test needs a non-GM viewer in
another nation (E2E-B/C final session, optional).
