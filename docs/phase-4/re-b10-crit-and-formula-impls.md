# B10 crit table (real values) + combat/crafting formula impl map (2026-12-23)

Static Ghidra pass off the live-harvested code_addrs (re-native-code-addrs-20261223.md),
cross-read with live memory on trial-17 pid 28084. The reflected native functions are
`exec<Name>` thunks; most **direct-call** the real C++ impl (resolvable in Ghidra), a few call
it **virtually** via the pawn vtable (need the vtable, deferred).

## B10 — getCriticalSkillMultiplierWithGearScore  [verified, with real values]
Thunk 0x1455C9BC0 → impl `FUN_1457d9d60(int gearScore)`. The impl is a **6-bracket gear-score
table** returning a float multiplier, gated by an enable byte; default (no match) = **1.0f**.
Live values read from the globals (module+0xC0B76xx) on the running client:

| gear score | crit-skill multiplier |
|---|---|
| ≤ 3499 | **0.5** |
| 3500 – 3999 | **0.6** |
| 4000 – 4299 | **0.7** |
| 4300 – 4599 | **0.8** |
| 4600 – 4899 | **0.9** |
| ≥ 4900 | **1.0** |

So critical **skill** damage is scaled down for low gear score (×0.5 at GS≤3499), reaching full
×1.0 only at GS≥4900. Enable flag @ 0x14c0b7602 (live=1); multipliers (float) @ 0x14c0b7604/
760c/7618/7624/7630/763c; bounds (int) interleaved @ 0x14c0b7608..0x14c0b7644. These globals are
filled at load (the "which DataTable fills them" writer-xref is still open — analysis running);
the **values above are the live runtime table**, which is what the server needs.

## Formula impl map (thunk → real body)
`read_function_code` gave the thunk code_addr; the thunk's direct call names the real impl:

| reflected fn | thunk | real impl | for |
|---|---|---|---|
| getFinalEarnExpByCrafting | 0x1455CA5D0 | **FUN_14585e290**(nExp, premium, external, skill, server, rune) | C7 craft XP |
| GetACDamage | 0x145573880 | **FUN_145816dd0**(a, b) | B5 basic-attack/AC damage |
| getCriticalSkillMultiplierWithGearScore | 0x1455C9BC0 | FUN_1457d9d60 (done, above) | B10 |

Virtual (thunk → `vtable+off`, need the MMO_Native_Player vtable, deferred — no live pawn
instance was resolvable this session):
* `CanAttack` 0x14555EE00 → vtable+0xFF0 (SK-3 blind/stun gate — K281 lives here)
* `Client_CraftingProcessSpeedChange` 0x145564F50 → vtable+0xFA8 (writes +0xACA)
* `SkillRangeDebugClient` 0x1455BFF10 → vtable+0xF20

The remaining combat impls (GetMagicDamage, GetDamageNpcToPlayer, ApplyTargetDamageServerNative,
the getFinal* family, the Exec* skill/buff/proc set) resolve the same way — decompile the
thunk at the harvested code_addr, follow its direct call (or vtable offset) to the body. Those
decompiles continue; this doc records the method, the B10 answer, and the first two impl
addresses.

Evidence: Ghidra decompiles at the listed addresses; live global read on trial-17 pid 28084.
RVAs + gear-score numbers are game data; no network addresses / player data / keys.
