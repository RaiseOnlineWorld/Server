# RE-BATCH-2026-12-27b group C — recording-only rows, statically confirmed (2026-12-27)

The group-C rows (19–27) ask "when / which / who sends" for events the client only **receives and reacts
to** (s2c multicasts, engine control messages, socket payloads, or dev test stubs). Per the row
instruction, confirmed statically that **nothing in the client decides them** — their content/timing is a
server/event decision, observable only in a new official recording — then left them. No player data.

- **19. `NPC_C.MulticastAgreeReSpawmEmit` / Niagara:** the FX asset is a **dynamic parameter** of the
  multicast (`[[re-g1-events-rooms-rpcs]]`), not a BP/data constant. Which NPCs fire it + which
  `ArenaLocation` = server-driven → **recording**.
- **20. `NPC_C.Multi_PlayMontage` / `Multi_PlaySound`:** montage/sound multicasts whose asset is a call
  parameter; the client just plays what it's told. When + which asset → **recording**.
- **21. `MultiCastWeponDisable`:** param resolved (`IsDisable: bool`, `[[re-g7-combat-rpcs]]`). What triggers
  it is a server combat decision; client only toggles → **recording**.
- **22. `OnClinetroomTargetMaster` (boss/crystal banner) / `OnClinetSendGameMasterParty` (GM team party):**
  params resolved (`[[re-g8-party-rpcs]]`). Which event sends them is server/GM-driven → **recording**.
- **23. `ReloadZoneClinet`:** confirmed an **s2c NetMulticast** carrying the `ZoneInfo` config row
  (`[[re-g9-2-reloadzoneclinet-zoneinfo]]`). When the server multicasts it (on zone load / config change)
  is server-side → **recording**.
- **24. NMTs `Failure`, `SecurityViolation`, `NetGUIDAssign`, `GameSpecific`, `DestructionInfo`:** engine
  control messages (`[[re-nmt-closereason]]` lists them as not-yet-seen). When each fires is engine/server
  driven → **recording**.
- **25. Clan socket `shout-monsterinfo` keys (`ai_hpturn`, `ai_hpturnmax`, `respawn_type`) + rare-drop
  `shout-iteminfo` card:** Socket.IO event payloads the server emits; the keys/values are server-authored →
  **recording** (needs a social-socket capture).
- **26. `Client_LuckyDrawInterplayResult`:** an s2c result the client renders; when it's sent is a
  lucky-draw-session server decision → **recording**.
- **27. P9-508 test calls `NationChangeTest`, `RaceTest`, `Server_RaceTestCallback`:** registered in the
  class-net-field tables of all three builds (12-04/17/23) but **`impl = "none"`** with no "recorded on"
  note, and no production caller — **dev test stubs**, no evidence on the wire. Treat as never-sent test
  hooks; leave.

All nine confirmed recording-only / test-stub; nothing static to implement. Group C closed.
