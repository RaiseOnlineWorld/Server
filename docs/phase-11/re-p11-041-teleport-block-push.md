# P11-041 — teleport block: Client_TeleportBlockStatusRep / IsBlockedTeleportUsage; buff 218 vs punishment 9/24 (2026-12-31)

(was P9-152; G-P3-96; K327/K365.) Static, client offline. Build 17.0.x / exe 3794 (== 2026-12-23 Ghidra image).
Sources: SDK header, `re-p9-152-teleport-block.md`, `re-p11-e5-region-teleport-block-flag.md`,
`re-p9-140-punishment-model.md`, `FUN_14568b450` disassembly. Image-relative + struct offsets only; no player data.

## The client flag and its reader (settled)
- **`MMO_Native_Player::m_bBlockTeleportSkillsUsage`** — BoolProperty at offset **0x0A9F** (SDK). `true` ⇒ the
  client refuses teleport-SKILL usage (Blink / Swap / teleport scrolls). `IsBlockedTeleportUsage()` reads this one
  field (write_count 0 in that function).
- Distinct from `m_bCanTeleport` (0x15C4), which is the plain-teleport/movement gate.

## `Client_TeleportBlockStatusRep(bStatus:bool)` — the BP consumer / push
- s2c NetReliable|NetClient on `MMO_Native_Player`. It writes **`m_bBlockTeleportSkillsUsage = bStatus`** directly —
  the server-authoritative "your teleport is (un)blocked now" push. 0 calls in the 15 captured sessions.
- So the one client flag has **two writers**: (1) the **effect/buff-218 apply/expire** path (below), and (2) this
  **direct RPC** (combat / blocked-area / war-zone, server-chosen).

## Buff kind 218 (0xDA) — the land/end that settles the flag
The unified client effect apply/expire switch **`FUN_14568b450`** has `case 0xDA` (218):
```
case 0xda:   // 218  (expire path)
    if (player.m_bIsRemote != 0) goto skip;   // +0x1E2 remote guard — owner-only
    *(uint8*)(player + 0xA9F) = 0;            // m_bBlockTeleportSkillsUsage = 0 on EXPIRE
    break;
```
- **Buff 218 LAND (apply) ⇒ pushes TRUE:** the apply counterpart of this case sets `+0xA9F = 1` → the client blocks
  teleport skills while the type-218 effect is on the player.
- **Buff 218 END (expire) ⇒ pushes FALSE:** `case 0xDA` clears `+0xA9F = 0`.
- Guarded by the `+0x1E2` remote flag ⇒ only applied on the owning (local) client, not on remote pawns.
- This is the "TP Block" buff (effect type 218). It rides the normal MAGIC_TYPE4 buff channel (s2c 0x23 carries the
  icon/duration); the flag write is local to the apply/expire switch.

## Teleport PUNISHMENT (kinds 9 / 24) — a SEPARATE client path, does NOT write this flag
Punishments are their own system (`re-p9-140-punishment-model.md`), independent of `m_bBlockTeleportSkillsUsage`:
- `EPunishmentTypes`: **9 = `TeleportPunishment`** ("Your some teleport functions is disabled. You can't teleport"),
  **24 = `PunishmentAll`** (blanket, no message text; disables everything incl. teleport).
- Carrier: **`Client_UpdatePunishment`** (s2c push) → `PunishmentDetails` struct (PunishmentGroup, PunishmentType,
  Start/EndAt unix-seconds, AffectIP/HW, Parameters); local checks **`hasPunishment` / `hasAnyPunishment`**;
  `OnUpdatePunishment` BP event. The teleport gate for a punishment is `hasPunishment(TeleportPunishment)` /
  `hasPunishment(PunishmentAll)`, **not** a read of `m_bBlockTeleportSkillsUsage`.
- ⇒ **Static answer:** the start/end of a teleport punishment (kind 9 or 24) does **not** itself write
  `m_bBlockTeleportSkillsUsage`. The client already refuses teleport while the punishment is active via the
  punishment check; it needs no flag write. The two gates are structurally independent on the client.

## On "the buff pushes nothing while one holds" (our K365 build note)
Our server's built behaviour (K365, branch phase-8/k364) also emits `Client_TeleportBlockStatusRep` at a
teleport-punishment start/end and suppresses a redundant buff-218 flag push while a punishment holds. Statically this
is **optional / belt-and-suspenders**: the client would gate teleport from the punishment check regardless. Whether
the OFFICIAL server additionally pushes `Client_TeleportBlockStatusRep(true/false)` around a punishment is a server
choice (0 captures) → **needs recording**. The client does not require it.

## Verdict
**Settled (client side):**
- Flag = `MMO_Native_Player::m_bBlockTeleportSkillsUsage` @ **0x0A9F** (bool), read by `IsBlockedTeleportUsage`.
- Buff kind **218 land → pushes TRUE**, **end → pushes FALSE** (`FUN_14568b450` case 0xDA clears; apply sets),
  owner-only (+0x1E2 guard).
- `Client_TeleportBlockStatusRep(bStatus)` writes the same flag directly (the second writer).
- Punishment kinds **9/24 do NOT write this flag** — they ride the separate `Client_UpdatePunishment` /
  `PunishmentDetails` / `hasPunishment` path.

**Needs recording (server choice):** whether the official server additionally sends
`Client_TeleportBlockStatusRep` at a teleport-punishment start/end, and the server's trigger conditions for the
direct RPC (combat / war-zone). Never captured (0 of 15 sessions).

**Open native follow-up (optional, non-blocking):** the exact write path that sets `+0x0A9F` from a
`RegionTeleportDisbaled` region, and the Blink/Swap cast-time read of it, are in `MMO_Native_Player` native code —
confirmable from xrefs of `+0x0A9F` once Ghidra analysis of the 2026-12-23 image completes. Flag identity/offset
above are authoritative from the SDK.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
