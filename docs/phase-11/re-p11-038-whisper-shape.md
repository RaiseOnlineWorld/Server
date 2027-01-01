# P11-038 (G-P2-30) — s2c whisper shape

Row: s2c whisper shape never captured. Ours is an s2c `chatMessage` of `MessageType` 6 to the
target alone, no echo to the sender (Phase 6 removed the echo; `ro-social/src/chat/route.rs`).
Confirm the client's whisper-receive handler + field shape; call the official shape partly /
needs-recording only if the client side truly can't fix it.

## Client consumer (static)
- **`ChatWidget_C`** (`/Game/MMO/Blueprints/Chat/ChatWidget`) is the socket.io chat consumer. Its
  kismet bytecode parses `SIOJsonObject` (Socket.IO JSON) heavily (324 `SIOJsonObject` refs, 80
  `PlayerName` reads, `MessageType` reads) — it binds the chat socket's `chatMessage` server event
  and renders every incoming line. (Function names in the kismet dump are scrambled by the export
  tool, so the exact handler method can't be named, but the class/property evidence is conclusive.)
- There is **no separate whisper-receive path**. The client parses every incoming `chatMessage`
  into one struct and routes by `MessageType`.

## Settled field shape — the client's `SMessage` struct
From the build-17 SDK header (`struct SMessage`, size 0x31), which Phase 2 Task 41 (K124) established
as the member set of the s2c `chatMessage` event:

| field | type | offset | meaning |
|-------|------|--------|---------|
| `Type` | `EMessageType` (u8) | 0x00 | chat type; **6 = Whisper** |
| `ChannelID` | i32 | 0x04 | channel id |
| `FromSocialID` | i32 | 0x08 | sender's player/social id |
| `PlayerName` | FString | 0x10 | sender's display name |
| `Message` | FString | 0x20 | the whisper text |
| `Nation` | `Nation` (u8 enum) | 0x30 | sender nation (1 Karus, 2 Elmorad) — name colour |

`EMessageType` (catalog enum, from the c2s/s2c `chatMessage` defs in `catalog/socketio/events.toml`):
Say 1, Yell 2, Emote 3, Party 4, Guild 5, **Whisper 6**, Reply 7, Global 8, Alliance 12.

So a received whisper is an ordinary `chatMessage` with `MessageType = 6`, `FromSocialID`/`PlayerName`
identifying the sender, and `Message` the text. The client renders it in the whisper tab/colour from
`Type`. The sender's own id in `FromSocialID` is what the client stores as the reply target (the "R"/
Reply path uses it — `RMP` on the c2s side is the clicked player's id, `catalog` events.toml:3659).

## Trigger / order
c2s: client sends `chatMessage {Message, MessageType:6, RMP:<target player id>}` on the chat socket.
s2c: server delivers one `chatMessage` (shape above, `MessageType:6`) to the **target** character's
socket. Ours sends **no** copy to the sender — matching official session 3 S3.1, which showed no echo
(`docs/phase-2/official-session.md`).

## Verdict — **settled** (client side); echo already observed absent
The client-expected shape is fully fixed statically: the s2c whisper is a `chatMessage` carrying the
`SMessage` struct with `MessageType = 6`; the client has no whisper-specific shape to capture. The only
official-server-only detail is whether the official server *also* echoes a copy to the sender — and the
one official observation available (S3.1) shows **no echo**, which our no-echo delivery matches. A fresh
whisper recording would merely re-confirm the absent echo; the wire contract the client reads is settled.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
