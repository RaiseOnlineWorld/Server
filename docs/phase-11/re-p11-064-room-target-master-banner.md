# P11-064 (C22) — `ClinetroomTargetMaster` (room boss / crystal HP banner)

Row: which event sends it and what `DefenseString` shows; params catalogued (`5f26ae9fd`) — tie the
BP consumer to the event.

## Client consumer (static) — BP tied
`MMOPlayerState_C.ClinetroomTargetMaster` is a native RPC (`NativePlayerState.ClinetroomTargetMaster`,
flags `0x5020CC0`, net `NetReliable | NetClient`, s2c). Its client consumer is the BlueprintEvent
**`MMOPlayerState_C.OnClinetroomTargetMaster`** (G8 RE, `docs/phase-9/re-g8-party-rpcs.md`), which the
event-room **boss/crystal HP banner** widget binds — the on-screen "defended target" health bar shown in
event rooms (Crystal Fortress crystal defense, boss rooms; P6-R5 (a)).

## Settled param shape (catalog `udp/rpcs/mmo_player_state_c.toml`, status verified)

| param | type | meaning |
|-------|------|---------|
| `AIName` | fstring | name of the room's boss or crystal the banner shows |
| `DefenseString` | fstring | label text of the defended object the banner shows |
| `MaxHp` | i32 | max health of the banner's unit |
| `hp` | i32 | current health of the banner's unit |
| `Mage_SSID` | i32 | spawn id (SSID) of the boss/crystal unit the banner tracks |

So the banner renders: `AIName` (unit name) as the title, `DefenseString` as the defended-object label,
`hp`/`MaxHp` as the health bar, and follows the unit identified by `Mage_SSID`.

## What `DefenseString` shows
`DefenseString` is the **label of the defended object** (the thing the room protects — e.g. the crystal
/ the defended NPC), distinct from `AIName` (the unit the bar tracks). Its role is settled; the exact
**text content** is a server-authored string supplied per room, so the literal value is server-side.

## Which event sends it
Server-authoritative. It is the event-room boss/crystal defense banner update, so the server emits it
when a defense-type event room is active and the tracked unit's HP changes (and on the player joining the
room). No client-side code decides when it is sent — the client only consumes. The row's catalog `impl =
none` and the banner was **never seen in the 2026-12-22→26 official sessions** (the defense event rooms
weren't entered). The concrete trigger event (which room type, cadence, and the `DefenseString` literal)
needs a recording of a defense event room (Crystal Fortress / clan-boss / castle-crystal) in progress.

## Verdict — **partly** (shape settled; trigger + `DefenseString` literal need recording)
Field shape, consumer (`OnClinetroomTargetMaster` → event-room defense banner) and the role of
`DefenseString` are settled statically. Which room event emits it and the exact `DefenseString` text are
server-authored values only a recording of a live defense room gives.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
