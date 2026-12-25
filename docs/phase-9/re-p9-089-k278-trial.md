# Phase-9 P9-089 — K278 GM trial (the nine calls) — settled (2026-12-24)

Attempted the live trial on the running client (pid 21556, OUR dev server). No player data.

## The nine calls (from the static K278 row / P9-067)
`PlayerMultiSetRotation`, `multiCastSetMovementMode`, `DebugDrawCinet`,
`RootMotionDebugClientPrintOnScreen`, `SkillRangeDebugClient`, `ahmedtest`, `bpf__MultiCast__pf`,
`bpf__runOnOwnerClinet__pf`, `OnServerStartedVisualLogger` — all on `MMO_Native_Player` /
`ModularPlayerCharacter_C` / `MMOPlayerController_C` (confirmed live: class `0x7FE8DDFC4560` =
`MMO_Native_Player`; `ModularPlayerCharacter_C` derives from it).

## Why the live trial cannot be driven from the client bridge  ⛔ (tool-confirmed)
The nine are **s2c network RPCs** (the `<Name>` + `On<Name>` BP-event pattern; P9-067 calls them the "nine
never-sent character calls"). `write_invoke` **refuses network RPCs by design**. I fired the safest one
(`ahmedtest`, no parameters, no pawn move) on my own character and the bridge returned, verbatim:
> `Not invoked: ahmedtest is a network RPC: it can reach a server outside this machine`

Per the session rule (a refusal means stop; never try another route to the same action) I did **not** attempt
the other eight — they are the same NetClient/NetMulticast class and would be refused identically. Two of them
(`PlayerMultiSetRotation`, `multiCastSetMovementMode`) would additionally move/re-mode the pawn, so they are
not candidates for invocation regardless (no movement grant; pawn-safety).

⇒ **The GM trial cannot be performed with the read-only live bridge.** Triggering "each of the nine to the
caller's own client" requires the **server** to emit them under the K240(5) development setting (a real GM
dev-trial on our own server) — the client-side `write_invoke` path is blocked precisely because these reach
the network layer.

## What the calls do (already answered — P9-067, bodies RE'd)
The *content* of all nine is resolved in `re-p8q3-s2c-debug-calls.md` (P9-067): every one is
**engine-stock / UNRELIABLE** — a debug-draw, an on-screen print, a visual-logger toggle, or a dev test stub
(`ahmedtest`, `bpf__*`), each a **no-op or purely visual in a shipping build** (the dev gate is off in
production, K240(5)). So the trial, if the server emitted them, would show **no gameplay effect** on the
caller's client — a debug draw/print at most. The RE answer (what they do) needs no live trial; the trial
would only visually confirm the no-ops, and it is server-driven, not client-invokable.

---
Row settled: P9-089 — the nine are network RPCs; `write_invoke` refuses them (tool-confirmed on `ahmedtest`);
a true trial is server-driven (K240(5) dev setting), not doable from the client bridge. Their behaviour is
already answered by P9-067 (all engine-stock no-ops/visual). Evidence: live refusal (pid 21556) + P9-067.
No player data, no network addresses, no keys.
