# Matrix-86 group — SocialSystemComponent_C leftovers (s2c result detail)

Build 3794 / 17.x. Static RE only, file-based. Sources: the `SocialSystemComponent_C` BP Kismet
bytecode dump (CUE4Parse, `ssc-kismet.jsonl`, function `ExecuteUbergraph_SocialSystemComponent` =
2082 top-level statements + the `On<Name>` stubs), the build-17 SDK header
(`RiseOnline-Win64-Shipping_SDK-Ingame_17.h`), the committed UE object-dump JSONL
(`docs/RiseOnline-Win64-Shipping-dump-*.jsonl`, `kind:"enum"` records), and the committed locres dump
(`GamePlayLocalization` en/tr/de/es/fr/ko/ru). No Ghidra / ue5cedumper / live client used this pass.

This resolves the four follow-ups left open by `re-matrix86-g-socialsystemcomponent.md`:
1. the `OnLuckyDrawResult` (`Client_LuckyDrawResult`) enum-case set,
2. `LuckyDrawResultType` member names + values,
3. the `#67 Client_LuckyDrawRollingResult` `Status` meaning,
4. the clan result-code texts (`#65 Client_ClanNameChangeResult`, `#71 Client_UpdateClanNoticeError`).

## Method note — why some branch targets are reported as offsets, not bodies

Every `On<Name>` handler in `SocialSystemComponent_C` is a thin stub: it copies its params into the
ubergraph persistent-frame vars (`EX_LetValueOnPersistentFrame`) and calls
`ExecuteUbergraph_SocialSystemComponent` with an `EX_IntConst` **entry byte-offset**. Branches inside
the ubergraph are `EX_Jump` / `EX_JumpIfNot` carrying a `CodeOffset` = **serialized ScriptData byte
offset** (also echoed in `ObjectPath` as `...ExecuteUbergraph_SocialSystemComponent[<offset>]`).

The dump's parallel `offsets` array is **all-null** for this function, and the UE5.8 serialized
`KismetPropertyPointer` is variable-length (field-path), so a byte-exact offset→statement-index map
could **not** be reconstructed from this JSONL alone (a size model calibrated against the 152 known
jump targets reproduced <10 % of them). Statements are therefore cited by **dump statement index**
`[i]` (index order == serialization order == ascending offset) and by the branch's **target offset**.
Where a case body could not be pinned to a statement, it is flagged and the exact resolution named
(CUE4Parse `ReadScriptData` offset positions, or a live/Ghidra pass).

Entry offsets observed (all into `ExecuteUbergraph_SocialSystemComponent`):
`OnLuckyDrawResult`→**72536**, `OnLuckyDrawInterplayResult`→70877, `OnLuckyDrawRollingResult`→70726,
`OnSetLuckyDrawDetails`→72445, `HideLuckyDrawWidgets`→72444, `StartLuckyDrawEvent`→72535,
`EndLuckyDrawEvent`→72534, `DisableRegistirationLuckyDrawEvent`→72529,
`OnClanNameChangeResult`→47904, `OnUpdateClanNoticeError`→58916, `OnUpdateClanNoticeText`→35864.

---

## Q1 — `OnLuckyDrawResult` (`Client_LuckyDrawResult`) case set

**OBSERVED (stub, `ssc-kismet.jsonl` func `OnLuckyDrawResult`):** copies `resultType` →
persistent-frame var `K2Node_Event_resultType` (`EnumProperty`, `ElementSize 1`,
`Enum = LuckyDrawResultType`), then `EX_LocalFinalFunction ExecuteUbergraph_SocialSystemComponent(72536)`.

**OBSERVED (the `resultType` switch).** `K2Node_Event_resultType` is read in exactly **three** ubergraph
statements — dump indices `[2062] [2064] [2066]` — a compiled `K2Node_SwitchEnum`: each is
`EX_LetBool K2Node_SwitchEnum_CmpSuccess_3 = NotEqual_ByteByte(resultType, <const>)` followed by
`EX_JumpIfNot(<target>)` (jump taken when `resultType == const`). The three cases are:

| enum value | member (see Q2) | branch target offset |
|---|---|---|
| **11** | `EventStarted` | 70862 |
| **12** | `EventEnded` | 70847 |
| **13** | `EventRegistirationDisabled` | 70832 |

