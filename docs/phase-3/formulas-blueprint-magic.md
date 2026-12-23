# Blueprint magic effects (types 3/4/5) + the "stub" sites — are they in the client BP?

Live read, UE5CEDumper `read_function_props` (BP bytecode), **local emu only** (client on our local server, not official/EAC; read-only, no grants/writes/invokes). Game pid 19252→in-world, scanned. 2026-12-12. No identities recorded.

## Verdict: NO — the type-3/4/5 arithmetic is NOT in the client (not native, not Blueprint)

Each effect exists in **two** places: the native UFunction on `MMO_Native_Player` (class `0x7FE8DDFC34E0`) and a Blueprint override on the player BP class (`ModularPlayerCharacter_C`, `0x7FEF3E792C00`) / NPC-base / behavior classes. Both were read:
- **Native versions are empty/stubs** (`blueprint_no_script` or `disasm`, `script_bytes: 0`) — matches the known native stubs (0x1412b4120/0x1412b4150).
- **Blueprint versions are THIN RELAYS (54–108 bytes)** that *receive already-computed values as event parameters* and apply/display them. They contain **no damage/heal/DoT/status arithmetic**. The param pattern is uniform: each `K2Node_Event_X` (frame var, written once by the event entry = the incoming value) + a local `X` (read) — i.e. the value is an INPUT delivered by the server-side dispatch, not computed in the graph.

### Per-event evidence (bytecode length + params)
| Event | Class | method / script_bytes | Params (all received, applied) |
|---|---|---|---|
| `MagicType3DamageEvent` | MMO_Native_Player | blueprint_no_script / **0** | — (native stub) |
| `MagicType3DamageEvent` | BP (ModularPlayerCharacter_C) | bytecode / **72** | SkillID:int, Stun:bool, TimeDamage:bool |
| `MagicType3DamageRemoveEvent` | BP | bytecode / **54** | Hepsi(all):bool, SkillID:int |
| `MagicType3DotNpc` | BP (`0x7FEF3E78D000`) | bytecode / **54** | **SetHp:int**, pTarget:object — the DoT HP delta is PASSED IN |
| `MagicType3DotNpcMP` | MMO_Native_Player | (native) | MP-DoT sibling |
| `MagicType4DamageEvent` | BP (`0x7FEF3E784000`) | bytecode / **108** | Duration:float, SkillID:int, Speed:float, Stun:bool, Type:byte |
| `MagicType4DamageRemoveEvent` | BP | bytecode / **72** | IsDisabled:bool, SkillID:int, Type:byte |
| `OnSkillStun` | MMO_Native_Player | blueprint_no_script / **0** | — (empty) |
| `OnDamegeSkill` | BP (`0x7FEF3E784000`) | bytecode / **54** | IsUnlockValue:int, SkillID:int |
| `GetDamageNpcToPlayer` (monster→player dmg) | MMO_Native_Player | disasm / **0** (no BP override exists) | — native STUB → server-side |
| type-5 (cure/resurrect) | — | — | **no `MagicType5*`/`Resurrect` UFunction exists**; type-5 is the `ExecType5Buff` scheduler (blockers Batch B) + the heal amount arrives as a param like `MagicType3DotNpc.SetHp` |

### What this means
- The server computes the damage/heal/DoT/status-chance (reading MAGIC_TYPE3/4/5 columns server-side) and **sends the already-resolved values** to the client BP events: `SetHp` (the HP delta for a DoT tick / heal), `Duration`/`Speed` (effect params), `Stun`/`TimeDamage`/`Type`/`IsDisabled` (flags), `SkillID`. The BP event only applies/animates them.
- So O-4 (formulas-skill-damage.md) resolves to: **the type-3/4/5 effect arithmetic is not reconstructable from the client** (native stubs + BP relays). The MAGIC_TYPE3/4/5 column semantics can be inferred from the data tables, but the combine/roll/caps are server-only. The **only** way to get the actual numbers is **observation** — capture the applied values (the `SetHp` deltas per tick, Durations, Stun flags) over a live cast series (session A `#a3`/the Holy Shock + heal/HoT casts).
- Monster→player damage (`GetDamageNpcToPlayer`): native stub, no BP → server-only; only observation (the ~70 Beast-hits step) yields it.

