# RE8-9 / P9-521 — player pawn jump height & gravity (interim vertical bound)

Resolved from the live official-build client (build 3794 == 2026-12-23 binary) in-world in
L_Dorion, read-only via ue5cedumper reflection. These are the movement-component values that
the interim vertical anti-cheat bound (G-P8-12) needs.

## Values (live, ModularPlayerCharacter_C pawn + its NativeCharacterMovementComponent)

| Property | Owner (class) | Member offset | Value |
|---|---|---|---|
| `JumpZVelocity` | NativeCharacterMovementComponent | +0x1B0 (432) | **210.0** cm/s |
| `GravityScale` | NativeCharacterMovementComponent | +0x1A8 (424) | **1.0** |
| `GravityDirection` | NativeCharacterMovementComponent | +0x1E0 (480) | (0, 0, −1) — straight down |
| `JumpOffJumpZFactor` | NativeCharacterMovementComponent | +0x1B4 (436) | 0.5 |
| `bApplyGravityWhileJumping` | NativeCharacterMovementComponent | +0x2D8 bit2 | true |
| `bDontFallBelowJumpZVelocityDuringJump` | NativeCharacterMovementComponent | +0x2D8 bit1 | true |
| `MaxJumpApexAttemptsPerSimulation` | NativeCharacterMovementComponent | +0x3F8 (1016) | 2 |
| `JumpMaxCount` | ModularPlayerCharacter_C (ACharacter) | +0x484 (1156) | **1** (no double-jump) |
| `MaxStepHeight` | NativeCharacterMovementComponent | +0x1AC (428) | **45.0** cm |
| `MaxOutOfWaterStepHeight` | NativeCharacterMovementComponent | +0x308 (776) | 40.0 cm |
| `WorldGravityZ` | WorldSettings (L_Dorion) | +0x330 (816) | **−980.0** cm/s² |
| `bWorldGravitySet` | WorldSettings | +0x2B6 bit1 | false → default −980 in use |

DefaultPhysicsVolume exposes no GravityZ override (uses WorldSettings default). Effective
gravity for the pawn = `WorldGravityZ * GravityScale` = −980 * 1.0 = **−980 cm/s²**.

## Derived vertical kinematics

With v0 = 210 cm/s upward and g = 980 cm/s²:

- **Apex height** = v0² / (2·g) = 210² / 1960 = **22.5 cm** above the launch point.
- **Time to apex** = v0 / g = 210 / 980 = **0.214 s**.
- **Full airtime** (launch → land on same level) = 2·0.214 = **~0.43 s**.
- Single jump only (`JumpMaxCount` = 1) — no chained double-jump adds to the apex.

## For the interim bound (G-P8-12, G8-SEC-Q2)

A jump reaches only ~22.5 cm over ~0.214 s, but **`MaxStepHeight` = 45 cm is the larger and
therefore binding vertical gain**: a legit pawn, while grounded and moving horizontally into a
walkable ledge ≤ 45 cm high, steps up that full 45 cm in effectively one frame — no jump
needed. So the per-window upward allowance must cover the step-up, not just the jump:

- **Interim upward bound ≈ 45 cm + small tolerance** (one step-up per window), falling free, as
  the security note (P9-517 part B) proposed. Using the 22.5 cm jump figure alone would false-
  positive on every staircase and ledge. 45 cm is the real ceiling for a single grounded move;
  `MaxOutOfWaterStepHeight` = 40 cm is the exiting-water variant (slightly lower).
- A free vertical gain while **airborne** (not grounded, not stepping onto a surface) has no
  legit path above the 22.5 cm jump arc — that is the hack signature to catch.

Notes / caveats:
- Values are the live client's current movement-component state in a town; they are the class
  defaults (no per-map gravity override observed; `bWorldGravitySet` = false).
- Step-up requires the pawn to be grounded and walking into the ledge; it is not a free
  teleport. A conservative server bound that simply allows ≤45 cm up per window (regardless of
  grounded state) is safe (never false-positives) but lets a hack hop in ≤45 cm increments; a
  stricter rule would gate the 45 cm allowance on "was grounded this window".
- This settles the RE8-9 input to P9-521's height rule. The navmesh half (G-P8-40, P8-NAV-3)
  and the off-mesh enforcement decision remain separate.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
