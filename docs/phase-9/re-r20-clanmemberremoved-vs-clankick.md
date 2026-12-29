# RE: R20 — Server_ClanMemberRemoved is ClanPVP-only, NOT the clan kick

Static (offline cue4parse kismet dump of all clan BPs, build 17 / usmap 1701).
Answers the matrix R20 correctness question: does clan management, ClanPVP_C, or both
send `Server_ClanMemberRemoved`? **Only ClanPVP_C.** No player data.

## Who sends Server_ClanMemberRemoved

Scanned every clan BP (ClanPVP, ClanPvp_User, ClanManage, ClanManageStatus, ClanOverview,
ClanOverviewPlayerInfo, ClanDescriptions, KarakterMenusuUI). `Server_ClanMemberRemoved` is
referenced in **exactly one** place: `ExecuteUbergraph_ClanPVP` (ClanPVP_C). The clan
*management* widgets do **not** reference it at all.

In ClanPVP it is an `EX_VirtualFunction "Server_ClanMemberRemoved"` whose context object is a
`ClanPvp_User_C` row widget and whose argument reads that row's **`PlayerId`** (int32,
ExposeOnSpawn). It is triggered by a **checkbox-click custom event** on the row
(`K2Node_CustomEvent_CheckBoxClick` / `_CheckBoxClick_1`). ClanPVP_C also sends
`Server_InviteClanMember` and `ServerGetGuildMemberInfo` — i.e. ClanPVP manages its own
participant roster, and `Server_ClanMemberRemoved` here = **drop PlayerId from the ClanPVP
roster**, not a clan expulsion.

## Where the REAL clan kick lives (separate path)

Clan membership management (kick / leave / disband) is in **KarakterMenusuUI**, and runs over
the **clan Socket.IO** (`SocketIOClient_Clan`), NOT a UDP/zone RPC:
- `Clan_Kickbutton` → confirm "Kick User {name} ?" → `FuncUpdateKick` → emit on
  `SocketIOClient_Clan` with payload keys `type`, `character_id`, **`type = "kick"`**.
- Clan leave/quit → same socket, **`type = "quit-clan"`**.
- Disband and "Kick Asist" (assistant) are also KarakterMenusuUI dialogs.

So a real clan kick arrives server-side as a clan-socket message `{type:"kick", character_id}`,
keyed by **character_id**, whereas `Server_ClanMemberRemoved` is a zone RPC keyed by **PlayerId**
sent only from the ClanPVP roster UI.

## Implication for the dev server

Treating `Server_ClanMemberRemoved` as a clan kick is **incorrect**: its only client sender is
ClanPVP_C (a PvP-roster checkbox), so a clan-wide removal in response would wrongly expel a
member from the clan during ClanPVP. The server should handle `Server_ClanMemberRemoved` as a
**ClanPVP participant-list removal** (scoped to the PvP event), and implement the actual clan
kick/leave on the **clan socket** (`type:"kick"` / `type:"quit-clan"`, by character_id).
This refines `[[re-m1-r6-r11-r14-r18]]` (R15 ClanMemberRemoved guard): the official client
side only notified via `Client_UpdateAcceptedListTarget`; here we pin the *c2s* sender.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
