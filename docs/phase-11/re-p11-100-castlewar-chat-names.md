# P11-100 Q2 — castle-war chat sender names: the server must blank them (client does NOT)

**Answer:** on `L_CastleDefenceWar` the **client does not blank chat sender names itself** — there is no
level/flag check in the chat widget that strips or hides the sender name. For lines to show without names,
the **server must send them without a name** (blank `PlayerName`). The client renders whatever `PlayerName`
the chat record carries.

**Build:** 2026-12-23. **Method:** cue4parse `kismet` of `MMO/Blueprints/Chat/ChatWidget.uasset` (641
functions) + SDK header. Offline.

## Evidence
- The chat widget consumes the `chatMessage` record as `SMessage{ Type, ChannelID, FromSocialID,
  **PlayerName**, Message, Nation }` (P11-038) and renders `PlayerName` directly into the line.
- Searching the whole ChatWidget for `CastleDefenseWar`/`CastleDefenceWar`: the **only** hit is
  `CastleDefenseWarInitProgress` — a castle-war **progress-bar** init embedded in the HUD/chat composite
  widget. It does **not** reference `PlayerName` and has nothing to do with chat-line formatting.
- The 80 `PlayerName` references are all in ordinary chat/clan functions (block-list, clan tooltip, clan name
  change, etc.); **none is conditioned on castle war or on the current level**. There is no
  `bIsCastleDefenseWar`-gated branch (the SDK's `bIsCastleDefenseWar @0x121E` lives on a gameplay class, not
  the chat widget) and no "hide/blank sender name" path in the chat render.

## Verdict — **settled**: server-side
The client shows the sender name verbatim from the record; it has no castle-war name-suppression logic. So if
castle-war chat is meant to appear nameless, the **server** must send those `chatMessage` lines with an empty
`PlayerName` (or as a system/no-sender message type). Nothing on the client needs to change; modelling it as a
server choice is correct.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
