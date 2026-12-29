# Matrix-86 group — ModularPlayerCharacter_C records #46–#59 (second half)

Build 3794 (= 17.0.1). Static / file-based RE only. Sources:

- **BP Kismet (CUE4Parse)** dumps: `ModularPlayerCharacter-kismet.jsonl` (1042 funcs, incl.
  `ExecuteUbergraph_ModularPlayerCharacter`, 7269 top-level statements) and
  `mycharacter-kismet.jsonl` (the parent `MyCharacter_C` BP + its `ExecuteUbergraph_MyCharacter`).
- **Catalog UDP RPC registry** `catalog/udp/rpcs/modular_player_character_c.toml` (build 2026-12-23) —
  authoritative wire layout (param names/types/bits) already resolved there.
- **Catalog enums** `catalog/enums/rise/{trade_economy,character,item}.toml`.
- **Live-reflection** `docs/phase-9/re-live-reflection-rpc-params-20261227.md` (ue5cedumper read of
  the live client build 3794) — for the parent-class RPCs whose BP body is not in the dumps on disk.
- **Build-17 SDK header** `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h`.

**Scope note.** The class chain is
`ModularPlayerCharacter_C → MyCharacter_C → MMOPlayerCharacter_C → MMOCharacter_C → MMO_Native_Player`.
An RPC function's BP body (and its `On<Name>` handler + `ExecuteUbergraph` region) lives in the uasset of
the class that **declares** it. I have the Kismet dumps for `ModularPlayerCharacter_C` and `MyCharacter_C`
only. Records declared on `MMOPlayerCharacter_C` / `MMOCharacter_C` have **no dump on disk**, and the ones on
`MMO_Native_Player` are **native C++** (no bytecode). For those the wire layout is complete (catalog +
live reflection), but the handler branch logic needs the parent-class kismet dump or a Ghidra/live pass —
flagged per record below.

**OBSERVED vs INFERRED.** "OBSERVED" = read directly from a bytecode token (function + ubergraph statement
index cited, from `ExecuteUbergraph_ModularPlayerCharacter` unless noted `[MyChar …]`). "INFERRED" = derived
from the catalog `source`, the function/param names, or UE RPC semantics.

Token-index method: handler stubs do `EX_LetValueOnPersistentFrame <K2Node_*_param>` then
`ExecuteUbergraph(<offset>)`; the ubergraph is compiler-flattened and per-offset mapping is unreliable, so I
anchored each handler by searching for reads of its unique persistent-frame variable
(`K2Node_CustomEvent_<param>` / `K2Node_Event_<param>`) and read the statements that consume it.

---

## #46 `MultiCastWeponDisable` (s2c, NetReliable | NetMulticast, flags 0xC0040C0) — RESOLVED

Declared on **`ModularPlayerCharacter_C`** (in dump).

- **Param:** `IsDisable` **bool** — true disables (sheathes/hides) the pawn's weapons, false gives them back.
  The multicast carries the resulting flag, not a cause. *(OBSERVED: `MultiCastWeponDisable` stub —
  `EX_LetValueOnPersistentFrame` → persistent-frame bool `K2Node_CustomEvent_IsDisable_1`, assigned from
  param `IsDisable` (BoolProperty, `Parm`); stub then `ExecuteUbergraph(102302)`.)*
- **Receive/apply handler (client):** ubergraph region reached from offset 102302. At **stmt[504]**
  `EX_JumpIfNot(K2Node_CustomEvent_IsDisable_1)` guards a context chain **stmt[505..519]**; **stmt[505]** is
  `SilahCompenetLeft.HidingWeapon()` (`SilahCompenet_C` = the weapon component; "Silah" = weapon), the sibling
  right-hand weapon component following in the chain. *(OBSERVED.)* So on `IsDisable=true` the client calls
  `HidingWeapon()` on the pawn's weapon components; `false` takes the else path (re-show). **No switch — a
  one-bool apply.**
