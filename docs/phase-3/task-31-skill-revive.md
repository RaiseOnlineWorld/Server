# Task 31 — skill revive (magic type 5, kinds 3 & 4): full client flow

Static RE (Ghidra + pre-decoded BP node tables in `data/raw/bps/`) on the client, 2026-12-15. Placeholders for names; the user's character is "the observation Priest". Dumper is injected on the local-server client (pid live) so the few remaining micro-gaps can be closed with a live read — exact reads named at the end.

**Client-side authority note:** both `Regene` and `CanUseItem` tail-call the shared stub `0x140F30870` which is literally `return 1;` (server code folded out of the client — this also corrects an earlier mislabel of `0x140F30870` as "CanUseItem_Impl"). So on the client these RPCs always "succeed"; the real recovery-percent / stone-cost / Moral checks and the revive itself are **server-authoritative**. The client's job is the dialog, the accept/decline send, and replaying the server's revive records.

## RPCs (catalog + dump signatures)
| RPC | class / dir | signature | addr |
|---|---|---|---|
| `ClinetRegenePlayerWait` | MMOPlayerCharacter_C **s2c** | `(PlayerName: FString, SkillId: int)` | BP |
| `OnRegeneSkillWait` | MMO_Native_Player / MMOPlayerCharacter_C **s2c** | `(Killer: Object, SkillId: int)` | shared stub `0x1416C3720` (relay) |
| `DeadPlayerUpdateRecovery` | `BI_UIEventsInterface_C` (UI fan-out) | `(Name: FString, SkillId: int)` | BP interface event |
| `ServerRegeneSkillIsOkey` | MMOPlayerCharacter_C **c2s** | `(succes: bool)` | BP |
| `RegeneServer` | MMOPlayerCharacter_C **c2s** | `()` | BP |
| `Regene` | MMO_Native_Player **c2s** | `(regene_type: byte, MagicId: int) -> bool` | thunk `0x145559590` → stub `0x140F30870` (`return 1`) |
| `Server_ClientReviveReady` | MMO_Native_Player **c2s** | `()` | `0x145566E70` |
| `RespawnClient` | MMOPlayerCharacter_C **s2c** | `()` | BP |
| `RegeneWaitAcceptSkill` | MMOPlayerCharacter_C (local) | `()` | BP |

## 1. The offer (caster resurrects a dead player)
The dead player's client receives **s2c `ClinetRegenePlayerWait(PlayerName, SkillId)`** → `OnRegeneSkillWait(Killer, SkillId)` (relay stub) and the UI-interface broadcast **`DeadPlayerUpdateRecovery(Name, SkillId)`** fanned to every widget. `DeadPlayerDialog_C` consumes it: stores `SkillID`/`RecoverSkillID`, shows the offer text via `GetRegeneInfo()` ("*{PlayerName} is reviving you*"), and **enables the `RecoveriAccept` button** (`Get_RecoveriAccept_bIsEnabled`).
- **Parameters on the wire:** caster **`PlayerName` (FString)** + **`SkillId` (int)**. **No recovery-percent is sent** — the client derives the 50/75/99 % label from the skill/`MAGIC_TYPE5` row keyed by `SkillId` (the `Resurrect`/`Revive`/`Resurrection Scroll` rows).
- **Handler that opens the dialog:** `DeadPlayerDialog_C` (BP widget, `DialogPopup/DeadPlayerDialog`) via the `DeadPlayerUpdateRecovery` interface event.

## 2. The answer
From `DeadPlayerDialog_C`'s button bindings:
- **Accept** → `RecoveriAccept` button `OnButtonClicked` → **`ServerRegeneSkillIsOkey(succes = true)`** (a **dedicated c2s RPC**, not `Regene`). (`RegeneWaitAcceptSkill` is the local BP step that fires it.)
- **Decline / normal town respawn** → `reSpawnBtn` `onClick` → **`RegeneServer()`** (c2s, no params) — the plain respawn-at-town path, i.e. declining the skill-revive.
- So the accept/decline is the `ServerRegeneSkillIsOkey(bool)` / `RegeneServer()` pair, **not** `Regene` (Regene is the self/item path, §4).

## 3. The revive itself
On the server accepting, the dead client receives **s2c `RespawnClient()`** (the same in-place revive record Task 26 already sends) and HP/MP restore records (`GameLogsLogHpMpRecovery` logs the HP/MP gain). `Server_ClientReviveReady()` @0x145566E70 is the client→server "I'm ready / placed" ack. **Observers** receive the ordinary actor records — a `0x03` spawn/`0x09` state-delta bringing the actor back to the alive state plus the HP record — i.e. the revived player re-appears alive in place through the standard actor/HP channel, not a bespoke revive broadcast.

