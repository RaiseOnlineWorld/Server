# RE-BATCH — live-reflection worklist for the next client-up session (2026-12-27)

These RE-BATCH rows are native-base **reflected UFunctions** (or computed-pointer globals): their params are
NOT in the BP dumps or the SDK property list, but they resolve cheaply from the **live client** via
ue5cedumper. Method per RPC: `read_search_objects <name>` → the UFunction object → **`read_function_props`**
(returns the reflected param FProperties with types/enums; for arrays the inner element type). Do these the
next time the game client is running.

## Native-reflected RPC params
- **Party (G8):** `ClientPartyListTarget`, `ServerPartyListTarget`, `Client_UpdateAcceptedListTarget`
  (resolve `Level` — is it an FText? + field widths), `Server_PartyLeaderGetRoll` (which s2c record carries
  the roll result), `PartyLootNotification` (`Slot` = loot-box slot vs inventory slot), `autoParty`
  (params / none). Owner: ModularPlayerCharacter_C / the MMO_Native_Player base.
- **Combat / monster (G6/G7):** `ClinetMonsterLocation` (both params), `Client_UpdateSkillCooldownReduceOrAdd`
  (what sends it + the unit of `Amount`).
- **Chat / message (G9):** `GlobalMessageClinet` (`MessageLog` FText + how carried), `ChatWhoResponse`
  (trigger + the request), `ClientWasKicked` / `ClientReturnToMainMenuWithTextReason` (the FText params,
  P9-504), `ClinetSendUserStatusUpdate` sender side (On-receiver already resolved: Id/UserStatus/
  UserStatusBehaviour, [[re-g9-chat-message-rpcs]]).
- **Market / river (G11):** `ServerPlayerRocoItem` (`ItemNum` + what the coin gives, K210(5)),
  `Server_PossesRiverSlot` / `Client_PossesRiverMessage` (params, P9-510).
- **Lucky (G3/G4):** `Server_LuckyDrawClose` (`IsRollAndClose`), `Server_LuckyDrawSession` (`LuckySessionID`
  type, `LuckyDrawID` meaning), and the spin-start c2s. On `SocialSystemNativeComponet` (also Ghidra-reachable
  by name-string xref — see the Ghidra worklist).
- **Zone (G5):** `UpdateZoneBonusByZoneID` (`eBonusType` enum, `iBonusRate` unit).

## Global read
- **P8-N4-2:** module-base **`0x14BEEB514`** (premium ActiveServer). It has NO static xref (accessed via a
  computed pointer / indexed table), so catch it live: read its value, then value-scan / `read_find_refs`
  while changing the `/servers` selection; compare with `MMOInstance.ServerId`; answer whether it takes the
  `/servers` id or stays `1`.

## Zone-TCP s2c opcode → handler mapping (runtime) — P9-540/541 + G7 0x81
The 12-23 zone-TCP s2c dispatch could NOT be pinned statically: the handlers show only `.pdata`/`.xdata`
xrefs (no code-referenced jump table), the old `MMOClient_ZoneDispatcher @0x14563E780` shifted to an
unrelated stub, and no older build (12-04/12-17) is in the Ghidra project to lift a byte-pattern from. So the
dispatch is **virtualized (Themida) or built at runtime** → map these at the live client:
- **`tcp:0x8f/0xd0`** and **`tcp:0x3f/0x46`** (P9-540/541, the two new 128 B records): breakpoint the
  zone-TCP recv/dispatch, trigger each, read the handler + its field parse. Field readers are known:
  `FUN_14168b370` = FByteProperty (u8), `FUN_14168b8f0` = FIntProperty (i32) — so the parse is a sequence of
  byte/int fields off those calls.
- **`tcp:0x81`** magic_trigger (G7): read the sub-dispatch on `payload[1]` and the `trigger_clear_type` /
  `trigger_exec_type` enum values.
Method: client up → HW breakpoint on the recv dispatch (or read the runtime dispatch table), send/receive
each opcode, capture the handler address + deserialized fields.

Note: the skill-damage residuals (P9-029) are already confirmed server-side (client applicator stubbed); the
above are client-side param shapes only, not damage math.