- **Broadcaster (server side):** BP event **`OnWeponDisable`** (also `ModularPlayerCharacter_C`, stub sets
  `K2Node_Event_IsDisable`, `ExecuteUbergraph(102326)`): ubergraph **stmt[3177]** is
  `EX_VirtualFunction "MultiCastWeponDisable"(K2Node_Event_IsDisable)` *(OBSERVED)* — i.e. when `OnWeponDisable`
  fires on the server, the server re-emits the multicast to all observers.
- **Receiver:** every observer of the pawn (NetMulticast).
- **Trigger:** INFERRED — a change of the pawn's weapons-disabled state (`MMO_Native_Player::m_bWeaponsDisabled`,
  a combat recalc term). The exact official send condition is unknown; catalog records **0** of 15 sessions
  carrying it (12 equipment changes included).
- **never_sent:** candidate — never captured; but the apply + broadcaster are both wired, so it is receivable.
  Evidence `docs/phase-9/re-g7-combat-rpcs.md`.

## #47 `Multi_PlayMontage` (s2c, NetMulticast, unreliable, flags 0xC004040) — RESOLVED

Declared on the parent **`MyCharacter_C`** (in `mycharacter-kismet.jsonl`).

- **Param:** `Montage` **`AnimMontage*`** (concrete class — refines the catalog's generic `object`).
  *(OBSERVED: `MyCharacter_C:Multi_PlayMontage` stub — persistent-frame `K2Node_CustomEvent_Montage`
  ObjectProperty, `PropertyClass = Class'AnimMontage'`; `ExecuteUbergraph_MyCharacter(2611)`.)*
- **Handler (client):** `[MyChar]` **stmt[101]** `IsValid(Montage)` gate → **stmt[103]**
  `EX_VirtualFunction "PlayAnimMontage"(Montage)` (return stored in `CallFunc_PlayAnimMontage_ReturnValue`),
  else branch **stmt[105]** `StopAnimMontage`. *(OBSERVED.)* So observers play the montage on the pawn.
- **No branch** (only the IsValid gate). **Receiver:** all observers. **Trigger:** INFERRED — a gameplay
  animation event; no body/capture gives the exact cause, **0** calls captured (R3-06). **never_sent:** candidate.

## #48 `Multi_PlaySound` (s2c, NetMulticast, unreliable, flags 0xC004040) — RESOLVED

Declared on the parent **`MyCharacter_C`**.

- **Param:** `Sound` **`SoundCue*`** (concrete class — refines catalog `object`). *(OBSERVED:
  `MyCharacter_C:Multi_PlaySound` stub — persistent-frame `K2Node_CustomEvent_Sound` ObjectProperty,
  `PropertyClass = Class'SoundCue'`; `ExecuteUbergraph_MyCharacter(2738)`.)*
- **Handler (client):** `[MyChar]` **stmt[107]** `Actor::K2_GetActorLocation`, **stmt[108]**
  `EX_CallMath GameplayStatics::PlaySoundAtLocation(Sound, <pawn location>)`. *(OBSERVED.)* Observers play the
  sound at the pawn's world location.
- **No branch.** **Receiver:** all observers. **Trigger:** INFERRED (sound event); **0** captured.
  **never_sent:** candidate.

## #49 `NationChangeTest` (s2c, NetMulticast, unreliable, flags 0xC004040) — RESOLVED

Declared on **`ModularPlayerCharacter_C`** (in dump).

- **Param:** `Nation` **u8** — a `ByteProperty` **without an enum** in the cooked BP (both the 2026-12-04 and
  17.0.0 cooks). 8 bits on the wire. *(OBSERVED: stub `K2Node_CustomEvent_nation` ByteProperty, `Enum: null`;
  `ExecuteUbergraph(163436)`.)*
- **Handler (client):** region at offset 163436. **stmt[5513]** `KismetNodeHelperLibrary::GetValidValue(nation)`
  → `CallFunc_GetValidValue_ReturnValue_24`; **stmt[5514]** writes that into the instance field
  **`MMO_Native_Player::m_bNation`**; a `MMO_Native_Player::SetMorfSlider(...)` call sits in the same region
  (**stmt[5509]**) to refresh the body morph. *(OBSERVED.)* So the multicast sets the pawn's nation field on
  every observer and re-applies the appearance morph.
- **No switch** (a byte copy through `GetValidValue`). **Receiver:** all observers. **Trigger:** INFERRED — a
  nation change; the name ends `Test`, so this is a developer/test appearance multicast (no server send condition
  in any capture). **never_sent:** candidate.

## #50 `PartyLootNotification` (s2c, NetReliable | NetClient, flags 0xD0000C0) — wire RESOLVED, handler NEEDS PARENT DUMP

Declared on the parent **`MMOPlayerCharacter_C`** — **no kismet dump on disk**; not in the
`ModularPlayerCharacter_C` dump (confirmed by grep). Handler body not statically decodable from the available
files.

- **Params** *(OBSERVED via live reflection, build 3794,
  `re-live-reflection-rpc-params-20261227.md`: `PartyLootNotification(ItemId: int32, Count: int32,
  Name: FString, slot: int32)`):*
  - `ItemId` **i32** — the item looted in the party (unit item_id).
  - `Count` **i32** — how many pieces were looted.
  - `Name` **FString** — the party member who got the item.
  - `slot` **i32** — a plain index; whether it is a loot-box slot or an inventory slot is **OPEN**
    (RE-BATCH-2026-12-27b B9).
- **Handler/branch:** INFERRED — a NetClient data-push with no switch expected; it shows the party-loot notice
  (ties to `ELootErrorCodes::LootPartyNotification = 3`, `catalog/enums/rise/item.toml`). Exact widget call needs
  the `MMOPlayerCharacter_C` dump or a live pass.
- **Receiver:** the party member who should see the notice (NetClient, owning connection).
- **Trigger:** INFERRED — a party member loots an item and the server fans the notice to the party. Catalog:
  **0** calls in the official sessions, but the handler is wired → **not structurally never_sent**; `slot`
  ambiguity blocks a byte-exact build.

## #51 `RaceTest` (s2c, NetMulticast, unreliable, flags 0xC004040) — RESOLVED

Declared on **`ModularPlayerCharacter_C`** (in dump).

- **Param:** `Race` **u8** — a `ByteProperty` **without an enum** in the cooked BP. 8 bits. *(OBSERVED: stub
  `K2Node_CustomEvent_Race_2` ByteProperty `Enum: null`; `ExecuteUbergraph(163626)`.)*
- **Handler (client):** region at offset 163626. **stmt[5521]** `GetValidValue(Race)` →
  `CallFunc_GetValidValue_ReturnValue_26`; **stmt[5522]** writes it into the instance field
  **`MMO_Native_Player::m_bRace`**; the following statements (`IsValid` gate at stmt[5534], a `LetObj`
  mesh assignment, `LocalVirtualFunction` refresh calls) re-apply the race appearance. *(OBSERVED.)*
- **No switch** (byte copy). **Receiver:** all observers. **Trigger:** INFERRED — a race change; name ends
  `Test` → developer/test appearance multicast. **never_sent:** candidate (no capture).

## #52 `ReadyActivateClinetSend` (s2c, NetReliable | NetClient, flags 0x1020CC0) — NATIVE (needs Ghidra/live)

Declared on **`MMO_Native_Player`** (native C++). Its BP `On`-handler is **not** in the
`ModularPlayerCharacter_C` dump (grep for `OnReadyActivateClinetSend` is empty), so the handler is native /
on a class without a dump.

- **Param:** `TradeType` **enum `ETradeType`** (3 bits on the wire). Values *(OBSERVED
  `catalog/enums/rise/trade_economy.toml`)*: `Normal=0, PvP=1, Clan=2, Party=3, Dungeon=4`.
- **Branch (receiver action):** per catalog `source`, the pawn's `OnReadyActivateClinetSend` acts on
  **TradeType 1–3 (PvP / Clan / Party)** only; the `Normal`(0) player trade never uses it. INFERRED from the
  source (handler body is native).
- **Receiver:** the owning client — the player in the event trade (NetClient).
- **Trigger:** the "ready" step of the **event** trades (PvP, clan-PvP, party-versus, clan-dungeon windows that
  call `ServerTradeReady`), paired with that c2s. *(see `docs/phase-4/re-player-trade.md` T10-Q10-1.)*
- **never_sent:** only if the event-trade windows are disabled; otherwise receivable. Full branch bodies +
  per-case behaviour need a Ghidra pass on `MMO_Native_Player::ReadyActivateClinetSend_Impl`.

## #53 `ReadyDecideClinetSend` (s2c, NetReliable | NetClient, flags 0x1020CC0) — NATIVE (needs Ghidra/live)

Declared on **`MMO_Native_Player`** (native C++); `On`-handler not in the dump (native).

- **Params:**
  - `TypeValue` **u8** (client-facing name `Type`) — a `ByteProperty` **without an enum** in the cooked
    `MMOPlayerCharacter` (2026-12-04 and 17.0.0). Meaning of the sub-type codes is OPEN (native). *(status
    observed per catalog; width `docs/phase-4/enum-widths.md`.)*
  - `TradeType` **enum `ETradeType`** (3 bits) — same value set as #52.
- **Branch / receiver / trigger:** same as #52 — acts on TradeType 1–3 (event trades), owning client,
  "ready-decide" step of the event trade. INFERRED (native body). The `TypeValue` case meanings need Ghidra
  (`MMO_Native_Player::ReadyDecideClinetSend_Impl`).
- **never_sent:** only if event trades disabled.

## #54 `SendMyInfo` (s2c, NetReliable | NetClient, flags 0xD0000C0) — wire RESOLVED, handler NEEDS PARENT DUMP

Declared on the parent **`MMOCharacter_C`** — **no dump on disk**; not in the `ModularPlayerCharacter_C` dump.

- **Params** *(catalog, from the cooked signature + `enum-widths.md`; the live-read batch R3-11 found no Enum
  pointer on any param, so the byte quantities stay u8):*
  - `StatSta` / `StatStr` / `StatCha` / `StatDex` / `StatInt` — **u8** each, the player's STA / STR / CHA / DEX /
    INT (0..=255, character stat).
  - `exp` **FString** — the player's experience as text (StrProperty).
  - `MaxExp` **FString** — the level's maximum experience as text.
  - `StatPoint` **i32** — free stat points (0..=312).
- **Handler/branch:** INFERRED — a NetClient data-push filling the character stat/info panel; no switch expected.
  Exact widget call needs the `MMOCharacter_C` dump or a live pass.
- **Receiver:** the owning player (NetClient). **Trigger:** INFERRED — stat panel open / a stat change; no body
  or capture gives the exact cause, **0** captured. **never_sent:** candidate, but the handler is declared and
  wired → taken back by a capture/handler read.

## #55 `SendSkillPoint` (s2c, NetReliable | NetClient, flags 0xD4000C0) — wire RESOLVED, handler NEEDS PARENT DUMP

Declared on the parent **`MMOCharacter_C`** — no dump on disk.

- **Params:**
  - `SkillPoint` **array&lt;u8&gt;** — the skill points per category, one byte each. *(OBSERVED element type: the
    live-read batch R3-11 read `SkillPoint u8[]`.)*
  - `Class` **u8** — the player's class, **`EPlayerClass`** (applied client-side). *(OBSERVED: live-read R3-11
    found no Enum pointer on the ByteProperty param; the enum applies client-side.)* Values
    *(`catalog/enums/rise/character.toml`)*: Lunaskar 101–104, base classes `Warrior=105 … Paladin=112`,
    Protean 201–208+.
