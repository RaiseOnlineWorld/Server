# The GM commands of the chat (K291)

K291 (2026-12-23, user): every GM command of the client's chat command table works on our server. This page has one row for each of the 37 rows of `DT_ChatCommands` whose `Type` is `Server` (the client's table, read from its pak data: [re-a1-chat-commands-emotes.md](../phase-4/re-a1-chat-commands-emotes.md)), and one for `/Cutoff`, which is a GM command of type `System`.

## How the client sends them

A typed line whose first word is a `Shortcut` of a `Server` row becomes **one** RPC, `Server_ExecuteServerCommand(Command:fname, Message:fstring)` on the controller's `SocialSystemComponent_C`: `Command` is the row's name (`GiveItem`, not `/GiveItem` or a shortcut such as `/w`), `Message` the rest of the line ([re-gm.md](re-gm.md) RE8-7). The official server answers it in the Blueprint `ServerCommand`, a switch over the same 37 names in which every branch checks `isGMBp` again. Whether the client splits the line before the call is P9-001 in the [open list](../phase-9/open-list.md). The live RE of `docs/phase-4/re-live-batch2-20261223.md` (on phase-4-item) confirms the call for every `Server` row (`Command` the row's name, `Message` the argument text) and infers it for `/Cutoff` (`Command` `"Cutoff"`, `Message` the nick). The branches of `ServerCommand` are a Blueprint event of the server with no body in the client: what the four commands of unknown effect do cannot be read from the client at all, so their refusals and the guesses below stand.

On our server (`crates/ro-game/src/gm/server_command.rs`):

- The GM's instance takes the call (`on_gm_calls`) only from a full GM (authority 0, K240 (5)); `ro-server/src/gm_panel.rs` asks World again at the call, before anything is done. A limited GM (250) and a player are refused: one of the 37 names is a violation of level `low` (anybody can type it), another name `medium`.
- `Message` is at most 255 characters and read per the row's `Usage`: each argument parsed for what it must be, a missing or wrong one answered with a line that names it, also for a command that is then refused. It is never logged.
- Every call leaves one log line and one `game.account_event` row (`command <name> <numbers>: <outcome>`), with the numbers only, never a name or a text (K125, R-SEC-1).
- A command without a player's name is about the GM itself, as its `Usage` shows.

## The table

"Ours" names what the command is mapped to. Existing functions are mapped, not built again: the admin API's commands (`ro-server/src/admin_commands.rs`) and the GM panel's calls (`ro-game/src/gm/rpc.rs`) are the same `GmCommand`s.

| # | Row (shortcuts) | Usage | Ours | State | Official effect (source) |
|---|---|---|---|---|---|
| 1 | `Time` (`/time`) | — | a line with the server time, as `Server_GmGetGameTime` | existed (Phase 8 Task 21) | "Returns current server time" (DT); `GetGameTimeInSeconds` (RE8-7) |
| 2 | `GiveItem` | `<ItemID>` | `GmCommand::GiveItem`, one piece to the GM (admin `give_item`, panel `Server_GmGiveRewardItem`), within the hourly limit | existed | "Gm GiveItem" (DT) |
| 3 | `RobItem` | `<Slot>` | `GmCommand::DestroyItem`: the item of that slot of the GM's own inventory goes the client's own `DestroyInventoryStack` way (its checks, its answer, its transaction; a protected item is kept) | **built** (K291); slot count guessed (P9-302) | "Item Silme", item deletion (DT) |
| 4 | `RaceChange` (`/rc`) | `<RaceID>` | `GmCommand::SetRace` on the GM (panel `Server_GmChangeRace`, K163) | existed | "Race Degistir" (DT) |
| 5 | `MapCount` | `<MapName>` | a line with the players of the maps whose name holds the text (as `Server_SocialCommand_GetMapCount`) | existed | "MapCount MapName" (DT); a count of `ChatArea_Base_C` (RE8-7) |
| 6 | `ReLoadMagic` (`/rm`) | `1` server, `2` client | the server reads its skill tables again from the content database (off the tick, taken by every instance at its next tick), then every client is told `ReloadMagicClinet`; both arguments read again (guessed) | the content reload of `ro-server` (`content_reload::reload`), for a full GM checked at each call (K371) | "MagicReload" (DT); the user knows it from official play (K371); what the client reloads on `ReloadMagicClinet` is an RE question |
| 7 | `ChangePlayerClass` (`/cc`) | `<ClassId>` | `GmCommand::SetClass` on the GM (admin `class`, panel `Server_GmChangeClass`) | existed | "Player Class Change" (DT) |
| 8 | `AllPointChange` (`/apc`) | — | `GmCommand::ResetStatSkill` of the stat points, free | existed | "Tum Pointleri Sifirlar", resets all points (DT) |
| 9 | `AllSkillPointChange` (`/aspc`) | — | `GmCommand::ResetStatSkill` of the skill points, free | existed | "Tum Skill Pointleri Sifirlar" (DT) |
| 10 | `ResetPlayerLvl` (`/rpl`) | — | `GmCommand::SetLevel` 1 | existed | "Player Level 1 yapar" (DT) |
| 11 | `LevelJump` (`/lj`) | `<level>` | `GmCommand::SetLevel` to that level (admin `level`, panel `Server_GmChangeLevel`); "to", not "by", is guessed | existed | "Level Atlatir" (DT) |
| 12 | `NationChange` (`/nc`) | `<1> Orc <2> Human` | `GmCommand::SetNation` on the GM (panel `Server_GmChangeNation`, K163) | existed | "Nation Change" (DT) |
| 13 | `Goto` | `X Y Z` | `GmCommand::MoveToPosition` of the GM in its zone, the bounds of every GM move | existed | "goto location" (DT) |
| 14 | `zoneChange` (`/zonechange`, `/zc`) | `<zone number>` | `GmCommand::Teleport` into that zone (the zone transfer); ours as well: `/zc 5500 <name> <10, 30, 60 or 0>` sends a player to Exile Island or lets it out ([jail.md](jail.md), K245) | existed | "zonechange" (DT) |
| 15 | `Teleport` | `<name>` | `GmCommand::Summon` of the GM to the player (panel `Server_GmTeleport` without `isSummon`; the direction is guessed) | existed | "/Teleport name" (DT) |
| 16 | `ch` | `<name>` | refused after the name is read | refused: effect not known (P9-296) | "/Ch name" (DT); nothing more is known |
| 17 | `PartyTeleport` | `<name>` | every member of the named player's party that plays comes to the GM, each by `GmCommand::Summon` (the GM's summon and its checks); a member on Exile Island stays there; the answer is "`<n>` of `<m>` members of the party come."; a player in no party is refused | **built** (G-P8-56, 2026-12-26); the answer and the skip of prisoners are ours (guessed) | "/PartyTeleport name" (DT); the panel's `Server_GmSummonParty(strPlayerName)` summons that player's party (re-gm.md) |
| 18 | `Mute` | `<name>` | a punishment of Phase 6's one store, kind 2 `Chat` on the named character, without an end (K293 (1)), through `ro-server` `Moderation::typed` and `moderation::change_in`; a second one while it is open writes nothing | **built** (G-P8-56) | "/Mute name" (DT); `EPunishmentTypes` 2 `Chat` (re-gm.md P6-R6) |
| 19 | `UnMute` | `<name>` | every open kind-2 punishment of the character is lifted (`pardon`); the only end of a typed mute (K293 (1)); none open: refused `not_open` | **built** (G-P8-56) | "/UnMute name" (DT) |
| 20 | `DisableAttack` | `<name>` | kind 5 `AttackAndSkill` on the character, without an end (K293 (1)). The row is written and World holds it; the player then makes no basic attack and casts no skill but a mount's, a pet's and a harmless item's (K364 (1); which item is harmless is guessed: an item use whose target is no enemy), each refusal with the client's punishment line (`punished_action.rs`, Phase 8 Task 19) | **built** (G-P8-56); the combat gate is written, unbuilt (branch `phase-8/punish-gates`) | "/DisableAttack Name" (DT); kind 5 (P6-R6) |
| 21 | `UnDisableAttack` | `<name>` | lifted, its only end (K293 (1)) | **built** (G-P8-56) | "/UnDisableAttack Name" (DT) |
| 22 | `Banned` | `<name>` | kind 1 `LoginPunishment` on the character's **account** (guessed: the usage names a character), without an end (K293 (1)), the one store of a ban (Phase 8 plan Task 21); World ends the stay and the session at once. It does not ban the machine: only the admin command `punish … machine` does (K364 (3), G-P8-56). Once the ban is given, every player in the game gets `Client_CommandBan(CharacterName)` with the character's stored name, and its client prints "NOTICE : /// <name> has been banned" (K377 (2)); a refused command and a second `/Banned` while the ban stands tell nobody | **built** (G-P8-56, K377) | "/Banned Name" (DT); kind 1 is the ban (P6-R6) |
| 23 | `UnBanned` | `<name>` | the open ban of the account is lifted, its only end (K293 (1)), and an old authority 255 set back to 1 in the same transaction; then every player in the game gets `Client_CommandUnBan(CharacterName)` and its client prints the unban line (K377 (2)) | **built** (G-P8-56, K377) | "/UnBanned Name" (DT) |
| 24 | `Hide` | `<name>` | `GmCommand::Hide`: the named character, if it is a GM's (full or limited), takes the panel's GM mode `HideGmMode`, sent as the panel's change (`MulticatNewGmMode`); a player's character is refused | **built** (K291); guessed (P9-301) | "/Hide Name" (DT) |
| 25 | `UnHide` | `<name>` | the same, from `HideGmMode` back to `NoGmMode`; a character that is not hidden is refused | **built** (K291); guessed (P9-301) | "/UnHide Name" (DT) |
| 26 | `NpcKill` | `NpcTarget` | `GmCommand::KillNearest`: the nearest living monster of that number in the GM's instance dies by the death funnel (pays nothing, as every GM kill), and the GM's client hears `Client_CommandNpcKill` with its name, as after the panel's `server_CommandNpckill` | **built** (K291); the argument is guessed (P9-300) | "/NpcKill NpcTarget" (DT) |
| 27 | `whisper` (`/whisper`, `/w`, `/tell`, `/t`) | `<name> <message>` | a line: "`<name>` is online." or the client's own "Player is not online"; the message is not delivered | **built** (K291); guessed (P9-303) | "Karakter online mi kontrol", is the character online (DT); the offline text of the client's whisper body (`docs/phase-4/RE-live-queue-status.md` F1) |
| 28 | `where` | `playername` | a line with the player's map and zone number | existed | "get the player zone" (DT) |
| 29 | `spy` | `playername` | the named player's macro watch is armed for the GM, or ended when it runs | `ClientSpyMod(GMID)` with the GM's character id, `ClientSpyMod(0)` to end it (K368, P9-452; the id's kind guessed) | "Detect if player using macro" (DT); the client's handler toggles a flag on the pawn and stores the id when arming (`docs/phase-9/re-k368-spymod-body-and-build-identity.md`) |
| 30 | `zblock` | `playername` | refused after the name is read | refused: effect not known (P9-453, K363) | "Block player Z attack" (DT); the branch sends `ClientZblock()` (RE8-7); the client's reaction and the end are open |
| 31 | `zcpvp` | `MapPort` | refused after the port is read | refused: the official server runs every pvp map as a process of its own, reached by its port; our rooms are instances without a port, and what the number would name here is open (questions.md P8-G3-1) | "Allow GM to go to any pvp server" (DT) |
| 32 | `PauseEvent` | (`/pausescore`) | the fight of the room the GM stands in stands (`EventRun::gm_pause`): no player's pause limit applies and none of the players' time is used; the members hear `ClinetEventPause(true, <GM>)`; the next `/PauseEvent` starts the countdown; a player cannot end a GM's pause; after 30 min it gives way by itself | **built** (Phase 8 Task 21, 2026-12-26, branch phase-8/g3-gm); guessed | "pause an pvp, partyVs, clanVs or dungeon evets." (DT); `OnEventPause` (`docs/phase-7/re-events.md`) |
| 33 | `ForceCloseEvent` | — | the fight of the GM's room ends now: its result is decided as at the end of its time (module and script) and reported to the director, which pays it | **built**; guessed (a close that pays nobody is the admin API's `event_stop`) | "close an pvp, partyVs, clanVs or dungeon evets." (DT) |
| 34 | `ModifyEventTime` | `dk` (minutes) | the fight of the GM's room ends `dk` minutes from now (0 to 1440, the bound of the admin `event_time`; 0 ends it now); the members see the new time | **built**; "from now" and not "by so many" is guessed | "modify the event finishing time." (DT) |
| 35 | `ModifyEventScore` | `NewATeamScore NewBTeamScore` | the two scores of the GM's room, as the director's `Scores`: the members see them, the winning score decides the room | **built**; guessed | "modify the event ATeam and BTeam scores." (DT); `CmdModifyEventScore` (re-rpc-enums.md) |
| 36 | `RebaseUsers` | `<0> Both Team <1> Team A <2> Team B` | the members of those teams in the GM's room go to their team's start point (team A Karus', team B El Morad's, as a room's entry places them), each by a GM placement (a dead one stays) | **built**; guessed | "Teleport to base in event room players" (DT); `TeamATeleport` 7001 / `TeamBTeleport` 7002 (re-class-defaults.md) |
| 37 | `SpawnMonster` | `<MonsterID> <Count> <Radius> <IsMapMonster> <DeathTime> <RespawnTime> <SlotRadius>` | `GmCommand::SpawnMonster` around the GM (admin `spawn`, panel `Server_GmSpawnMonster`); the last four are read as numbers and not used, as with the panel | existed | "Spawn Monster" (DT) |
| — | `Cutoff` (`/Cutoff`, `/C`), type `System` | `/Cutoff Nick` | `GmCommand::Disconnect` of the named player (a leave with its final save), as the panel's `Server_GmDisconnectPlayer` and the admin `kick`; the same checks and audit row as the 37 | **mapped** (after K291); the wire path is inferred (`docs/phase-4/re-live-batch2-20261223.md` (on phase-4-item), P9-304 answered) | "Bu Komut ile kullanıcı oyundan düşürebilirsiniz", drops a user from the game (DT) |

## Counts

| | Rows |
|---|---|
| Existed before K291 (Phase 8 Task 21), mapped | 15 |
| Built for K291 | 5: `RobItem`, `Hide`, `UnHide`, `NpcKill`, `whisper` |
| Built at the join of Phase 6 (G-P8-56, 2026-12-26) | 7: `PartyTeleport` and the six punishments |
| Built at the join of Phase 7 (2026-12-26): the commands of the GM's own event room | 5: `PauseEvent`, `ForceCloseEvent`, `ModifyEventTime`, `ModifyEventScore`, `RebaseUsers` |
| Built in Phase 9 | 2: `spy` (K368, P9-452), `ReLoadMagic` (K371) |
| Refused: where its argument leads is open | 1: `zcpvp` (P8-G3-1) |
| Refused: the official effect is not known (R-PROTO-1) | 2: `ch`, `zblock` |
| **All `Server` rows** | **37** |
| `System` row `Cutoff`, mapped to the disconnect | 1 |

A refused command answers the GM with a line that says why (`Not done: not served: …`). Since the join of Phase 6 the seven of Phase 6 are served (G-P8-56); since the join of Phase 7 five of its six are served in the GM's own room, carried out by the instance that holds the room (`crates/ro-game/src/instance/event/gm.rs`), and `/zcpvp` stays refused by name. The 13 of the second kind are read in full already; at the joins with Phases 6 and 7 only their refusal is replaced by the call into that system (P9-307, P9-308), the punishments with the kinds and the open end of K293 (2026-12-23, user; decision log on phase-4-item). The 4 of the third kind stay refused: their effect is a Blueprint of the official server that the client does not hold.

## Tests

- `crates/ro-game/src/gm/server_command.rs`: every one of the 37 names is served or refused by its name (vacuum guard: 37 names, 5 refused); `the_commands_of_an_event_room_read_their_arguments`; every argument's grammar; a refused command answers a wrong argument first; `the_punishment_and_party_commands_name_a_player` (the six punishments, their kinds and owners, `/PartyTeleport`).
- `crates/ro-server/tests/content_editor/jail.rs` (Postgres): `a_full_gm_punishes_by_name_until_the_un_command` (each of the six with its row, its kind, its owner, its audit row and its line), `nobody_but_a_full_gm_punishes` (a GM whose row lost the rank, a player).
- `crates/ro-server/tests/admin_commands/gm_panel.rs`: `a_party_comes_to_the_gm_by_the_name_of_one_member`.
- `crates/ro-game/tests/gm_phase3/phase8.rs`: in the instance, `/RobItem`, `/NpcKill`, `/Hide` and `/UnHide`, `/whisper`; a player and a limited GM get nothing; in a running room of two teams `a_gm_pauses_the_room_and_lets_it_go_on`, `a_gm_closes_the_room_and_its_result_is_reported`, `a_gm_gives_the_room_another_time`, `a_gm_sets_the_scores_of_the_room`, `a_gm_sends_one_team_back_to_its_base`, and `an_event_command_outside_a_room_changes_nothing` (with `/zcpvp` refused).
- `crates/ro-game/src/event/run/tests.rs`: `a_gm_pauses_without_a_limit_and_only_a_gm_ends_it`, `a_forgotten_gm_pause_ends_by_itself`.
- `crates/ro-server/tests/admin_commands/gm_panel.rs`: the orders and the audit rows of the K291 commands and of `/Cutoff`; a lower rank is refused there too.
