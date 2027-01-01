# E5 — RegionTeleportDisbaled and the client-side Blink/Swap block flag

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet + SDK header
(`RiseOnline-Win64-Shipping_SDK-Ingame_17.h`, usmap Ingame_1701). No client, no debugger.

## Question

Does `RegionAreaEvent_C` with `RegionTeleportDisbaled` block Blink/Swap on the client itself,
and which flag?

## Finding

### 1. `RegionAreaEvent_C` is notification-only — it does NOT gate skills

Asset `MMO/MMOObje/RegionAreaEvent` (`RegionAreaEvent_C`). Two functions:
`OnSlotClinetOverlap` → `ExecuteUbergraph` with a local `IsOverSlot` (enter vs leave). The
ubergraph only formats a chat/notice string `"{type} {msg}"` where `type` = `Entering`/`Leaving`
and `msg` is picked by a byte = the region's `SpecialRegionInfo` value, then
`Conv_StringToName` → notice. **No write to any player property, no skill gate.** So this actor
just announces the zone; it does not itself refuse Blink/Swap.

The byte→message map (confirms the `SpecialRegionInfo` enum, `catalog/enums/rise/npc_world.toml`):

| value | enum | client message |
|------:|------|----------------|
| 0 | RegionTeleportDisbaled | "the Restricted Zone For Teleportation." |
| 1 | RegionAtackDisbaled | "the Restricted Zone For Attacking." |
| 2 | RegionAtackNone | "the Restricted Zone For Attacking." |
| 3 | RegionInfernoBossArea | "Center Of Inferno Temple." |
| 4 | RegionCantEarnKillBattlePointProtean | "the Restricted Zone For Proteans To Gain Battle Points." |
| 5 | RegionCantEarnKillBattlePointLunaskar | "the Restricted Zone For Lunaskars To Gain Battle Points." |
| 6 | RegionSkillSpecilalColDown | "special Skill Cooldown Area." |
| 7 | RegionCantEarnKillBattlePointAll | "the Restricted Zone For Fighters To Gain Battle Points." |
| 8 | RegionCantIncreaseQuestAndCantEarnBattlePointAll | "...and Increase Quest's." |

### 2. The flag that actually blocks teleport skills (Blink/Swap) client-side

The teleport-disabled state is carried on the region actor and the player:

| field | class | offset | type |
|-------|-------|-------:|------|
| `RegionInfo` (= `SpecialRegionInfo`) | `MMOSpecialReginon : Actor` | 0x02C0 | EnumProperty |
| **`m_bBlockTeleportSkillsUsage`** | **`MMO_Native_Player : Character`** | **0x0A9F** | BoolProperty |
| `m_bCanTeleport` | `MMO_Native_Player : Character` | 0x15C4 | BoolProperty |

**`MMO_Native_Player::m_bBlockTeleportSkillsUsage` (0x0A9F)** is the client-side flag that gates
teleport *skills* (Blink / Swap). When true, the client refuses to cast them. It is distinct
from `m_bCanTeleport` (0x15C4), which governs plain teleport/movement.
(Compare `MMOSafetyAreaRegion::TeleportBase` 0x02C9, a safety-area variant.)

## Answer

- `RegionAreaEvent_C` does **not** block Blink/Swap — it only shows the "Entering/Leaving the
  Restricted Zone For Teleportation." notice.
- The client-side flag that blocks Blink/Swap is **`MMO_Native_Player::m_bBlockTeleportSkillsUsage`
  at offset `0x0A9F`** (bool). `m_bCanTeleport` (0x15C4) is the separate plain-teleport gate.

**Open (native, Ghidra/live follow-up):** the exact write path that sets
`m_bBlockTeleportSkillsUsage` from a `RegionTeleportDisbaled` region, and the Blink/Swap cast-time
read of it, are in `MMO_Native_Player` native code (not BP/reflected). The flag identity and
offset above are authoritative from the SDK; the wiring is confirmable by decompiling xrefs of
+0x0A9F once Ghidra analysis of the 2026-12-23 binary completes, or by a live dumper read while
standing in such a zone.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
