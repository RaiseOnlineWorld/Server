# K363 / P8-MGATE-1 — SpyMod, cross-zone travel, dungeon wait-list, and the gated rest (2026-12-26)

Continuing the 39 mgate rows after the priority captcha/anti-cheat/user-info group. These are the rows a
static pass (SDK + locres + the 2026-12-22 tally) can advance; the rest are listed with their gate.

## P9-452 — `ModularPlayerCharacter_C.ClientSpyMod(GMID : i32)` (priority)
The GM `spy` command (`MMOPlayerState.GM_Spy`, gm-chat row 29 "Detect if player using macro") sends this to
the named player. `GMID` = the asking GM's id, carried so the client can **route the result back** to that
GM. The effect is a **macro-detection pass** on the target — the same system as the captcha
(`ECaptchaType` MacroReporting / KeyPressDetection): the player's client runs the detector and, on a hit,
shows the macro outcome ("Macro has been detected. Item upgrade disabled." + the Z-shortcut block) and
reports to the GM. The client handler is native (not in the BP kismet dumps), so the exact answer c2s and
how the mode ends (second call / timer / zone change) still need a live test (send `ClientSpyMod` to a test
client and read the c2s answer) — build for a full GM only (K291), audited.

## P9-454 — `ClinetTravelZone` field meanings (R-PROTO-1 fill)
`MMOPlayerController_C.ClinetTravelZone` (s2c) is a **server-directed cross-zone travel order**; the six
fields (all "NO MEANING" in the catalog) resolve from the names + the normal zone-change parameter set:
- `ZoneNumber : i32` — the target zone id to enter.
- `ZoneHost : fstring` — the target zone **server host** (address/domain).
- `ZonePort : i32` — the target zone server port.
- `TravelMyUserId : i32` — the player's user id, for re-auth on the new zone.
- `TravelMyCharacterId : i32` — the player's character id.
- `TravelSessionKey : fstring` — the session key, for re-auth.
So the native receiver opens a **new zone TCP directly to `ZoneHost:ZonePort`** for `ZoneNumber` and
re-authenticates with (`TravelMyUserId`, `TravelMyCharacterId`, `TravelSessionKey`) — **bypassing the login
server** (unlike the normal gate path, which goes TeleportUserSucces → link close → re-login). It is the
mechanism for a cross-machine zone move / server-wide event teleport / GM summon. Never seen on the wire
(our single-box server uses the login path); the exact byte order needs such a capture, but the meanings
are now settled.

## P9-454 — `ClinetOpenServerState` / `ClinetOpenServerRemovePlayer` = dungeon wait-list (confirmed)
Corroborates RE8-16 with the locres: `ClinetOpenServerState(NewTrunIndex : i32, NewRegisterMapName :
fstring, PlayerCount : i32)` opens `DungeonWaitList_C` — the waiting list of a full instance. Locres has
exactly these strings: **"Waiting for players {Player}/{MaxPlayer}"**, **"Waiting for group dungeon members
{Player}/{MaxPlayer}"**, "Waiting for players... {1}s". So `NewTrunIndex` = queue position,
`NewRegisterMapName` = the instance map, `PlayerCount` = players waiting.
`ClinetOpenServerRemovePlayer(PlayerName : fstring, PlayerCount : i32)` drops `PlayerName` and refreshes the
count. (Our dungeons have no queue today — Phase 7 T10; build only if the user wants a queue.)

## Reviewed — gated on a recording or a live/native handler read (no static resolution to add)
These 39-list rows are already at their static limit (the mgate RE8-x notes stand); each needs the named
evidence, not more SDK:
- **P9-453** `ClientZblock` (GM "zblock", Z basic-attack block — toggle/flag: live test), `ClientGetTargetPlayer(SelectedPlayerID)` (target-select push — handler read + a party-leader-target recording).
- **P9-454 TCP** `0x17 client_mode_flag_toggle` (which UI mode the flag picks — BP task + a mode-change recording), `0x36 game_loading_screen` (shown by `MyGameInstance::ShowGameLoading`; whether the official server sends it — a move-type recording), `0x79 login_push_tunnel_resume` (re-key via 0x78 on reconnect — a reconnect/key-rotation recording).
- **P9-455** `SendMyInfo` (5 stats + exp/maxexp text + StatPoint; shapes settled P9-158; when sent = stat-reset/class-change/window-open recording), `SendSkillPoint` (SkillPoint[] + Class; skill-reset recording), `StartHelperClinet` (likely still an empty client stub as in build 2026-12-04 — the 2026-12-22 recording has a running assistant with **no** `StartHelperClinet` at its index; P9-183 looks stale → back to the user per K363).
- **P9-456** HP/MP/state TCP records, **P9-457** Task-26 montage/sound/death rows, **P9-458** bank/inventory-move records — each needs its own wire capture (next read pass + the recording list).

The field-meaning fills above (TravelZone, wait-list) are the static wins; the rest wait for the recording
actions already queued in NEXT-RECORDING.
