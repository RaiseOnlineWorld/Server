# P11-059 / P11-042 — SendMyInfo + SendSkillPoint: shapes confirmed, what makes the server send them; StartHelperClinet never forced (2026-12-31)

(P11-059 was P9-455 / K363; P11-042 was P9-158 / G-P3-101.) Static, client offline. Build 17.0.x / exe 3794.
Sources: SDK header, catalog `udp/rpcs/modular_player_character_c.toml` + `character_helper_component_c.toml`,
`re-p9-157-158-level-info-skillpoint.md`, re-combat-records RE8-11, matrix-86 #54/#55. No player data, no keys.

## Shapes — confirmed from SDK/BP (settled, P9-158)
- **`SendMyInfo`** (s2c, parent `MMOCharacter_C`, native receiver, flags `0xD0000C0`):
  `StatSta:u8, StatStr:u8, StatCha:u8, StatDex:u8, StatInt:u8, exp:FString, MaxExp:FString, StatPoint:i32, …` —
  the 5 base stats as bytes, exp/max-exp as decimal **strings**, free stat points as i32. The client fills the
  character/stat window from it.
- **`SendSkillPoint`** (s2c, parent `MMOCharacter_C`, native receiver, flags `0xD4000C0`):
  `SkillPoint:TArray<u8>` (skill points **per category**, one byte each), `Class:u8` (EPlayerClass), then
  `ServerBagProcess …`. The client fills the per-category skill-point display for the class.
- Both have **no BP body** — the receivers are in the EXE (native), matrix-86 #54/#55 "wire RESOLVED". The shapes
  are pinned and need no recording.

## What makes the server send them — as far as the client reveals
- **No c2s request forces them.** There is **no `ServerGetMyInfo` / `RequestMyInfo` / `ServerGetSkillPoint`** (or
  equivalent) c2s RPC in the catalog, and the client's **character/stat window and skill-point display read already-
  replicated state** (the stats, exp and skill-point fields live on `MMO_Native_Player` / `MMOPlayerState_C` and are
  kept current by the normal replication + `0x13` stat snapshots). Opening the window is a **local UI action**; it
  does not send a request that the server answers with `SendMyInfo`/`SendSkillPoint`.
- ⇒ `SendMyInfo` and `SendSkillPoint` are **unsolicited server pushes**, emitted when the server decides the stat
  sheet / skill-point sheet changed: a **level-up, a stat-point allocation, a class/awakening change, a stat or skill
  reset**. The client-side reveals the *consumers* (fill the windows) but **no client trigger** — the send condition
  is entirely the server's.
- Both are **unsent in every capture** (the 15 walked sessions + the official session 2026-12-12). So the exact
  server trigger is **not statically determinable** and **needs recording**.

## StartHelperClinet — confirm no client path forces it (K368)
`CharacterHelperComponent_C.StartHelperClinet(NewIsStart, ErrorMessage, Mode, Detay)` (s2c, flags `0x5020CC0`):
- Catalog **K368: `never_sent`** — the official 2026-12-22 recording holds a running assistant (**s2c 0x83 × 50**,
  `ChangePlayerHelper` × 56) and **no `StartHelperClinet`**; the assistant start is answered with **s2c 0x83**, not
  this RPC.
- Decisively, **the client body of `StartHelperClinet` is an EMPTY STUB** (vtable `0x149E9C690`, slot +0x508, body
  `0x1412B41B0`) — even if the server sent it, the client would **do nothing**. The c2s twin `StartHelperServer`
  is answered by the server with s2c 0x83 (4/4 captured calls).
- ⇒ **No client path forces `StartHelperClinet`.** It is structurally inert on the client; the live assistant is
  driven by s2c 0x83 + `ChangePlayerHelper`. **Confirmed never_sent, no recording needed to settle the client side.**

## Verdict
- **SendMyInfo / SendSkillPoint shapes: settled** (SDK/BP confirmed; the client fills its stat/skill windows).
- **Their send trigger: needs recording.** No c2s request on the client forces them; they are unsolicited server
  pushes at a stat/skill-point change (level-up / allocation / class or awakening change / reset). The client
  reveals no triggering c2s, so only an official capture pins which server events emit them.
- **StartHelperClinet: settled as never_sent** — empty client stub, the assistant runs via s2c 0x83 /
  `ChangePlayerHelper`; no client path forces it.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
