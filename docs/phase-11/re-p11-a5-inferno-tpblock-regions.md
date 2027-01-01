# A5 — Inferno TP_Block regions: RegionAreaEvent_C notifiers; the block itself is native

**Build:** 2026-12-23. **Method:** offline level-actors export + BP kismet (E5). No client.

## Finding

`L_InfernoTemple` has **7 `RegionAreaEvent_C`** region actors for teleport-blocking:
`TP_Block_Lunaskar_Door_1`, `TP_Block_Lunaskar_Door_3`, `TP_Block_Lunaskar_Door_13`,
`TP_Block_Protean_Door_11`, `TP_Block_Protean_Door_12`, `TP_Block_ProteanDoor_1`, plus `BossArea`.
They are the **notification-only** `RegionAreaEvent_C` class (E5): on overlap they format the
"Entering/Leaving {region}" chat line, with the `SpecialRegionInfo` byte selecting the text — byte 0
= `RegionTeleportDisbaled` → "the Restricted Zone For Teleportation."

Per BP, `RegionAreaEvent_C` only **announces** the zone; it does **not** set the Blink/Swap gate.
The actual client-side teleport-skill block is the native bool
`MMO_Native_Player::m_bBlockTeleportSkillsUsage` (@0x0A9F; E5), and **the region→flag write is
native, not in Blueprint** — no BP wires a `TP_Block_*` overlap to the flag.

## Answer

As far as BP shows, the Inferno `TP_Block_*` regions are `RegionAreaEvent_C` overlap notifiers
(7 of them, per nation/door) that display the "Restricted Zone For Teleportation" message; they do
**not** set `m_bBlockTeleportSkillsUsage` in Blueprint. The flag that actually refuses Blink/Swap is
native, set from the region by native code (the write/read wiring is the parked E5 native item). So
the server/native layer enforces the block; the BP side is purely the zone notice.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