Default (no match) falls through to `[2068]…[2078]`: a UI-widget refresh —
`UIHelperFunctions::GetExampleLayout` → `GetorCreateCachedWidget` → `EX_ObjToInterfaceCast` to
`BI_UIEventsInterface_C` → an interface call, then `EX_Jump 72672`. There is **no 4th case and no
other read of `resultType`** anywhere in the 2082-statement ubergraph.

**OBSERVED — the three case targets land in the shared lucky-draw dispatch region.** 70832 / 70847 /
70862 sit inside the 70726–70877 block that is also entered by `OnLuckyDrawRollingResult` (70726) and
`OnLuckyDrawInterplayResult` (70877). The lucky-draw UI driven by this component (string consts in the
region) is three widgets: `WBP_LuckyDraw_Wnd_Details_C`, `WBP_LuckyDraw_Wnd_Maximize_C`,
`WBP_SpinBoard_C`.

**OBSERVED — a standalone registration-disabled notice exists:** `[2057]`
`EX_LocalVirtualFunction ReceiveSystemMessage(byte 6, "Lucky Draw registration disabled! Please wait
for draw!", int 0)` (channel byte `6`). This is the only lucky-draw `ReceiveSystemMessage` outside the
Interplay message block, and it matches `EventRegistirationDisabled`.

**OBSERVED — Result ≠ Interplay.** The "Lucky Draw join has …" log lines (`succeeded / Not enough gold
/ Event Not Active Yet / …`, indices `[2035]…[2053]`) belong to the **Interplay** switch
(`K2Node_Event_InterplayResult` over bytes {0,1,2,3,4,5,6,7,8,10,14,15,16}, indices `[2008]…[2033]`),
i.e. `#66`, not to `Client_LuckyDrawResult`.

**INFERRED (naming + offset adjacency, not byte-proven):** cases 11/12/13 are the lucky-draw event
**lifecycle** UI transitions — the BP exposes sibling members `StartLuckyDrawEvent` (72535),
`EndLuckyDrawEvent` (72534), `DisableRegistirationLuckyDrawEvent` (72529) whose names map 1:1 onto
`EventStarted` / `EventEnded` / `EventRegistirationDisabled`. (These sibling entry offsets differ from
the switch targets, so this is a naming/behaviour correspondence, not code identity.) The exact
per-case widget call sequence at 70862 / 70847 / 70832 needs the serialized ScriptData offset
positions (null here) or a live/Ghidra pass to pin the statements.

