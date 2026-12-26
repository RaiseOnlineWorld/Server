# P9-152 — Client_TeleportBlockStatusRep / IsBlockedTeleportUsage: the TP-Block buff 218, not a party option (2026-12-25)

**Question:** `Client_TeleportBlockStatusRep(bStatus)` — is the teleport block driven by a
party "Block teleport" option, or the TP-Block buff (218)? **Answer: the buff (effect
type 218).** There is no party option that sets this client flag; `Client_TeleportBlockStatusRep`
is the server's direct push to the same flag.

## The client flag and its reader (live-confirmed)

- `MMO_Native_Player.IsBlockedTeleportUsage()` reads a single field:
  **`m_bBlockTeleportSkillsUsage`** (BoolProperty, offset **0xA9F** / dec 2719; SDK
  `RiseOnline-Win64-Shipping_SDK-Ingame_17.h`). Read-only in that function (write_count 0).
  Live read via the dumper's own disassembler (game open, pid read).
- `true` ⇒ the player's **teleport-SKILL usage** (teleport scrolls / teleport-type
  skills) is blocked. The field name is specifically "…SkillsUsage", not a general
  movement/teleport lock.

## What sets it — the effect/buff type 218 (0xDA)

The unified client effect **apply/expire** switch `FUN_14568b450` (image base
0x140000000) has:

```
case 0xda:   // 218
    if (player.m_bIsRemote != 0) goto skip;   // (+0x1E2 remote guard)
    *(uint8*)(player + 0xA9F) = 0;            // m_bBlockTeleportSkillsUsage = 0 on EXPIRE
    break;
```

Expire clears `+0xA9F`, so the **apply** of effect/buff type **218** sets it to 1 (block).
That is the TP-Block buff: while a type-218 effect is on the player, `IsBlockedTeleportUsage`
returns true and the client refuses teleport-skill use; when it expires, case 0xDA clears
the flag. (This sits in the same switch whose cases 0x96/0x98/0x99/0x9E drive the
teleport/skills/potions/magic gate cluster — see `re-r9-p9-263-cast-gate-bufftype.md`.)

## The RPC is the server's direct push to the same flag

`Client_TeleportBlockStatusRep(bStatus:bool)` (MMO_Native_Player, s2c NetReliable|NetClient)
sets `m_bBlockTeleportSkillsUsage = bStatus` directly — the server-authoritative "your
teleport is (un)blocked now" push (catalog `modular_player_character_c.toml`: "in combat
or a blocked area; the client's IsBlockedTeleportUsage reads it"; 0 calls in the 15
captured sessions, so no capture-side trigger was observed). So the one client flag has
two writers: the **effect-218 apply/expire** path (the buff) and this **direct RPC**
(combat / blocked-area / war-zone, server-chosen).

## Not a party option

No party/UI client function writes `m_bBlockTeleportSkillsUsage`. The party-related
`SendPartTeleportSkill` is party *teleport-skill casting* (summon a party member), not a
"block teleport" toggle. Any party-leader "block" would still reach the client through the
server RPC above, not a local party-option write. So the P9-152 answer is the **buff
(218)** + the server RPC, **not** a party "Block teleport" option.

**Method:** live read of `IsBlockedTeleportUsage` (dumper disasm) for the field; Ghidra
decompile of `FUN_14568b450` case 0xDA for the buff-218 writer; catalog for the RPC. No
player data, no addresses (image-relative + struct offsets only), no keys.
