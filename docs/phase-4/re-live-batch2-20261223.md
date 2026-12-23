# Live batch 2 (trial-17, 2026-12-23) — P6-R6b, B11, Server_ExecuteServerCommand

Live `read_class` / `read_function_code` on the running 17.0.0 client (pid 13552, trial-17).

## P6-R6b — ClinetGetGuildMemberInfo.Flag width  [verified]
`read_class` of `SocialSystemComponent_C.ClinetGetGuildMemberInfo` params:
`GuildMembers`:TArray\<ClanMembersStructClinetInfo\>, `Points`:int32, `ClanPointFund`:int32,
**`Flag`: ByteProperty, size 1, NO enum attached** → **plain uint8, 8 bits** on the wire. The
EClanTypeFlag enum is *not* bound to this parameter, so it is NOT packed to 4 bits — send/port
it as a full byte (8 bits). (EClanTypeFlag's max is 12, which would fit 4 bits, but the
parameter property carries no Enum pointer, so the wire width is 8.)

## B11 — Server_SetItemDropInfoOnServer element widths  [verified]
`read_class` of `SocialSystemNativeComponet.Server_SetItemDropInfoOnServer` params:
`sIndex`:int32, and three arrays each **`TArray<IntProperty>` = int32 (32-bit) elements**:
`iItem` (item ids), `sPercent` (drop percents), `RuinType`. **All three list elements are
int32, not byte and not enum** — including `RuinType` (it's an int32 here, not a packed
ERuinType byte). So the GM drop-table save sends three parallel int32 arrays + the sIndex.
Unblocks saving a drop table from the GM window (G-P8-64): element type = int32 for all three.

## Server_ExecuteServerCommand — how GM/server commands reach the server  [verified params]
`read_class` of `SocialSystemComponent_C.Server_ExecuteServerCommand`:
`Command`: **NameProperty (FName, 8)**, `Message`: **StrProperty (FString, 16)**.
So the client sends every Type=Server / GM slash command as
**`Server_ExecuteServerCommand(Command = <the command's FName>, Message = <the argument text>)`**.
The per-command branch logic (ch, spy, zblock, ReLoadMagic, NpcKill, Hide/UnHide, RobItem,
whisper, zcpvp, …) is **server-side** — `Server_ExecuteServerCommand` is a BP event with no
native code_addr (code_addr empty), its body is Blueprint bytecode dispatching on `Command`.
So the client contract is just the (FName Command, FString Message) pair; the branches live on
the server. **/Cutoff** (DT_ChatCommands Type=System, P9-296..305): a GM "drop a user" action,
so it is sent the same way — `Server_ExecuteServerCommand(Command="Cutoff", Message=<nick>)`
(inferred from the uniform Server-command path; the System-vs-Server routing split is in the
chat-input BP, binary — a capture of one /Cutoff would confirm the exact Command token).

## Remaining live item (needs a pawn in zone)
CanAttack → vtable+0xFF0 → blind body (K281/K282): the client is at login/loading
(object_count ~202k, no player pawn yet). Will read the live pawn's vtable slot → native
code_addr → decompile once the user is in a zone.

Evidence: UE5CEDumper read_class/read_function_code on trial-17 pid 13552. Offsets/types are
game data; no network addresses / player data / keys.
