# Messages of the recording of 2026-12-22 compared with the catalog

Recording: official server, evening of 2026-12-22, client build 2026-12-17, three logins, 20:11 to 21:56 (TCP misses 21:11:58 to 21:12:30). Made with `tools/capture-inventory`, with the build layer 2026-12-17 of the branch `phase-4/build17` as it stood that evening.

## Not known

No unknown TCP opcode or sub-opcode, no unknown control message, no number outside the catalog's enums in any record that could be read. Two engine calls have no name. Both are in the matrix (`catalog/implementation-matrix.toml`, `[[unnamed]]`):

| Call | Direction | Count | Content | Where the name should lie |
|---|---|---|---|---|
| `MMOPlayerController_C` index 111 | s2c | 3, once per login | one bool, true | between `Client_StartSurrenderVote` and `Client_SurrenderVoteComplete` |
| `MMOPlayerController_C` index 166 | c2s | 3, once per login, same second | one bool, true | between `Server_StartSurrenderVote` and `Server_SwitchPremiumType` |

Reasoning: within a class the functions stand in name order. The class has one function more between the known indexes 108 and 114, and one more between 163 and 175; no old function there takes a lone bool. So these two are most likely the new ones, and the place gives the range of the name. That they are a request and its answer is a guess.

Two more indexes had no entry in the layer; the moment names them (since then in the layer as `guessed`):

| Index | Seen | Likely function |
|---|---|---|
| `MMOPlayerController_C` 153, c2s, no parameter | once, 20:17:42, the second in which `Client_GetBingoTicketData` came | `Server_GetBingoTicketInformation` |
| `ModularPlayerCharacter_C` 147, c2s, no parameter | once, 21:55:23, the second of `RegeneServer` and `RespawnClient` | `Server_ClientReviveReady` |

New functions that were not called do not show in a recording. The shifts say that `MMO_Native_Player` and `PlayerControllerNative` have more of them.

## Known, but not read

- TCP `0x01` s2c, `0x03/0x01`, `0x03/0x06`, `0x35/0x01`: grown by the new build; with the layer of `phase-4/build-17-npc` every one of them reads.
- **TCP `0x01` c2s, the login request, does not read.** The catalog has 4 zero bytes after the text (`cipher_trailer`). The new client sent 4 zero bytes in its logins of 18:42 and 18:43, but 8 in all five logins from 19:08 to 21:08: the 4 zero bytes and 4 more that are not zero and were the same in every login of one recording. The older client sent 4 (three logins of 2026-12-06). So the length of the tail is not fixed. What the 4 bytes are is not known.
- `ClinetLoginPlayerController`, `ClientSetRotation`, `ClientAckUpdateLevelVisibility`, `ServerUpdateLevelVisibility`, `AddInfoLogWindow`, `MultiCastAgreeAlanSkill`: a parameter type that our Python reader or the catalog does not resolve.

## Known, no full implementation, now recorded

39 rows with `impl` `none` or `stub`; each `source` text now carries count, size and time. The ones that give new evidence to a phase:

| Phase | Rows |
|---|---|
| 4 | `ClinetSendWebShop` |
| 5 | `AcceptQuest`, `ClinetNewAcceptQuest`, `TurnInQuest`, `ClinetCoplateAcceptQuest`, `SendClinetUpdateQuestTask`, `Server_TeleportQuestSlot`, `UpdateAcceptedCompletedQuests`, `GetServerQuest`, `ClinetRecvSkillOpen` |
| 6 | `autoParty` |
| 7 | `tcp:0x37:event_score_update` (215 times, 20:30 to 20:34), daily sign-in and bingo calls, `MultiCastAgreeAlanSkill`, `MultiCastAgreModePlayAnim`, event status map, level visibility |
| 8 | `TownForce`, `ClientUpdateAnimal`, `ServerReportingPlayer`, `AIFlyAtack`, `ClientReceiveLocalizedMessage`, anti-cheat messages, `nmt:CloseReason` |

Seven implemented rows whose source text calls them, or a form of them, never captured got the same note: `skill_cast`, `server_player_magic_attack_arrow_targeted`, `write_log_from_server`, `player_change_mount`, `town_teleport_reject`, `LootItem`, `DeathNotify`. No `status` was changed: a recorded length is no proof of a meaning.

## Side services and actor classes

- Chat (8444): 4 connections, clan (2097): 3 connections, about 4.2 MB from the clan server. Both TLS: only sizes and times can be read, no event.
- 23 classes of gathering nodes were opened that have no record of their own. One is new for the event work: `Lv_1_XmasTree_C`, 42 opens, first at 20:42:27, state changes until 20:46:50.

## Questions for the RE peer

1. The function list of `PlayerControllerNative` of build 2026-12-17 in name order, with parameters. Which function has index 111 (s2c, one bool), which 166 (c2s, one bool)? What does the bool mean, who sends it at login, and does one answer the other?
2. The same list for `MMO_Native_Player`: which functions are new between `ChangePlayerLvlMultiCast` (81) and `ClientReceiveLoot` (108), and between `SendClinetUpdateQuestTask` (141) and `Server_SetDisableXPGain` (155)?
3. Do 153 of the controller and 147 of the pawn have the names given above?
4. The tail of the login request (c2s `0x01`) after the key-value text: the 17.0.0 client sends 4 zero bytes, or 4 zero bytes and 4 others that stay the same over several logins. What writes them, when are there 8, and does the server need them? `re-build17-tcp-diff.md` calls the record unchanged; its 5 bytes of difference are not only the token's length.
