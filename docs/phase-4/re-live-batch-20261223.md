# Live batch on trial-17 (2026-12-23) — C5, C6 eBonusType, P8-Q3 params, C7 code_addrs

Live reads on our own trial-17 server (client pid 28084, build 3794, in zone 7000), via
UE5CEDumper `read_class` / `read_function_code`. Code addresses are module-relative
(base 0x140000000), stable and 1:1 with the Ghidra image.

## C5 — clan bank TypeValue widths  [verified, resolves the contradiction]
`read_class` on all three RPCs (class `MMO_Native_Player`):
* `Server_ClanBankaIslem.Type` = **`EBankaServer`** (EnumProperty/ByteProperty). + `BankSlotIndex`:int32, `TargetSlot`:int32, `Amount`:int32.
* `Client_SendClanBankaIslem.Type` = **`EBankaServer`**. + BankSlotIndex, TargetSlot, `BankItem`:InventorySlotInfo(104), `TargetItem`:InventorySlotInfo(104).
* `Client_ClanBankaIslemResult`: `Type` = **`EBankaServer`**, `bSuccess`:bool, `Result` = **`EClanBankaPortalResult`**.

Enum widths (from the live enum values):
* **`EBankaServer`** = {BankaToInventory 0, BankaToBanka 1, InventoryToBanka 2} → max 2 → **2 bits**.
* **`EClanBankaPortalResult`** = 0..18 (Success..NotLockHolder) → **5 bits**.

**The catalog was right (EBankaServer, 2 bits); the re-c3-new-call-enums.md inference of
`EClanBankaPortalOp`/4 bits was WRONG** — EClanBankaPortalOp (0..8, 4 bits) is a different
enum and is NOT a parameter of these RPCs. Fix the catalog/doc: Type=EBankaServer/2b,
Result=EClanBankaPortalResult/5b.

## C6 — zone-bonus eBonusType  [verified]
`read_class` on `NativeGameMode.ServerActiveGameBonusEvent`,
`MMOOnlineBeaconClientServer.ServerUpdateZoneBonusByZoneID`, and
`.ServerRegisterActiveBonusEvent`: `eBonusType` = **`GMBonusEventTypes`** (all three) →
{NONE 0, EXPERIENCE 1, COIN 2, BATTLEPOINT 3, GATHERINGXP 4, CRAFTINGXP 5} → max 5 → **3 bits**.
`iBonusRate`:int32, `iMinuteDelay`:int32, `ZoneID`:int32. (Confirms the re-c6 candidate.)

## P8-Q3 — the four "missing" calls, resolved live
* **#9 `OnServerStartedVisualLogger`** = stock `//Script/Engine/PlayerController.OnServerStartedVisualLogger`, param `bIsLogging`:bool. Engine Visual Logger, **compiled out in Shipping (ENABLE_VISUAL_LOG=0) → no-op** (now verified as the engine function, not a game RPC).
* **#4 `RootMotionDebugClientPrintOnScreen`** = stock `//Script/Engine/Character.RootMotionDebugClientPrintOnScreen`, param `InString`:FString. Engine root-motion debug print, **no-op in Shipping**.
* **#2 `multiCastSetMovementMode`** — **not found** in 17.0.0 reflection; only the engine `CharacterMovementComponent.SetMovementMode`(NewMovementMode:EMovementMode byte, NewCustomMode:byte) exists, which is not a networked RPC. The game multicast wrapper is absent (stale name / BP-only).
* **#3 `DebugDrawCinet`** — **not found** by any spelling; no such reflected function in this build.

So of the nine, the debug/dev calls are engine-stock no-ops (#4, #9) or non-existent (#2, #3); the real ones remain PlayerMultiSetRotation (rotation), ahmedtest (dev dispatch), SkillRangeDebugClient (debug draw), bpf__* (BP carriers) — see re-p8q3.

## C7 — crafting native code_addrs (for the +0xACA/+0x12AA bodies)  [code anchored]
`read_function_code` gave the stable native addresses; decompiled in Ghidra:
* `Client_CraftingProcessSpeedChange` → **0x145564F50** — exec thunk: reads 1 byte (speedValue), calls `vtable+0xFA8`(byte). The +0xACA write (`m_CraftingProcessSpeedBonus`) is in the vtable+0xFA8 impl (the real OnCraftingProcessSpeedBonus event body).
* `getFinalEarnExpByCrafting` → **0x1455CA5D0** (craft-exp computation).
* `SkillRangeDebugClient` → **0x1455BFF10** — exec thunk: reads 3 params (SkillId, Range, Damage), calls `vtable+0xF20`(…). The debug draw is in the vtable+0xF20 impl.
* `OnCraftingProcessSpeedBonus` (BP event) has no native code_addr (ProcessEvent-dispatched).

**Remaining for the next live step / deeper Ghidra:** resolve the ModularPlayerCharacter_C
vtable entries +0xFA8 and +0xF20 to the impl addresses, decompile to confirm the +0xACA store
and the SkillRangeDebug draw; and the native +0x12AA (craft-exp byte) writer. Blind
(UserStatusBlind) and HasActivePremium are non-reflected native — no read_function_code; they
need a Ghidra string/vtable hunt.

Evidence: UE5CEDumper read_class / read_function_code on trial-17 pid 28084; Ghidra decompiles
at the listed code_addrs. No network addresses / player data / keys.
