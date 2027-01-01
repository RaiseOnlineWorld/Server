# Guessed values of BATCH23-P (2026-12-31)

The RE shapes of 2026-12-31 (P11-061). Each value below is `guessed` (R-PROTO-10): the client's shape is read
(RE 115262544 and dc1bf1758, `docs/phase-11/re-p11-061-seven-combat-records.md` and
`docs/phase-11/re-p11-061-magictrigger-enum-values.md` on phase-4-item), the official server's use was never
captured.

## s2c 0x81/0x04 `magic_trigger_execute` (`crates/ro-game/src/instance/triggers.rs`)

The fields are settled: `trigger_exec_type` is the trigger row's `EMagicTriggerExecutionTypes` value,
`base_trigger_num` the trigger base, `target_name` the name of the unit the trigger fired on (ANSI, the client
widens each byte). What the server does with it:

| Value | Ours | Why |
|---|---|---|
| The moment | when a trigger fires and does its work (its `trigger_success_rate` met); a trigger whose chance misses sends none | the client's `OnExecuteMagicTrigger` names an execution, which a missed chance does not make |
| The receiver | the trigger's owner alone, when it is a player | the client's consumers are the owner's charge widget and chat log |
| The order | after the reset of the charges (0x81/0x01), before the executed skill's own records (next tick) | the reset is queued at the count; the execution follows it |
| The target's name | a player's character name, a monster's template name; empty for any other unit | `Instance::name_of` |