**Matrix record:** receiver = owning connection (NetClient on the player's own SocialSystemComponent);
trigger = server's lucky-draw event state change (started / ended / registration-closed). Branch value
set = **{11, 12, 13}** + default widget-refresh. Not structurally never_sent.

---

## Q2 — `LuckyDrawResultType` members + values

**Not in the SDK header** (`grep LuckyDrawResultType` on `RiseOnline-Win64-Shipping_SDK-Ingame_17.h` is
empty — it is a user-defined BP enum). **OBSERVED** from the committed object-dump JSONL
(`kind:"enum"`, `path //Script/RiseOnline/LuckyDrawResultType`; identical across the 2026-12-04 and
2026-12-23/25 Ingame_17/1701 dumps) and corroborated by the `EnumProperty.Enum = LuckyDrawResultType`
on `K2Node_Event_resultType` / `K2Node_Event_InterplayResult`:

| value | member | | value | member |
|---|---|---|---|---|
| 0 | `Unknown` | | 10 | `Success` |
| 1 | `InvalidItem` | | 11 | `EventStarted` |
| 2 | `InvalidItemAmount` | | 12 | `EventEnded` |
| 3 | `InvalidCharacterStatus` | | 13 | `EventRegistirationDisabled` |
| 4 | `InvalidRegisterCooldown` | | 14 | `PlayerWalletNotRegistered` |
| 5 | `AlreadyMaximumTicketBuyed` | | 15 | `LuckyProcessError` |
| 6 | `EventRegisterLimitIsFull` | | 16 | `RegistrationError` |
| 7 | `EventNotActive` | | 17 | `LuckyDrawResultType_MAX` |
| 8 | `NotEnoughCoins` | | | |

Note the gap: **value 9 is unassigned** (10 = `Success`, as prior work recorded). The spelling
`EventRegistirationDisabled` is verbatim from the enum. Split of the enum across the two handlers:
`Client_LuckyDrawResult` switches the **lifecycle** subset {11,12,13}; `Client_LuckyDrawInterplayResult`
(#66) switches the **participate-result** subset {0,1,2,3,4,5,6,7,8,10,14,15,16}.

---

## Q3 — `#67 Client_LuckyDrawRollingResult` `Status`

**OBSERVED (SDK header).** `struct LuckyDrawRollResult { int32_t Status; /*0x0000 IntProperty*/ …
TArray<LuckyDrawParticipantInfo> winnerList; TArray<LuckyDrawParticipateItemGroupInfo> rewardList; };`
`Status` is a **bare `int32` (IntProperty)** — there is **no enum** for it. `grep` for any
`Roll`/`Rolling` status enum in the SDK header returns nothing.

**OBSERVED (BP).** The `OnLuckyDrawRollingResult` stub stores `rollingResult` →
`K2Node_Event_rollingResult` (`StructProperty`) and enters the ubergraph at offset **70726**.

**OBSERVED — the client never reads it.** `K2Node_Event_rollingResult` occurs **0 times** in the
2082-statement ubergraph; likewise `winnerList`, `rewardList`, and the `LuckyDrawRollResult` struct
member `Status` are never accessed. (The only `*Roll*` hit is `K2Node_Event_RollerName` at `[1042]`, an
unrelated dice-roll event var.) So **`OnLuckyDrawRollingResult` has no client-side branch on `Status`**
— the struct is received into the persistent frame but not consumed by the BP graph; the handler is
effectively a placeholder / no-op on this build.

**Conclusion:** the `Status` cases **cannot be enumerated from the client** — its code set is
server-defined. What would settle it: the server source/config, a live capture of a real draw
(`Status` values on the wire), or Ghidra on the native emitter of `Client_LuckyDrawRollingResult`.
The matrix record for `#67` should therefore read: `Status` = int32, meaning not client-decodable
(no handler switch); winner/reward lists are carried but not rendered by the current BP.

---

## Q4 — clan result-code texts (`#65` name-change, `#71` notice-error)

**Headline finding: these are BP-inline English `StringConst`s, NOT locres.** Both switches feed
hardcoded literals to `AddLogWindowLog` (chat/log window). The exact messages are **absent from
`GamePlayLocalization`** (verified against the committed locres dump, which *does* contain
GamePlayLocalization en/tr/de/es/fr/ko/ru); the inline `EX_TextConst` wrapper keys
(e.g. `5D110B68427A2FEA22B0A59EECB884FB`) are not locres entries either. GamePlayLocalization carries
only clan **UI labels / generic leader messages** (`CLAN NAME`, `Change Clan Name`,
`Changing clan name costs <rftsWidgetError>{1}</>.`, `Write your new announcement!`,
`You are not the clan leader!`, …) — none of the result-code lines below. So the code→text binding
comes from the **BP switch**, decoded here.

### `#71 Client_UpdateClanNoticeError` — `errCode` (ByteProperty) — FULLY OBSERVED

Stub: `errCode` → `K2Node_Event_errCode` (`ByteProperty`), entry 58916. At `[1711]` it is copied into
`Temp_byte_Variable_4`; `[1712]` is `AddLogWindowLog( EX_SwitchValue(index=Temp_byte_Variable_4) )`
with these case→string bindings (the strings are `EX_Let` into `Temp_string_Variable_26..29` at
`[1707]…[1710]`):

| errCode | text logged |
|---|---|
| **0** | `""` (empty — no line) |
| **1** | `There are unacceptable characters in the text!` |
| **2** | `You must be a clan leader to change the announcement.` |
| **3** | `You have entered an announcement that is the same as the active announcement.` |
| default | `K2Node_Select_Default_3` (the SwitchValue's computed default local) |

This is a direct `EX_SwitchValue` read — **OBSERVED**, no inference. Note the handler covers
**{0,1,2,3}**, i.e. more than the `{0,1}` the prior doc inferred; update the `#71` record accordingly.
(The paired success path `OnUpdateClanNoticeText` logs `Clan announcement updated : {newtext}`, `[1083]`.)

### `#65 Client_ClanNameChangeResult` — `iResultCode` (IntProperty)

Stub: `iResultCode`/`NewClanName`/`UsedCouponSlot` → `K2Node_Event_iResultCode_2` /
`K2Node_Event_NewClanName` / `K2Node_Event_UsedCouponSlot_1`, entry 47904.

**OBSERVED — switch (`K2Node_SwitchInteger`, indices `[1395]…[1404]`)** on `K2Node_Event_iResultCode_2`
over **{0,1,2,3,4}**:
- `[1395-1396]` `iResultCode == 0` → `EX_PopExecutionFlow` → **success, no log** (matches 0=success).
- `[1398]` `==1` → jump 48802; `[1400]` `==2` → 48705; `[1402]` `==3` → 48622; `[1404]` `==4` → 48140.
- fall-through default `[1405]…[1417]`: builds `KismetTextLibrary::Format("Clan name change error
  ({err})")` with `err = iResultCode`, then `AddLogWindowLog`.

**OBSERVED — the message-body pool** (four `AddLogWindowLog` sites, each + `EX_PopExecutionFlow`):

| statement | text |
|---|---|
| `[1414]` (also the fall-through default) | `Clan name change error ({err})` (generic; embeds the numeric code) |
| `[1418]` | `This clan name is already using.` |
| `[1420]` | `This clan is not exists. Please Re-login game.` |
| `[1422]` | `The clan name length must be in range 4 - 25 characters!` |

**INFERRED — code→text binding (from jump-offset ordering; not byte-proven).** The four forward jump
targets, ascending, are `48140 < 48622 < 48705 < 48802` = cases `4 < 3 < 2 < 1`; the four bodies,
ascending by offset (= index order), are `[1414] < [1418] < [1420] < [1422]`. The smallest target
(48140) must be the statement immediately after the switch, which is the default/format body `[1414]`.
Pairing ascending targets to ascending bodies yields:

| iResultCode | inferred text |
|---|---|
| 0 | success (no log) — **OBSERVED** |
| 1 | `The clan name length must be in range 4 - 25 characters!` |
| 2 | `This clan is not exists. Please Re-login game.` |
| 3 | `This clan name is already using.` |
| 4 | `Clan name change error ({err})` (generic / other) |

The **pool and the switch are OBSERVED**; the specific 1→/2→/3→/4→ rows are **INFERRED** from
monotonic jump-offset ordering anchored on "default body = smallest forward target." Proving the exact
binding needs the serialized ScriptData offsets (null in this dump), or a live/Ghidra pass that reads
the four case-body offsets directly. (For reference, the parallel character-name path logs
`User name change error ({err})` / `This username is already using.`, `[1180]`/`[1184]`.)

---

## Status / what to carry into the matrix

- **#65** — switch `{0,1,2,3,4}` OBSERVED (0 = success, no text). Error texts are **BP-inline strings**
  (not locres): pool OBSERVED; per-code 1–4 binding INFERRED (ordering) — one cheap live/Ghidra read
  of offsets 48140/48622/48705/48802 would make it byte-proven.
- **#67** — `LuckyDrawRollResult.Status` is a bare `int32`, **no enum**, and **no client branch** (the
  struct is never read in the ubergraph). Status semantics are server-only; not client-decodable.
- **#71** — `errCode` switch **{0,1,2,3}** FULLY OBSERVED (direct `EX_SwitchValue`), texts BP-inline;
  the prior `{0,1}` should be widened to `{0,1,2,3}`.
- **Q1 / `Client_LuckyDrawResult`** — `resultType` switch is exactly **{11 EventStarted, 12 EventEnded,
  13 EventRegistirationDisabled}** + default widget refresh; targets land in the shared 70726–70877
  lucky-draw region; per-case widget calls need the offset positions.
- **Q2** — `LuckyDrawResultType` 17 members table above (value 9 unused), from the object-dump enum
  record (not the SDK header).

No IPs, heap/runtime addresses, pids, or character names appear in this doc by design; all addresses
quoted are ubergraph serialized byte-offsets and enum values.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
