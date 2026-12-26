# G-P8-56-a / P8-BAN-1 — Client_CommandBan / UnBan print a chat NOTICE line (BP, 2026-12-26)

Source: offline BP dumps (CUE4Parse, ReadScriptData) of SocialSystemComponent_C and ChatWindow_C.

## The call chain (SocialSystemComponent_C → ChatWindow_C)
Both RPCs take a single `CharacterName : FString` and forward it through the chat widget
(`BI_UIEventsInterface`):
- **`Client_CommandBan(CharacterName)`** → `ChatWindowDisableBan(name)` → ChatWindow_C `DisableBan(name)`.
- **`Client_CommandUnBan(CharacterName)`** → `ChatWindowUnDisableBan(name)` → ChatWindow_C `UnDisableBan(name)`.

## What DisableBan actually does (replaces the earlier "ban toggle" guess)
`ChatWindow_C::DisableBan(CharacterName)` is pure UI text output — it does NOT touch any block list, mute
array, or per-player "chat-banned" flag:
1. `Concat_StrStr("NOTICE : /// ", CharacterName)`
2. `Concat_StrStr(<that>, " has been banned")`  → `"NOTICE : /// <CharacterName> has been banned"`
3. `Conv_StringToText(<that>)`
4. **`AddCommandLog(<text>)`** — appends that line to the chat window's command/notice log.

So the client's reaction **is a chat line**: a system NOTICE printed into the chat log. `UnDisableBan`
mirrors it (an "unbanned" notice). ChatWindow_C has a *separate* `DisableMute`/`UnDisableMute` pair, so
mute and ban are distinct; neither Ban function writes the block list (`ChatBlockList`) — that is a
different, user-driven UI.

## Answers to P8-BAN-1
- **What it does:** prints `NOTICE : /// <name> has been banned` into the chat log via `AddCommandLog`. It
  is neither the receiving player's own block list nor a persistent "this player is chat-banned" mark — it
  is a one-off notice line.
- **Whose name:** `CharacterName` is the character the ban/unban is about, rendered verbatim into the notice.
- **Which client it is meant for:** the BP does not choose recipients. Any client that receives
  `Client_CommandBan(name)` prints the notice; the server decides who gets the RPC (the announcement is
  worded as a broadcast NOTICE, so it is meant to be shown wherever the server sends it — the client side
  only renders). Earlier text that "the server broadcasts the name" was a guess; what the BP proves is only
  that the client renders a NOTICE line and makes no recipient decision of its own.

## Implication for Phase 8
The RPC payload is confirmed to be just `CharacterName` (one FString param, no extra fields). The client is
display-only (a chat notice), so the server side only needs to send the name to whatever audience it wants
to see the notice; there is no client-side state to keep in sync.
