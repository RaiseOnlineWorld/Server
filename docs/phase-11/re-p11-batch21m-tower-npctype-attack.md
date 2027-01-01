# P11 / BATCH21-M — tower +0xF14 source & how a tower shoots (offline)

## Q1 — what writes +0xF14 (m_tNpcType) to 62/63, and from where?
Established facts:
- `isGuardTower()` returns true iff `*(int*)(this+0xF14) == 62 || == 63` (decompiled, certain). **+0xF14 =
  offset 3860 = `m_tNpcType`** (IntProperty; confirmed on the live tower/portal body).
- Peer data: the client NpcTable `m_byFamilyType` for SSid 100000 (the level tower AICharacter_ChildKule_C)
  = **23**, and NO client monster row has family 62 or 63.
- The catalog note (login.toml, npc_family180_hostile) cites `0x145797F29 / 0x1457BEF9A` as "client fills
  +0xF14 from its own NpcTable m_byFamilyType". **That address is stale/wrong for build 3794**: `0x145797F29`
  is inside `FUN_145797cb0`, which is the **MMOFishAreaInfoWidget** fishing-area tooltip (CatchXp/CatchXpRange),
  not an npc-type writer. So the "+0xF14 ← m_byFamilyType" claim is not supported by that address in this build.

Conclusion (logical, high confidence): since the client table's family for towers is 23 (≠ 62/63) and no row
holds 62/63, **m_tNpcType = 62/63 cannot come from the client's own NpcTable family** — it must be written
from a **server field in the npc spawn/init record** (the server tags tower NPCs with npc-type 62/63 on
spawn, and the client stores it into +0xF14). What makes an *official* tower read 62/63 is the official
server sending that type in the spawn packet; m_byFamilyType (23) is a separate AI-family field, not the
isGuardTower discriminant. (The exact +0xF14 writer in the npc-init path wasn't pinned — the 0xF14
displacement has ~60 sites across unrelated structs; the npc-init/InitNpcClinet writer is a bounded native
follow-up. But the source is server-side, not the client table.)

**What isGuardTower() drives on the client:** not resolvable from the dumps on hand — it's a BlueprintCallable
predicate whose callers are in the nameplate / target / minimap widgets (not in the HUD/PlayerState dumps I
have, and the live caller-scan needs the client, now closed). Deferred to a targeted nameplate/target/minimap
BP scan or a live caller-scan. (It does NOT gate spawn/replication — it's a display/targeting predicate.)

## Q2 — how does an official tower shoot? (recording check)
Searched every decoded s2c recording (logs/decoded: official zones 22000 Lunaskar / 23000 Haddar / 27000
Dorion) for skill **410000** (the tower MagicSkill1) as wire bytes (LE 0x00064110 = `10410600`, and the
3-byte `104106`): **zero hits.** Skill 410000 never appears on the wire in any recording.
- So **no tower attack is captured** in the available recordings — consistent with the recorded players being
  their OWN nation (a town's guard tower does not attack its own nation), so no enemy-near-tower event exists
  in this data. The s2c combat opcodes are present in bulk (0x19 cast 16,390; 0x18 18k; 0x14 damage 8,400;
  0x26 montage 1,524) but none carry skill 410000.
- Therefore how a tower shoots (0x19 skill vs 0x26 montage vs a bare damage record) **cannot be determined
  from these recordings** — it needs a recording of an enemy-nation player standing in a tower's range near
  the opposing town. By the general NPC-combat path the tower would most plausibly use s2c 0x19 (cast) →
  0x14/0x84 (target HP/damage), optionally 0x26 (montage), like any ranged NPC — but that is the generic path,
  not confirmed for towers, and skill 410000 is server-internal (absent from both the client MAGIC tables and
  the wire).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
