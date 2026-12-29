# P9-029 / P9-026 — ExecuteSkill 12-23 anchor + effect-type routing (2026-12-26)

The combat addresses in `docs/phase-4/re-combat.md` / `docs/phase-3/blockers.md` are from the 12-04 dump.
`ExecuteSkill` is a reflected UFunction, so the live client gave its 12-23 address for free; decompiling it
yields the 12-23 twins of the whole skill-execution call tree (no byte-signature matching needed). These are
the anchors for P9-029/026 — further tracing is pure offline Ghidra from here (the live client is no longer
required).

## 12-23 addresses
- `ExecuteSkill` UFunction exec = **0x145571710**; it reads (skillId:i32, bFlag:bool, target, &aimVector)
  and tail-calls the body.
- **ExecuteSkill body = FUN_145826ff0** (12-04 twin was 0x145785060). Confirmed structure:
  - **Skill-table lookup:** `skill = func_0x14554adb0((skillId & 0xff)*0x50 + 0x14C570480, skillId)` — the
    magic/skill table is a **0x50-stride array based at 0x14C570480**. Fields used: `+0x80`
    first_effect_type, `+0x84` second_effect_type, `+0x54` aim-location flag, `+8` an id.
  - **Gates:** caster `+0x5D & 2` clear, net-relevancy mask `0x10200000` clear, caster `+0xDB5 == 0`,
    globals `0x14C67E254` / `DAT_14C24E84A` / `DAT_14C24E844` all 0; the target (if any) passes the same
    relevancy + `func_0x143106F70` check.
  - **Triggered-skill name UI:** when bFlag, logs `"Triggered Skill - {ExecutedSkillName}."` via FUN_1458412C0.
  - **Effect-type dispatch (the P2 routing, 12-23):** switches on `skill+0x80` AND then `skill+0x84`, each:
    - type 1 → **FUN_145825F00**
    - type 2 → **FUN_145826120**  (the s2c 0x21 arrow path)
    - type 3 → **FUN_145826340**  (takes the aim vector — projectile/buff-at-location)
    - type 4 → **FUN_1458266C0**
    - type 5 → **FUN_1458269C0**
  - **Broadcast:** if `0x14C67A518`+0x248 ≠ 0, `func_0x1412B8B10(net, caster, target, &vector, id, 3)`.

## Where P9-029/026 residuals live (now offline-reachable from the above)
- slow / stun / pin chances, `MAGIC_TYPE1.AddDamage` / `ComboDamage`, the halving-vs-players order, and the
  crit `BuffType 177/178` / blind `BuffType 20` switches are INSIDE the type-1 damage handler
  (`FUN_145825F00`) and the buff appliers it calls (the non-reflected `AddItemBonusByType` twin). All are
  reachable by decompiling FUN_145825F00 → its callees in Ghidra, no live client needed.
- P9-026 native record readers are not reflected (no cheap live addr); they ride the disassembly, where a
  constant search (e.g. for `177`/`178`/`20`, or the record opcodes) is the systematic route.

The cheap part (the 12-23 ExecuteSkill anchor + the five ExecType handler addresses + the skill-table base
0x14C570480/0x50) is captured here; the deep residuals are a bounded offline continuation from FUN_145825F00
or the disassembly pass.

## Type-1 pipeline traced (2026-12-26) — it is a threaded dispatch, not a flat formula
Followed the type-1 (direct damage) path offline, client no longer needed:
- `FUN_145825F00` (type-1 handler): gates, then splits — client branch calls `func_0x412B8AB0` (effect
  dispatch); server branch calls `FUN_145761530`.
- `FUN_145761530`: does NOT compute damage — it **posts an async IOCP/asio completion task** (callback
  `FUN_14577F040`) carrying {caster, skillId, target} to a worker thread.
- `FUN_14577F040` (worker callback): resolves the caster/target weak-ptrs and **re-enters `FUN_145825F00`**
  on the worker thread → `func_0x412B8AB0`.

So the type-1 skill apply is marshalled across a thread hop; the actual damage math was expected to live
below `func_0x412B8AB0` past the async boundary.

## RESOLVED (2026-12-27, analysis complete) — the client applicator is a STUB; skill damage is server-side
With the full analysis done (instruction + xref tables now populated), the pipeline bottoms out and the
expectation above is corrected:
- `func_0x412B8AB0` = **`FUN_1412b8ab0`**, and disassembling it directly gives **`XOR AL,AL ; RET`** — a
  2-byte stub that returns 0. Both the main-thread call and the worker re-entry (past the async boundary)
  terminate in this stub. The hit struct is built (`func_0x1457d1b00` init; fields = {target, skillId,
  caster, secondary target}) and handed to a no-op.
- `FUN_145761530` is confirmed as **asio `win_iocp_io_context::post_deferred_completion`** (standalone
  Asio / the game's async-I/O layer): it allocates a `win_iocp_operation`, sets completion handler
  `FUN_14577F040`, packs {skillId, flag, target} into it, and posts it to the IOCP. It is a dispatch, not a
  compute.

**Conclusion:** the client's ExecuteSkill type-1 path *dispatches the cast intent through asio IOCP and
applies nothing locally* — its terminal damage applicator is compiled out to a stub in the shipping build.
Therefore the skill-damage residuals (`MAGIC_TYPE1.AddDamage`/`ComboDamage`, the halving-vs-players order,
slow/stun/pin chances, crit `BuffType 177/178`, blind `BuffType 20`) are **server-authoritative and are NOT
present as client constants** — which is exactly why every raw constant search for 177/178/20 returned 0.
The client only *renders* the outcome the server sends back (the already-decoded s2c 0x18/0x19/0x23/0x14/0x84
opcodes). This does not contradict `[[combat-formulas-re]]`: the basic-attack / durability formulas that DO
exist as client bodies are prediction/UI helpers (`MMO_Native_Player`), separate from this skill-execute
applicator. Row CLOSED: client side fully accounted for; the numeric skill tables remain in the server
(captured behavior already in the Rust reimpl + `MAGIC_*` DataTables under `data/database`).
