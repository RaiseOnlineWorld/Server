# CanAttack gate — protection-mode + freeze (live vtable trace, 2026-12-23; SDK-corrected)

> **Correction (2026-12-23):** an earlier version of this doc called the `+0x15A1` byte a
> "blind/stun" flag. That naming was WRONG. The 17.0.0 SDK header
> (`docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h`, `MMO_Native_Player`) names the fields:
> `m_bIsBlinded` @ **0x1590**, `m_bCanStealth` @ 0x15A0, **`m_bProtectionMode` @ 0x15A1**.
> `RO_CanAttack_impl` reads **0x15A1 = m_bProtectionMode** (the Meditate / buff-210 protection
> mode), and the buff it scans for is type **22 = BUFF_TYPE_FREEZE** (stun is a different type,
> 47). **Blind (`m_bIsBlinded` @ 0x1590) is NOT read by CanAttack** — blind does not gate the
> basic attack here. Thanks to the rizeonline server session for catching this against the SDK.

Resolved the client-side basic-attack gate via a live pawn vtable read on trial-17 (pid 13552,
in zone): pawn `ModularPlayerCharacter_C` → vtable slot **+0xFF0** = `CanAttack` impl
**0x14580B200** (renamed `RO_CanAttack_impl` in Ghidra), confirmed by Ghidra decompile.

## `RO_CanAttack_impl(self, target, bForce)` → bool  [verified against SDK offsets]
The client's own attack-eligibility check (called before sending a basic attack). Returns
false (no attack) when any of:
* `target == null`, or target is pending-kill (GObjects flags `& 0x10200000`).
* **`self + 0x15A1 != 0`** — the attacker's **`m_bProtectionMode`** (Meditate / buff 210): a
  character in protection mode cannot attack. Same field checked on the target
  (`target + 0x15A1 != 0`) — you cannot attack a target in protection mode either.
* `DAT_14c66161b != 0` — a global combat-disable flag (world/zone-level "no combat").
* when self is a player (`self[0x1E2]==0`): it walks the attacker's **buff array**
  (`self+0x315` lock → base `self+0x31A`, stride 0x28, type at entry `[0]`, `[4]` = next-index
  link) looking for a buff whose type == **0x16 (22) = BUFF_TYPE_FREEZE**; if the attacker is
  frozen, attack is refused.
* dead/invalid: virtual `self->vtable+0x10B0`() (IsDead) and the same on target; `self[0x2B2]`,
  `self+0xEE6==4`, `target+0xEE6==4` (GM/spectator states); `target+0xEEC` (+ bForce).
* PvP/nation gating: `target+0x1EA`, `target+0x201==4`, `DAT_14c0b7854 / DAT_14c0b7856==7`
  (pvp-zone rules), `target+0x15E4` (safe-zone).
Only if all pass does it call `FUN_14585fdf0(self,target)` (the final hostility/range check) and
return its result.

## Answer to K281/K282 (does the client block it itself?)  [verified: YES]
Yes — the client gates basic attacks locally in `CanAttack`, but on **protection-mode and
freeze**, not blind:
* **`m_bProtectionMode` (0x15A1)** non-zero on attacker or target → no attack. This bool mirrors
  the **Meditate / protection buff (type 210, `BUFF_TYPE_PROTECTIONMODE`)**.
* an active **FREEZE buff (type 22)** in the attacker's replicated buff array → no attack.

### Replication / what the server does  [inferred from the buff model]
Both gates derive from the **replicated buff system**, so the server does not poke the raw
offsets — it grants/clears the buff and the client mirrors it:
* to make a character unable to attack via protection: grant **buff 210** (protection mode); the
  client sets `m_bProtectionMode` (0x15A1) from it.
* to freeze: put a **type-22 (FREEZE)** entry in the character's buff array (the same replicated
  list `self+0x31A` the gate scans); the client refuses attacks while it is present.
Stun (type 47) and blind (`m_bIsBlinded` 0x1590) are separate effects and do **not** flow
through this particular gate — blind affects other systems (e.g. accuracy / the cast path), and
"no skill while X" is the separate ExecuteSkill gate, not `CanAttack`.

Evidence: live vtable read (pawn vtable +0xFF0 → 0x14580B200) + Ghidra decompile, cross-checked
against the 17.0.0 SDK header `MMO_Native_Player` offsets (0x1590 m_bIsBlinded, 0x15A1
m_bProtectionMode). Offsets/field names are game data; no network addresses / player data / keys.