- **Handler/branch:** INFERRED — NetClient data-push filling the skill window per class; no switch expected.
  Needs the `MMOCharacter_C` dump / live for the widget call.
- **Receiver:** owning player. **Trigger:** INFERRED — skill window open / skill-point change; **0** captured.
  **never_sent:** candidate; handler wired.

## #56 `ServerPartyListTarget` (c2s, NetReliable | NetServer, flags 0xC2000C0) — wire RESOLVED, sender NEEDS PARENT DUMP

Declared on the parent **`MMOPlayerCharacter_C`** — no dump on disk. **c2s:** the client is the *sender*.

- **Params** *(OBSERVED via live reflection build 3794: `ServerPartyListTarget(Level: FText,
  PlayerName: FString, Texture: UObject*)`):*
  - `Texture` **UObject\*** — the portrait texture of the row (an asset object).
  - `Level` **FText** — the level shown in the row, as text (**not** an int). The FText history type the client
    sends is **not known** (a number text from `Conv_IntToText` would not be a source text), so the catalog
    cannot type it yet — this blocks a byte-exact build. **OPEN.**
  - `PlayerName` **FString** — the name shown in the row.
- **Sender/trigger:** INFERRED — the client populates a party/trade "target" row and sends it to the server; the
  official server **relays** it to the trade partner as `ClientPartyListTarget` (same three params — see
  `catalog` `ClientPartyListTarget` and `docs/phase-4/re-blueprint-server-bodies.md`). Sender BP body is on
  `MMOPlayerCharacter_C` (not in dump).
