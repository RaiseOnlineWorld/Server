# Trying the calls no recording shows (K278)

The official server was never seen sending nine calls of the client (block P8-Q3,
`docs/phase-4/re-p8q3-s2c-debug-calls.md`). The development command `debug_call` sends one of them to the
own client of a full GM, so that the effect can be seen in game on our local server.

## Switching it on

- Only a **development** server with its admin API on loopback has the route, and only when the setting
  allows it (decision K278): in `config/development.toml`, section `[admin]`, `debug_calls = true`. It is
  `false` by default and in both committed files.
- A production server refuses to load with `admin.debug_calls = true`, and the command refuses again at
  call time.
- At every call the instance checks that the character is a **full GM** by the authority it holds then
  (K240 (5)); a player, a limited GM or a GM whose right was taken away gets nothing.

## The call

`POST /cmd/debug_call` with `{"args": ["<character id>", "<call>", "<repeat>", ...parameters]}`.

| Call | RPC (on the GM's own pawn) | Parameters |
|---|---|---|
| 1 | `PlayerMultiSetRotation` (multicast) | `Value` 0-255, `Yaw` (a finite number) |
| 5 | `SkillRangeDebugClient` | `SkillId`, `Range`, `Damage` |
| 6 | `ahmedtest` | `Type` 0-255 |
| 7 | `bpf__MultiCast__pf` (multicast) | none |
| 8 | `bpf__runOnOwnerClinet__pf` | none |

The other four are refused with their reason, from the live read of 2026-12-23
(`docs/phase-4/re-live-batch-20261223.md`; catalog `never_sent`, K278):

| Call | Name | Answer |
|---|---|---|
| 2 | `multiCastSetMovementMode` | not a call of this client build (17.0.0): no such RPC in its reflection |
| 3 | `DebugDrawCinet` | not a call of this client build (17.0.0) |
| 4 | `RootMotionDebugClientPrintOnScreen` | an engine debug call (`Character`), a no-op in a Shipping client |
| 9 | `OnServerStartedVisualLogger` | an engine debug call (`PlayerController`, Visual Logger), a no-op in a Shipping client |

Every one of the calls is **unreliable**: a send may be lost. `repeat` (1 to 10) sends it that many times,
each in its own bunch. A multicast is written on the GM's own pawn channel, so only the GM's client gets it.

Every use writes one `admin:` line and a row in the GM's account history (the GM log).