### Method note
`read_function_props` gives the frame/local property references + `script_bytes` + method, which is sufficient to classify empty-stub vs thin-relay vs substantial and to read the param contract. It does not emit a full kismet opcode listing; but at 54–108 bytes with only the received params referenced, these graphs are provably relays, not arithmetic (a per-element MAGIC_TYPE3/4/5 damage formula like the verified GetMagicDamage body would need far more than ~1–2 nodes). If a full opcode listing of any one event is wanted, that needs the static kismet exporter (CUE4Parse `ScriptBytecode` + disassembler) — flagged, not built.

## Follow-up 1 — are the 6 relays pure? (read_function_props; `read_function_code` returns no code for a BP event, so no live opcode listing)
For each override, `read_function_props` shows **only** the event parameter(s) as a frame var (written once by the event entry) + a local copy (read), with **no additional computed/temp property and no MAGIC_TYPE reference** — consistent with a direct param-pass (apply/display), i.e. a **pure relay**. Script sizes: `MagicType3DotNpc` 54 B (`SetHp`,`pTarget`), `MagicType3DamageEvent` 72 B (`SkillID`,`Stun`,`TimeDamage`), `MagicType4DamageEvent` 108 B (`Duration`,`Speed`,`Stun`,`Type`,`SkillID`), `MagicType3DamageRemoveEvent` 54 B, `MagicType4DamageRemoveEvent` 72 B (`IsDisabled`,`Type`,`SkillID`), `OnDamegeSkill` 54 B (`IsUnlockValue`,`SkillID`). **No param (`SetHp`/`Duration`/`Speed`/`TimeDamage`) gains an intermediate computed property before use.** Caveat: an *inline* constant op (e.g. `SetHp*2` passed straight to a call, no temp) can't be excluded from props alone; ruling that out needs the static kismet exporter. Classification: **pure relay** (param-pass), high confidence.

## Follow-up 2 — the other stub sites (exp / death / regen): BP override + what it receives
- **Experience on a kill:** `ExpChange*`/`RecvUserExpServer` compute nothing client-side (native partial/stub). The s2c path `ChangeExpClinet` raises **BP `OnChangeExpClinet`** (`0x7FEF3E789000`, bytecode **36 B**) which receives **`iExpValue:Int64`** — the already-computed exp amount, applied/displayed. So the exp amount is server-computed and delivered as a param. (`UpdateExpClinet` sets the value; blockers R3-09.)
- **Death penalty:** `ExpLoseMMOObjectNative` (MMO_Native_Player, **0 script**, native/server — the amount is the % of level MaxExp measured live, 4.00 % sample). **BP `OnDeathNative`** (`0x7FEF3E784000`, bytecode **54 B**) receives **`pAttacker:object` + `DamegeHigger:object`** (the killer refs) for the death UI — **no penalty arithmetic in the BP**.
- **Regeneration tick:** the amount is native `HPTimeChange` (exec thunk native `0x14553F480`, verified by peer). It has **no static xref** (not called by any native code directly) ⇒ the tick is **dispatched via a Blueprint timer / ProcessEvent**, not a native caller. Consistent with the observed **standing MP regen ~every 5 s** (observation-offline §7.3). The exact `SetTimer` node (interval source) is a BP-graph detail → static-exporter follow-up; the interval itself is the §7.3 observation (~5 s).

**O-4 (fsd) status: RESOLVED** — the type-3/4/5 effect arithmetic, monster→player damage, exp-on-kill, and death-penalty amounts are server-side; the client holds native stubs + thin BP apply-relays only. Numbers are observation-only.