- **never_sent (c2s sense = client never sends):** reached when the party-list-target UI populates; **not**
  never_sent, but **not served** while the `Level` FText history type is undecoded.

## #57 `UpdateInventoryBanka` (s2c, NetReliable | NetClient, flags 0xD4000C0) — wire PARTIAL, handler NEEDS PARENT DUMP

Declared on the parent **`MMOPlayerCharacter_C`** — no dump on disk.

- **Params:**
  - `ItemsArray` **array&lt;?&gt;** — the bank slots; the **element type is not in the available sources**
    (catalog `unresolved:ArrayProperty`). **OPEN** — needs the parent dump / live struct read.
  - `BankaGold` **FString** — the bank's gold, as text. *(K363, `docs/phase-4/re-bank.md`.)*
- **Handler/branch:** INFERRED — writes the filled bank slots into the bank UI; no switch.
- **Receiver / trigger:** OBSERVED from `docs/phase-4/re-bank.md`: the **official server never sends it** — the
  **client calls it on itself** at login, when it receives the `0x31` bank list, and it writes filled slots only.
  The real bank server replies are `SendClinetBankaIslem` / `BankaGoldIslemClinet`
  (`ServerBankaIslem_Impl` @ 0x1457B6A70, `BankaGoldIslemServer_Impl` @ 0x14577B930).
