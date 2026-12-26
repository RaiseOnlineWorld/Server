# P9-194 / P9-185 — TownForce + ROW Assistant rules (live, 2026-12-25)

G-P4-197 / G-P4-134. Live reflection on the running client + Ghidra. No player data.

## P9-194 — CharacterHelperComponent/System.TownForce  ✅ shape + mechanism
`TownForce` is a UFunction on **`CharacterHelperSystem`**, native code `0x1455C2070`. The
body is a **thin c2s RPC send thunk**: it bumps the per-connection RPC counter (`[param_2+0x20] += (…!=0)`)
then calls the net-send through the object's **vtable +0x538** (the generic reliable-RPC dispatch) — no
parameters. No direct caller (it is invoked via the UFunction/ProcessEvent from the client's death path, not a
static call site). ⇒ TownForce = a **parameterless c2s RPC** the client fires **on an assisted player's death**
to force the return to town. The trigger is the client's death handler checking the helper-running flag
(`MMO_Native_Player.IsPlayerHelper` @0x1050, P9-104); it was captured once, at the moment the player died while
the assistant ran (matches the catalog). Shape + mechanism RE'd; no recording needed for the wire form (it is
an empty reliable c2s call).

## P9-185 — ROW Assistant rules  ◑ settings RE'd; the two hardcoded rules are native
The assistant config is the struct **`CharacterHelperSettings`** (TableRowBase, live-read): HP/MP pot settings
(`HpPot_SkillID/Value/Checked`, `HpRecoveyPercent`, `MpPot_*`), attack mode (`RandomAttack/NormalAttack/
RAutoAttack_Cheked`, `AttackRange`, `TravelDistance`, `Select_MonsterNames`), auto behaviour (`Auto_RPR`,
**`Auto_Twon`** = auto-return-to-town, `Auto_DurabilityTwon`), party support (`GroupHpPercent`,
`GroupHpRecovery`, `GroupSupport`, `PartyAdd`), and the skill arrays (`AtackSkillNum`, `SupportSkillNum`,
`PartyStatSkillNum`, `PartyHpSkillNum`), `mClassType`, `IsPartyTarget`. The `CharacterHelperComponent_C`
ubergraph handles start/status/target/cast + reads the saved settings (`LoadGameFromSlot`), but **does NOT
carry the two rules** the row asks about (no-crafting-while-running; stop <50% HP on PvP maps).

**Resolution (2026-12-25).** The two rules are **not client-BP-decidable**:
- The whole client helper is the one asset `MMO/AdvancedHelperSystem/CharacterHelperComponent` (28-object
  kismet); it holds only start/status/target/cast + settings load — **no craft gate, no HP%/PvP-stop node**.
- `CharacterHelperSystem` (the class that owns `TownForce`) has **no `.uasset`** — it is a **native C++ class**,
  so any such rule would be in the EXE, not a Blueprint. The native class name is not a locatable C-string in
  `.rdata` (every "Helper" string in the image is engine-generic — AIBlueprintHelperLibrary, VTableHelper, …),
  so there is no cheap Ghidra anchor to its tick, and `TownForce` (0x1455C2070) is a 31-byte send thunk with no
  neighbouring HP/PvP logic.
- **"No crafting while the assistant runs"** is best read as a **by-design absence**, not a gate: the helper's
  native action set is attack / cast / pot / loot / town-return (the `CharacterHelperSettings` fields) — crafting
  is simply **not one of its actions**, so it never crafts; there is no "forbid craft" check to find.
- **"Stop at <50% HP on a PvP map"** is a **native-tick safety or a server rule**, not in the client BP. (The
  settings do carry an HP threshold — `HpRecoveyPercent` — for the pot/heal behaviour, but no PvP-map stop
  node.) Confirming the exact <50% gate needs either the native `CharacterHelperSystem` tick (no string anchor)
  or a live before/after test on our own server, and is better treated as **server-authoritative** over PvP
  state.
⇒ Settings struct RE'd; the two behavioural rules are **not in the client Blueprint** — one is by-design (no
craft action), the other is native-tick/server (no client-BP node, no cheap native anchor).

---
Rows: P9-194 RE'd (TownForce = empty c2s reliable RPC on CharacterHelperSystem, code 0x1455C2070, send via
vtable+0x538; fired on assisted-death to force town return). P9-185 settings RE'd (CharacterHelperSettings
struct) + the no-craft / <50%HP-PvP rules are NOT in the client BP (CharacterHelperComponent has no such node;
CharacterHelperSystem is native with no string anchor): "no-craft" = by-design absence (helper has no craft
action), "<50%HP-PvP-stop" = native-tick/server. Evidence: CharacterHelperComponent kismet (28 obj, no rule
nodes) + the asset list (only CharacterHelperComponent exists) + Ghidra string search (no CharacterHelperSystem
anchor) + TownForce decompile. Game data only; no player
data, no network addresses, no keys.
