# P11-020 (was P9-185 / W3-RE-1): the ROW Assistant start path has no client-side zone check

**Question.** In the Death Valley centre zone the ROW Assistant cannot be started
(PN 9.5.0). Does the client's start path or start button check an area/zone before
it sends the start (a volume, an area value, a radius), or does it leave the
refusal to the server?

**Answer: the client leaves it to the server.** The entire client start path was
traced on the live build 3794 (== the 2026-12-23 binary). The only client-side
refusal in the path is the R.O.W.A remaining-time gate. There is **no**
area / zone / volume / radius / map-id check anywhere in it.

## The start path (native + Blueprint, traced end to end)

Start button → widget → component → native → server RPC:

1. **`AutomaticAttack_C` (widget, `/Game/MMO/Blueprints/UserInterface/AutomaticAttack/AutomaticAttack`)**
   - `StartHelperUIEvent(IsNewStart: bool, ErrorMessage: str, NewMode: FMMOPlayerHelperStartMode)`
     writes its params into the ubergraph persistent frame and runs the ubergraph.
   - `ExecuteUbergraph_AutomaticAttack` calls only `ServerGetStatus`, `AA_TryStartViaMain`,
     `AA_ErrorText`, `ChangeStartButtonStatus`, and the range-option setters
     (`"0 M".."60 M"` are the auto-attack **range** options, not a location test).
     No distance/overlap/zone node.
   - `AA_TryStartViaMain` → `ExecuteEventByName(Automatic_Main_C, "AM_TryStart")`.

2. **`Automatic_Main_C.AM_TryStart`** — the actual start gate. Decoded condition:

   ```
   gate = AM_RowaKnown AND (AM_RowaMinutes == 0) AND (NOT AM_RowaRunning)
   if (gate)  -> LocalAddLogWidget("You have no R.O.W.A time remaining.")   // refuse, no send
   else       -> Start_Button -> ExecuteEventByName(AutomaticAttack_C, "StartGenieButton")  // proceed
   ```

   The only three variables in the gate are `AM_RowaRunning`, `AM_RowaMinutes`,
   `AM_RowaKnown` — all ROWA time/state; none is a location, area, volume, radius
   or map id. The only refusal string in the whole path is
   `"You have no R.O.W.A time remaining."`. (The ubergraph also carries the
   `<RowMainText>ROWA</> <RowMainText1>{1}m left</>` time banner — the live source
   of the "{1}m left" format, cf. P9-183.)

3. **`CharacterHelperComponent_C`** (`/Game/MMO/AdvancedHelperSystem/CharacterHelperComponent`):
   `StartHelperBP` / `OnStartHelper` → `ExecuteUbergraph_CharacterHelperComponent`,
   whose start branch calls `StartHelper` (native), `SetHelperSetting`,
   `MMOAttackBegin`, `SkillClinetBegin`, `GetSocialComponent`, `ResetTarget`.
   `K2_GetActorLocation` appears only for target/party-frame assignment, not a gate.
   No zone/area check and no refusal string.

4. **Native `CharacterHelperSystem`** (UFunction class, exec thunks resolved live, image-relative):
   - `StartHelper` exec thunk `0x1455C3560` reads one bool and calls impl
     `0x145753C10` (→ `jmp FUN_145559E10`), which is a bare native→BP forwarder
     (`ProcessEvent` at vtable `+0x250`) — no logic, no gate.
   - `StartHelperServer` exec thunk `0x1455C3840` reads one bool and calls the
     net-send impl at vtable `+0x540` — this is the c2s send, unconditional.
   - `TownForce` is an empty ICF stub `0x1412B8B10` in this build (confirmed again),
     so the "town rule" is **not** enforced through it client-side.

## Conclusion for the build

The client sends `Server_StartHelper*` from any location once the ROWA-time gate
passes; it performs no area/zone/volume/radius test. The Death Valley centre-zone
refusal is therefore a **server-side** rule. Build note (server): refuse the start
RPC in the restricted zone/area and return the refusal (the client has no bespoke
"you can't start here" text — it would surface through the generic helper error/log
path). Guessed only: the exact server volume/area definition for the Death Valley
centre (not in the client).

Source order: BP kismet (cue4parse-export, live-build paks + 1701 usmap) for the
Blueprint graphs; live ue5cedumper (`read_function_code`) to resolve the native
exec-thunk entries; Ghidra for the native forwarder bodies on the 2026-12-23 binary.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
