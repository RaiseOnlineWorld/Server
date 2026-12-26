# Phase 7 T38 — set proc / MAGIC_TRIGGER system (2026-12-26)

From the decrypted 17.0.1 game DB (`MAGIC_TRIGGER`, 24 rows) + SDK (`struct MAGIC_TRIGGER`,
`EMagicTriggerBaseType`) + game-enums. The "set proc on damage received" rides this charge/trigger system.

## MAGIC_TRIGGER row (the proc definition)
| field | meaning |
|---|---|
| `BaseNum` | the magic/skill that carries the trigger (a MAGIC iNum) |
| `BaseType` | **EMagicTriggerBaseType** group: 0 None, 1 WarriorSkills, 2 RogueSkills, 3 MageSkills, 4 PriestSkills, 5 LeftHandWeapons, 6 RightHandWeapons |
| `NeedChargeCount` | charges to build before it can fire (0, 2, 3 or 6 observed) |
| `ChargeCooldown` | seconds between charges (0, 1, 2 or 10) |
| `ResetChargeAfterDead` | 1 = charges reset on death (all 24 rows) |
| `ChargeType` | the **charge CONDITION** — int 1 / 2 / 4 (12×4, 6×1, 6×2). **Enum NOT in the reflection dump.** One of these is "on damage received"; which one needs the proc code or a behavioural test |
| `TriggerSuccessRate` | /10000 (3000 = 30 %, 10000 = 100 %) |
| `ExecuteType` | 100 = no execute-magic (self effect / charge only, ExecuteMagicNum 0), 1 / 2 / 4 = execute a magic |
| `ExecuteMagicNum` | the MAGIC iNum fired when it triggers |
| `ChargeLifeTime` | seconds the built charges persist (2, 5, 10, 15, 25) |

Runtime state is `MAGIC_CHARGEINFO` (BaseNum, BaseType, LastChargeTime, ChargeStatus, ResetChargeAfterDead,
ChargeLifeTime, LastTriggeredTime, LastTriggeredTarget) — the per-player charge tracker.

## Observed (24 triggers)
BaseType ∈ {Warrior, Rogue, Priest} skills; e.g. a 3-charge / 1 s-cooldown / 30 % trigger with ExecuteType
100 (no execute magic — a self/charge effect), and 2- or 6-charge / 100 % triggers that fire an
`ExecuteMagicNum` (ExecuteType 1/2/4). So a set/weapon proc = NeedChargeCount events of ChargeType, within
ChargeLifeTime, respecting ChargeCooldown, then at TriggerSuccessRate fires ExecuteMagicNum.

## Settled vs open (T38)
- **Settled:** the full proc/charge mechanic (charge-count, cooldown, lifetime, success rate, execute),
  the `BaseType` group enum, and the 24 trigger rows.
- **Open:** the `ChargeType` enum — which of 1/2/4 is **"on damage received"** vs on-attack/on-crit — is
  not in the dumped reflection; needs the client proc code (Ghidra, the magic-trigger handler on
  MMO_Native_Player) or a behavioural test. And the SET→trigger linkage (a set bonus granting a trigger
  references `BaseNum`; the exact set-bonus field that attaches it is not yet traced).