## 4. Self revive (kind 4, Resurrection Scroll, recovery 99)
Driven from the **same dead dialog** through the **item-recovery path** (`RecoveryIsInitItemRecovery` in `DeadPlayerDialog_C`): using the scroll fires **`Regene(regene_type, MagicId)`** (the native c2s @0x145559590; client body is the `return 1` stub, so it's server-validated) with the scroll's `MagicId` and a self `regene_type` byte. It is **not** a `0x19` cast-while-dead and **not** a plain inventory `ServerUseItem` — it goes through `Regene`. What comes back is the same **`RespawnClient()`** + HP/MP restore as §3.

## 5. Experience refund (`experience_recovery_percent`)
No dedicated client field for the exp percent on the revive wire. The recovery is surfaced client-side only through the **HP/MP recovery log** (`GameLogsLogHpMpRecovery` → combat-log line) and the dialog's `GetRegeneInfo` text; the exp restored is applied server-side and reflected when the client's exp value next updates (the normal exp record), not via a revive-specific exp record.

## 6. Dead-dialog interplay
If the player is revived (by a skill accept or otherwise) while the dead dialog is open, the dialog **closes on the alive-state transition**: `DeadPlayerDialog_C` tracks `IsAccepted?`/`isVisible?`/`isHide` and hides / `RemoveFromParent`s itself when `RespawnClient` / the revive state arrives. (The precise close node is gated by `IsAccepted?`.)

## Open micro-gaps → one live read each (game is up on local server)
The structural flow + RPCs + addresses above are static-solid. Two byte-level details live in BP kismet (`read_function_props` returns bytecode stats, not decoded constants, so these want the static kismet exporter or a one-shot invoke-trace):
1. **`regene_type` byte values** — the constant `Regene(regene_type, …)` uses for the self-scroll path (§4), and whether any accept path also calls `Regene`. Read: kismet of `MMOPlayerCharacter_C.RegeneWaitAcceptSkill` + the `DeadPlayerDialog_C` scroll/`RecoveryIsInitItemRecovery` call site.
2. **The exact dialog-close node** (§6). Read: kismet of `DeadPlayerDialog_C.ExecuteUbergraph_DeadPlayerDialog` around the `IsAccepted?`/`RespawnClient` path.
Everything else (the offer record + params, the accept/decline RPCs, the in-place revive record, the self-scroll Regene path, the exp/HP surfacing) is answered.

## Follow-up (micro-gaps), 2026-12-15 — live `read_function_props` on the local client
1. **Does any accept path call `Regene`? YES.** `MMOPlayerCharacter_C.RegeneWaitAcceptSkill` @0x7FEC3E35BB60 (the accept handler) calls **`Regene`** (`CallFunc_Regene_ReturnValue`), after reading the offered skill's `MAGIC_TYPE5` row via `GetMagic5TypeBP` (struct fields `NeedStone`, `UseItem`, `LimitedSlot`, slot ruins) and consuming the stone item (`RobItemItemID` / `LocalUseItem` / `LocalUseItemCount`) and `GiveItemCPPNewWithLog`. So **both** the accept-another-player path and the self-scroll go through `Regene(regene_type, MagicId)`; `ServerRegeneSkillIsOkey(bool)` is the dialog's button ack, and the actual request is `Regene`.
2. **`regene_type` exact byte value — still open; needs a kismet-bytecode decode.** The `regene_type` is an `EX_ByteConst` operand pushed to the `Regene` call. Live `read_function_props` returns the property/call **graph** (which functions and variables a BP function touches) but **not** operand constants, so it cannot surface the byte. `cue4parse-export`'s `GetExports` does not decode kismet either, and a `kismet` mode I prototyped could not be built — CUE4Parse's bytecode type (`ScriptBytecode`/`ReadScriptData` exist in `CUE4Parse.dll`) is not referenceable from the tool in this toolchain (the CLR type does not resolve / appears internal; the `net10.0` assembly also won't reflect under the local PS 5.1). **Route to close:** a CUE4Parse build with the kismet reader wired up, or a live breakpoint / invoke-trace reading `Regene`'s first argument on an actual accept vs self-scroll. Likely `regene_type` distinguishes accept-other (kind 3) from self-scroll (kind 4), but the literal values are not yet read.
3. **Dialog-close node — same blocker.** `ClinetRegenePlayerWait` @0x7FEC3E366700 is a thin 54-byte relay (forwards `PlayerName`+`SkillId` only; no close, no timer). The close lives in `DeadPlayerDialog_C`'s graph, gated by `IsAccepted?`/the alive transition (`RespawnClient`); the exact node needs the same kismet decode.
4. **Re-arming an offer → the last offer REPLACES the pending one (no queue).** The pending offer is held in **single instance variables** — `RegenePrestPlayer` (ObjectProperty = the caster) and `RecoveriSkillID`/`RecoverSkillID` (the skill id) — not a list. A second `ClinetRegenePlayerWait`/`OnRegeneSkillWait` overwrites them, so a new caster's offer supersedes the previous one.
5. **Expiry → server-timed (no client dialog timer found).** The offer path (`ClinetRegenePlayerWait`) has no `SetTimer`/delay; the offer simply persists in those instance variables until a revive/respawn/replacement. No client-side expiry countdown was found, so the server must time the offer out. (Flagged — a dialog-graph `SetTimer` would show in the kismet decode if one exists.)
