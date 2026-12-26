# Z / 17.0.1 net-layout check — property offsets UNCHANGED, +1 char net function is the suspect (2026-12-25)

Context: Z (`targetSelect`) stopped working exactly when the client moved to 17.0.1; our server still
serves the 2026-12-17 (17.0.0) net layout. Peer hypotheses: (1) a new net function shifts RPC indices;
(2) a replicated property shifts handles so a combat/target gate lands wrong. Read-only live dumper
(build 3794) + the 17.0.0 object dump (`…dump-Ingame_17-20261223-021647.jsonl`) + SDK-17 header.

## Check 1 — MMO_Native_Player replicated-property layout: UNCHANGED
Live 17.0.1 offsets of the combat/target gate properties are **byte-identical to the 17.0.0 SDK**:

| property | 17.0.0 SDK | 17.0.1 live | match |
|---|---|---|---|
| `m_bDrunkMode` | 0xA9E (2718) | 2718 | ✓ |
| `m_bBlockTeleportSkillsUsage` | 0xA9F (2719) | 2719 | ✓ |
| `m_bResHpType` (death/res) | 0xF00 (3840) | 3840 | ✓ |
| `m_bWeaponsDisabled` | 0x150C (5388) | 5388 | ✓ |
| `m_bCanTeleport` | 0x15C4 (5572) | 5572 | ✓ |
| `m_bCanUseSkills` | 0x15C5 (5573) | 5573 | ✓ |

`own_props_start` = 2718, `props_size` = 13376, super `Character` (super_props_size 1648) — all as 17.0.0.
Inserting a replicated property would shift every later offset; none shifted. **So hypothesis (2) is NOT
supported on the character class — no gate property moved; the gates read correctly on the client.**
(`m_bAbnormalType` @3816, `m_bInvisibilityType` @3820 also unchanged.)

## Check 2 — function counts: the character gained ONE net-cache function
- `MMO_Native_Player`: 17.0.0 dump **751 funcs** → 17.0.1 live **752 funcs** (**+1**).
- `PlayerControllerNative`: **182 → 182** (unchanged).

So the shift is on the **character net cache**, not `PlayerControllerNative`. A net function added to
`MMO_Native_Player` shifts every character RPC **after it in name order** by one index — exactly the
failure mode for the client's attack/target RPC landing at an index our 17.0.0 server maps elsewhere
(the peer's logs: since the 14:37 login the client sent no target/attack RPC the server recognised).
`targetSelect` → `ServerGetNpcClinet` is a **controller** RPC (catalog index 175); whether its index
also moved depends on whether `MMOPlayerController_C` (BP leaf) gained a net function — needs the dump.

## Check 3 — live gate values: PENDING (player not in-world at check time)
`read_find_live_instance` for MMO_Native_Player / ModularPlayerCharacter_C returned `pick:none` (the
pawn was not live at the moment of the read — char-select or between states). To finish hypothesis
(2b): with the character standing in a zone, read `m_bCanUseSkills / m_bWeaponsDisabled / m_bResHpType /
m_bAbnormalType / m_bCanTeleport / m_bBlockTeleportSkillsUsage / IsMount` live and check none is set to
a blocking value by a mis-replicated server value.

## What settles it (asked of the user)
A full UE5CEDumper object dump of the running 17.0.1 client (same format as the 20261223 dump) +
the 17.0.1 usmap export, both outside the repo → `make_cache.py --check` over the 14 classes names the
+1 function and gives the exact shifted RPC index. The property side is already answered: **no gate
property offset moved.**
