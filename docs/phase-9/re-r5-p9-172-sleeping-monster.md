# R5 / P9-172 — what marks a sleeping monster on the client (2026-12-25)

**Question:** the property/record that marks a sleeping monster ("BuffType::SLEEP type-7
lock"). **Answer: on the client, sleep is an AI *behavior*, not a buff. A sleeping monster
is marked by its behavior component's current-behavior byte set to
`Enum_BehaviorType::SleepNpc` (value 12).** There is no client `BuffType::SLEEP`. No player
data.

## The marker — NativeBehaviorComponet.TempCurrentBehavior == SleepNpc (12)

The NPC's native AI behavior component **`NativeBehaviorComponet`** (ActorComponent) holds
its runtime behavior in **`TempCurrentBehavior`** (uint8, offset **0x01F0**), typed as the
`Enum_BehaviorType` AI enum:

`Idle 0, Follow 1, Flee 2, Patrol 3, Seek 4, AttackMelee 5, AttackRanged 6, Defend 7,
Hit 8, Investigate 9, StopAll 10, GotoBox 11, **SleepNpc 12**, MAX 13`.

When `TempCurrentBehavior == 12` (`SleepNpc`) the monster is asleep — idle, not aggroing,
until something wakes it. This is the client-side "sleeping monster" marker.

## How it is set — AIGenaralSetting.InitialBehavior

The monster's AI config struct **`AIGenaralSetting`** has an **`InitialBehavior`**
(`Enum_BehaviorType`) field; setting it to `SleepNpc` makes the monster **spawn asleep**.
The behavior-tree transitions (`DefendTransition`, `AttackMeleeTransition`, etc. — also
`Enum_BehaviorType`) then move it out of sleep into combat behaviors when provoked.

## No client BuffType::SLEEP; "type-7 lock" is server numbering

A full scan of the client's enums finds **no `BuffType::SLEEP`** — the only "sleep" enums
are engine physics (Chaos rigid-body sleeping), unrelated to monster AI. So the server's
"`BuffType::SLEEP` type-7 lock" is a **server-side** buff/lock id that does not exist as a
client buff; the client represents the same state as the AI behavior `SleepNpc` (12).
(Note: `Enum_BehaviorType` value **7 is `Defend`, not Sleep** — so the server's "type 7" is
its own numbering, not the client behavior enum.) If the server applies a sleep lock, the
visible client effect is the monster sitting in `SleepNpc` behavior via
`TempCurrentBehavior`.

**Method:** SDK (`NativeBehaviorComponet.TempCurrentBehavior`, `AIGenaralSetting.InitialBehavior`)
+ catalog `enums/blueprint.toml` (`Enum_BehaviorType`) + client-dump enum scan. No player
data, no addresses, no keys.