- **never_sent (by server):** **yes** — it is a client self-call, not a server push. A server emulator should
  **not** emit it. The `ItemsArray` element type is the remaining blocker for the client-local build.

## #58 `multiCastRunMontage` (s2c, NetReliable | NetMulticast, flags 0xC0040C0) — REMOVED FROM BUILD (never_sent, structural)

Declared on `ModularPlayerCharacter_C` in older builds. **Confirmed absent** from the 17.0.1 / build-3794
`ModularPlayerCharacter_C` dump (no `func` entry; no ubergraph reference). Catalog note **K368: removed from the
client in build 2026-12-17; not in this build** — matches the matrix "not in 17.0.0".

- **Param (historical, catalog):** `AnimationMontage` **object** (the montage observers would play — the older
  twin of #47 `Multi_PlayMontage`).
- **Status:** **structurally never_sent in this build** — there is no handler to receive it. Do not implement
  for 17.x. (If a legacy capture is ever replayed it maps to `Multi_PlayMontage`.)

## #59 `playerAt` (c2s, NetReliable | NetServer, flags 0xC2000C0) — CITED (native-triggered)

Declared on **`ModularPlayerCharacter_C`** (in dump). Per the task, documented in
`docs/phase-9/re-p9-555-561-townforce-playerat-native.md` (P9-561).

- **Param:** none — `playerAt` is a **parameterless BP custom event** whose entire body is the stub
  `ExecuteUbergraph(192114)` + `EX_Return`. *(OBSERVED: `ModularPlayerCharacter_C:playerAt` bytecode = a single
  `EX_LocalFinalFunction ExecuteUbergraph(192114)` then return.)*
- It is the **auto-attack c2s** request; within `ModularPlayerCharacter_C` it is referenced only by its own stub
  — nothing in the BP calls it, so the caller/trigger is **native** (a native tick/input path invokes the
  UFunction). Exact native caller needs a Ghidra pass (see the cited doc). No field work needed here beyond the
  citation.

---

## Status summary (#46–#59)

| # | Record | Direction | Status | Note |
|---|--------|-----------|--------|------|
| 46 | `MultiCastWeponDisable` | s2c mcast | **RESOLVED** | apply = `SilahCompenet*.HidingWeapon()`; broadcaster `OnWeponDisable`; bool, no switch; never_sent candidate |
| 47 | `Multi_PlayMontage` | s2c mcast | **RESOLVED** | `MyCharacter_C`; `PlayAnimMontage(Montage: AnimMontage*)`; never_sent candidate |
| 48 | `Multi_PlaySound` | s2c mcast | **RESOLVED** | `MyCharacter_C`; `PlaySoundAtLocation(Sound: SoundCue*)`; never_sent candidate |
| 49 | `NationChangeTest` | s2c mcast | **RESOLVED** | writes `MMO_Native_Player::m_bNation`; u8, no switch; dev/test |
| 50 | `PartyLootNotification` | s2c client | **wire RESOLVED** | parent `MMOPlayerCharacter_C` (no dump); `slot` loot-box vs inventory OPEN |
| 51 | `RaceTest` | s2c mcast | **RESOLVED** | writes `MMO_Native_Player::m_bRace`; u8, no switch; dev/test |
| 52 | `ReadyActivateClinetSend` | s2c client | **NATIVE** | `MMO_Native_Player`; `TradeType ETradeType` {0..4}, acts on 1–3; needs Ghidra |
| 53 | `ReadyDecideClinetSend` | s2c client | **NATIVE** | `MMO_Native_Player`; `TypeValue u8` (codes OPEN) + `TradeType`; needs Ghidra |
| 54 | `SendMyInfo` | s2c client | **wire RESOLVED** | parent `MMOCharacter_C` (no dump); 5×stat u8 + exp/MaxExp fstr + StatPoint i32 |
| 55 | `SendSkillPoint` | s2c client | **wire RESOLVED** | parent `MMOCharacter_C` (no dump); `SkillPoint u8[]` + `Class EPlayerClass` |
| 56 | `ServerPartyListTarget` | c2s server | **wire RESOLVED** | parent `MMOPlayerCharacter_C` (no dump); `Level` FText history type OPEN; server relays → `ClientPartyListTarget` |
| 57 | `UpdateInventoryBanka` | s2c client | **wire PARTIAL** | parent `MMOPlayerCharacter_C` (no dump); client self-call at login (server never sends); `ItemsArray` element type OPEN |
| 58 | `multiCastRunMontage` | s2c mcast | **REMOVED** | not in build 17.0.1; structurally never_sent; do not implement |
| 59 | `playerAt` | c2s server | **CITED** | parameterless native-triggered auto-attack; `re-p9-555-561-townforce-playerat-native.md` |

**Remaining open items (static ceiling reached — need parent-class kismet dumps or Ghidra/live):**
- #50 `slot` semantics; #56 `Level` FText history type; #57 `ItemsArray` element type — each blocks a byte-exact
  build and needs the `MMOPlayerCharacter_C` / `MMOCharacter_C` Kismet dump (not on disk) or a live struct read.
- #52/#53 native handler bodies and the `ReadyDecideClinetSend.TypeValue` sub-type code meanings — Ghidra pass on
  `MMO_Native_Player::ReadyActivateClinetSend_Impl` / `ReadyDecideClinetSend_Impl`.
- #54/#55 the exact widget each handler drives — `MMOCharacter_C` dump or live.
All param layouts, directions, reliability, enum value sets, receivers and triggers above are enough to wire the
records; the open items are the per-build value decodes, not the wire shape.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
