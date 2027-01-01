# Archer multi-shot (3/5 arrows) — all arrows hit the ONE named target, no spread

**Build:** 2026-12-23 / live client 3794. **Method:** offline BP kismet of
`BP_ProjectileArrow1_C` (cue4parse). Answers the user's "do far Penta/Triple shots spread to other
mobs?" question.

## Finding (from `ExecuteUbergraph_BP_ProjectileArrow1`)

The arrow projectile is a **client visual** bound to a single `Target`; all damage is server-side.

- **Damage — server only.** Behind `KismetSystemLibrary:IsDedicatedServer`:
  `SpellOwner.GetDamagePlayerAtackDamege` → (if nonzero) `SpellOwner.ApplyTargetDamageServerNative(…)`
  then `Stop`. A second server-only branch does `SpellOwner.isHostileTo` → `MagicPacket(SkillId,
  SpellOwner, byte 3)`. The **client arrow applies no damage and selects no target** — it only plays
  movement/FX (`InitImpact` is also `IsDedicatedServer`-gated for the non-server FX side).
- **Homing on the single `Target`.** When `IsTakip` (homing) is set, each tick:
  `K2_GetActorLocation(self)` + `Target.K2_GetActorLocation` → `FindLookAtRotation` →
  `K2_SetActorRotation` (and `AddActorLocalRotation` by `RotateForce` for a gradual turn). So the
  arrow **curves toward the one named `Target`** — there is no logic that re-aims an arrow at a
  different/overlapped mob.
- **`ArrowIndex` does not redirect.** The only use of `ArrowIndex` is `ArrowIndex == 0 AND ElDusur`
  → a random (`RandomFloatInRange` < threshold) **ground-drop of a physical arrow item** (indices
  1,15 constants). It fans the spawn visually but every arrow still targets the same `Target`.
- **No "stop at first hostile overlapped".** The overlap/`FlyActorOverEvent` path drives impact FX;
  the authoritative hit is `ApplyTargetDamageServerNative` on the caster's **named target**, not on
  whatever the visual arrow overlaps.

## Answer

**3/5-arrow shots do NOT spread to other mobs.** The client fires a visual fan of
`BP_ProjectileArrow1_C` that all **home on the single named target** (`IsTakip` → rotate toward
`Target`), and **all damage is server-side on that named target** (`ApplyTargetDamageServerNative`,
gated by `IsDedicatedServer`). This matches the c2s `0x21` one-release-one-target the capture shows
and the 2026-12-12 official evidence (Penta 44 hits / Triple 18 = per-cast sums landing on the named
target). The peer's server (lands up to `NeedArrow` arrows on the named target, each with its own
hit roll) is correct; the user's expectation that far shots splash onto neighbouring mobs is **not**
what the client or the official server does — the multi-arrow is concentrated fire on one target,
not an AoE spread.

**Native (not needed for the answer):** the fan spawn is `SpawnProjectileFlyActor` /
`FlySkillProjectile::OnSphereBeginOverlap`/`OnSphereHit` (the peer's 0x14555… addresses are
17.0.x-stale; re-anchor via the dumper if the per-arrow spawn offsets are ever needed). They spawn N
`BP_ProjectileArrow1_C` with ascending `ArrowIndex`, all carrying the same `Target`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
