# A1 — full chat command table + emotes (DataTable, 2026-12-23)

All 77 `DT_ChatCommands` rows (pak DataTable, `data/database/pak_mmo_datatables.jsonl`), cols
`Shortcut / Description / Usage / Type (ECommandType)`. **Type decides parsing:** `Chat` =
the whole rest of the line is sent as the channel message (no arg parse); everything else
(`Party`/`Guild`/`Server`/`System`/`Emote`) parses args per `Usage`. `Server` type = the line
becomes a server command/RPC (most are GM-gated).

## System
| Row | Shortcut | Usage | Meaning |
|---|---|---|---|
| Help | /? | | this help info |
| Quit | /quit, /exit | | quits the game |
| Who | /who | | lists players in area |
| EmoteList | /emotelist | | list emotes |
| Ping | /Ping | | server ping |
| MovieMode | /moviemode, /mm | /mm | movie mode |
| AutoMove | /automove, /am | /am \<radius\> | auto-move within radius |
| Cutoff | /Cutoff, /C | /Cutoff \<nick\> | drop a user from the game |

## Chat (whole rest sent on the channel)
| Row | Shortcut | Meaning |
|---|---|---|
| Say | /say, /s | area message |
| Yell | /yell, /y, /sh, /shout | wider-area message |
| Party | /party, /p | party channel |
| Guild | /guild, /g | guild channel |
| Reply | /reply, /r | reply to last whisper |
| General | /general, /1 | zone general channel |
| Trade | /trade, /2 | zone trade channel |
| Emote | /emote, /em, /e | `/emote <message>` custom emote text |
| Notice | /Notice, /N | `/Notice All` GM broadcast |

## Party
| Row | Shortcut | Usage |
|---|---|---|
| Invite | /invite, /inv | `/invite <name>` |
| Leave | /leave | |
| Promote | /promote, /pr | `/promote <name>` → party leader |
| Remove | /remove, /uninvite, /kick | `/remove <name>` |
| Disband | /disband | |
| Accept | /accept | |
| Decline | /decline | |
| Roll | /roll | roll 1-100 |

## Guild / clan
| Row | Shortcut | Usage |
|---|---|---|
| GInvite | /guildinvite, /ginvite | `<name>` |
| GQuit | /guildquit, /gquit | |
| GLeader | /guildleader, /gleader | `<name>` → new guild master |
| GRemove | /guildremove, /gremove, /gkick | `<name>` |
| GMOTD | /guildmotd, /gmotd | `<message>` |
| GAccept | /guildaccept, /gaccept | |
| GDecline | /guilddecline, /gdecline | |
| CreateGuild | /createguild | `<name> <message>` |
| GDisband | /guildisband | |
| GAsist | /guildassistant | `<name>` → set assistant |
| GAsistKick | /guildassistantkick | `<name>` → remove assistant |
| GDonatePoint | /guildDonatePoint | `<value>` → **clan point donate (ClanDonate)** |

## Emote (preset)
| Row | Shortcut | Meaning |
|---|---|---|
| Agree | /agree, /yes | agree emote |
| Dance | /dance | dance emote |
| Laugh | /laugh, /lol | laugh emote |

## Server / GM commands (Type=Server → server RPC, GM-gated)
| Row | Shortcut | Usage |
|---|---|---|
| Time | /time | current server time |
| GiveItem | /GiveItem | `<ItemID>` |
| RobItem | /RobItem | `<Slot>` (delete item in slot) |
| RaceChange | /RaceChange, /rc | `<RaceID>` |
| MapCount | /MapCount | `<MapName>` |
| ReLoadMagic | /ReLoadMagic, /rm | `1`=server `2`=client (magic reload) |
| ChangePlayerClass | /ChangePlayerClass, /cc | `<ClassId>` |
| AllPointChange | /AllPointChange, /apc | reset all stat points |
| AllSkillPointChange | /AllSkillPointChange, /aspc | reset all skill points |
| ResetPlayerLvl | /ResetPlayerLvl, /rpl | set level 1 |
| LevelJump | /LevelJump, /lj | `<level>` |
| NationChange | /NationChange, /nc | `<1>`Orc `<2>`Human |
| Goto | /Goto | `X Y Z` |
| zoneChange | /zonechange, /zc | **`/zc <zone number>`** (single zone no; the A1 example "5500 name 10" is not the retail form) |
| Teleport | /Teleport | `<name>` |
| ch | /ch | `<name>` |
| PartyTeleport | /PartyTeleport | `<name>` |
| Mute / UnMute | /Mute, /UnMute | `<name>` |
| DisableAttack / UnDisableAttack | /DisableAttack, /UnDisableAttack | `<name>` |
| Banned / UnBanned | /Banned, /UnBanned | `<name>` |
| Hide / UnHide | /Hide, /UnHide | `<name>` |
| NpcKill | /NpcKill | `<NpcTarget>` |
| whisper | /whisper, /w, /tell, /t | `<name> <message>` |
| where | /where | `<playername>` → player's zone |
| spy | /spy | `<playername>` → detect macro use |
| zblock | /zblock | `<playername>` → block player Z-attack |
| zcpvp | /zcpvp | `<MapPort>` → GM to any pvp server |
| PauseEvent | /PauseEvent | pause a pvp/partyVs/clanVs/dungeon event |
| ForceCloseEvent | /ForceCloseEvent | close such an event |
| ModifyEventTime | /ModifyEventTime | `<minutes>` |
| ModifyEventScore | /ModifyEventScore | `<ATeamScore> <BTeamScore>` |
| RebaseUsers | /RebaseUsers | `<0>`both `<1>`A `<2>`B → teleport to base |
| SpawnMonster | /SpawnMonster | `<MonsterID> <Count> <Radius> <IsMapMonster> <DeathTime> <RespawnTime> <SlotRadius>` |

## Emotes — DT_EmoteInfo (22) + DT_ChatEmotes
Emotes are items: `ItemNum` 800550010..800550220, `EmoteID` 1..22, `EmoteName`: Cheer, Bow,
"Ass slap", Bolting, "Shake the dust off", "Bang!", "Knee sliding", "Come on", "I'll kill you",
"Soldier salute", "Thumbs down", "Prepare to fight", Dance1..7, Moonwalk, Swing, Robot. Buying
the item (ItemNum) unlocks the EmoteID; `/emote`/wheel plays it. `DT_ChatEmotes` has the
Local/Normal/Targeted display strings + Sound cue + Animation per emote.

## A1 answer
"How a typed line becomes a server call": the client matches the `/token` against the Shortcut
aliases, reads the row's `Type` — `Chat` sends the whole remaining text on that channel;
otherwise it parses the args per `Usage` and issues the matching server command/RPC (Party/
Guild management, or a `Server` GM command). The Export Scroll 810412000 → `CreateNftCharter`
widget is a separate UMG-graph item (binary BP, not covered here).

Evidence: `data/database/pak_mmo_datatables.jsonl` (DT_ChatCommands 77 rows, DT_EmoteInfo 22,
DT_ChatEmotes). Command/emote names are game data; no network addresses / player data / keys.
