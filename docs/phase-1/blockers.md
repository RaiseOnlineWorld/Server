# Phase 1 blockers: evidence

The open Phase 1 blockers of `docs/phase-0/gap-list.md` section 4, resolved by reverse engineering (plan Tasks 1–5). Each section names the catalog records it changed and the evidence per value: prototype file and line, data file, dump record, SDK header line, engine source line or capture frame. Prototype paths are relative to `C:/riseonlinepoc` (read-only reference, K2); the engine source is the UE 5.8.2 release tree in `C:/riseonlinepoc/UnrealEngine-5.8.2-release/Engine/Source/Runtime`. The research input was the peer session's report `.superpowers/sdd/phase-1/peer-re-results.md`; every value below was checked against its cited source, and where the check disagrees with the peer the section says so.

## Needs a live read

Items no static source settles. The controller schedules one client session with UE5CEDumper attached (login screen is enough; `read_*` tools only).

- The catalog values of G-P1-02, G-P1-04 and G-P1-06 are resolved statically (see below). The peer report listed four items as needing a live read: the checksums of `CharacterHelperComponent_C` and `ChatArea_Base_C` (G-P1-06) and the RepLayout handles of `CharacterHelperComponent_C` and `SocialSystemComponent_C` (G-P1-02). The capture and the engine's checksum algorithm settle all four.
- **Replication conditions of game-declared fields (G-P1-02).** Settles the guessed `owner_only` of `mana` / `MaxMana` and confirms "no condition" on the other fields declared by the game (`MMO_Native_Player` and the Blueprint classes). Conditions are not in reflection (`read_class` does not show them), but the client stores them: `FRepLayout::InitFromClass` calls the CDO's `GetLifetimeReplicatedProps` (UE 5.8.2 `Engine/Private/RepLayout.cpp:6220-6221`) and writes each property's condition into `Parents[i].Condition` (`RepLayout.cpp:6265-6311`). Two ways: (a) live: UE5CEDumper `read_memory` of the `FRepLayout` of `ModularPlayerCharacter_C` / `NPC_C` / the other Phase 1 classes, reached through the NetDriver's RepLayout map once the client is in the world, and read `Condition` of every parent command; (b) static: Ghidra RE of `MMO_Native_Player::GetLifetimeReplicatedProps` (and of the other game classes that override it). Expected: `COND_OwnerOnly` for `mana` and `MaxMana`.
- **`InitNpcClinet.BoxDropType` `Enum` pointer (G-P1-04): required before any non-zero `BoxDropType` is written** (later phases; Phase 1 sends only town NPCs, whose value is 0). The 8-bit width is verified statically, but the wire has never carried a non-zero value. Read: `read_find_object "/Script/RiseOnline.PlayerControllerNative:InitNpcClinet"`, `read_function_props`, `Enum` pointer of the `BoxDropType` `FByteProperty` (expected null); the same read of `NpcType` is optional (its 8 bits are proven on the wire) and of `ClientTravelInternal.TravelType` must return `ETravelType` (control).

## G-P1-02: replication data of the 8 classes without codec

**Result:** every replicated field of the 8 classes has a resolved catalog type, its RepLayout handle in the build layer and its replication condition (`cond`, or none with the reason); the generic `Actor` layout and the RepLayout handles of the Phase 1 component sub-objects are in the catalog. The 8 classes still have no generated codec only because two types have no wire form in the model yet (`rep_movement`, `root_motion_source_group`; Task 14). Files: `catalog/udp/classes/{actor (new),chat_area_base_c,chat_area_maradon_c,merchant_proxy_lite_c,mmo_player_controller_c,mmo_player_state_c,modular_player_character_c,npc_c,social_game_state_c,world_settings,character_helper_component_c,social_system_component_c}.toml`, `catalog/builds/2026-12-04/udp/classes.toml`.

### Step 1: the gaps per class (state at the start of the task)

Sources checked in the brief's order: `data/class-net-field-tables.json`, `data/replayout-cmd-tables.json`, `data/handle-value-matrix.json`, the dump, the SDK header, the prototype server and its documents, the pcap walks.

| Class | Field(s) | Type | Handle | Cond | Base layout |
|---|---|---|---|---|---|
| all 8 | every field | resolved (no `unresolved:*` in any of the 8 records) | present for every field (build layer, from `replayout-cmd-tables.json`, verified by the 203/203 bit-exact open tapes) | missing on every field ("not in the sources") | `Actor` RepLayout not imported |
| all 8 | `ReplicatedMovement` | `rep_movement`: no wire form in the model (quantization levels are actor settings) | ok | missing | – |
| `ModularPlayerCharacter_C`, `NPC_C` | `RepRootMotion.AuthoritativeRootMotion` | `root_motion_source_group`: no wire form in the model (polymorphic) | ok | missing | – |
| `CharacterHelperComponent_C` | `bReplicates`, `bIsActive` | ok | **missing** (no source had the component RepLayout) | missing | – |
| `SocialSystemComponent_C` | `bReplicates`, `bIsActive`, `IsAway` | ok | **missing** | missing | – |
| `ChatArea_Base_C` | (15 `AActor` fields) | ok | ok | missing | – |

No field of the 8 classes is `unresolved:*`, so Step 5 (G-X-01 subset) has nothing to mark: no field becomes `phase = 2` and nothing stops. The pawn's movement component is not a replicated sub-object. Pawn movement travels by the SmoothSync / `MMORelplicationComponet` RPCs (prototype `docs/handle-matrix.md`, h12 row); the pawn's movement handles (h12 `ReplicatedMovement`, h20–h28 `ReplicatedBasedMovement.*`, h39–h51 `RepRootMotion.*`) are only declared: the capture never carries h12 (`bReplicateMovement` is false on every class default) nor any of the others.

### What the server writes at an actor open (prototype, for Task 14)

The prototype builds every open tape from `data/handle-value-matrix.json` (`handleSpace = "cmd"`) through `server/components/replayout-open-fields.js` and `replayout-tape-writer.js`; the handle subset per channel comes from `data/world-actor-repstate.jsonl` (the own pawn's values from the character store). Grammar: `bit bDoChecksum (0) ; (IntPacked handle ; NetSerializeItem)* ; IntPacked 0`. Channel-open rule: RemoteRole and Role always, plus every handle whose value differs from the class default. `scripts/verify_open_fields_vs_pcap.js` reproduces **203/203** captured open tapes and **201/201** spawn-info blocks bit-exactly, and the unmodified client stayed in `L_Dorion` with 0 `NMT_CloseReason` (prototype `docs/live-kick-investigation.md`, "RESOLVED" and line 104). Handles written on open in the capture (`data/world-actor-repstate.jsonl`):

| Class (channel) | Handles on open | Value sources |
|---|---|---|
| `MMOPlayerController_C` (own, ch=3) | 5 RemoteRole, 14 Role, 16 PlayerState, 19 SpawnLocation | role, role, NetGUID ref, character spawn location; h17 `Pawn` follows in a ch=3 update in the packet that opens the pawn |
| `ModularPlayerCharacter_C` (own, ch=43) | 5, 13 Owner, 14, 15 Instigator, 18 PlayerState, 19 Controller, 56 IRep, 63 hp, 64 MaxHp, 65 mana, 66 MaxMana | session refs, character row |
| `ModularPlayerCharacter_C` (peer, 23 channels) | 5, 13, 14, 15, 18, 19, 35 bProxyIsCharacterMovementActive, 36 ReplicatedMovementMode, 56, 63, 64, [53 m_bResHpType], [67 m_TotalGearScore] | world state of the other player |
| `NPC_C` (7 channels) | 5, 13, 14, 15, 19, 35, 36, 56, 63, 64, 70 SpawnSSid | map / NPC table |
| `MMOPlayerState_C`, `SocialGameState_C`, `MerchantProxyLite_C`, `WorldSettings`, `ChatAreaMaradon_C` | 4, 53, 8, 3 and 2 handles (prototype `docs/handle-matrix.md` summary) | session, zone state, world, map |

Enum widths on the wire = `CeilLogTwo64(MaxEnumValue + 1)` including `_MAX` (`PropertyByte.cpp:484`): `ENetRole` 3, `PlayerResHpType` 4, `ArenaType` 4, `MerchantState` 2, `EPazarOpType` 3; plain bytes (`m_BoxDropType`, `m_bInvisibilityType`, `TeamID`, `AIHpTurn`, `ReplicatedMovementMode`) 8. These are already in the catalog and agree with `data/handle-value-matrix.json`.

### Step 2: replication conditions

`cond` is set on every field whose condition is not `COND_None`; a field without `cond` replicates without one. Conditions only decide which fields the server writes to which connection; the wire form is the same.

Engine fields come from the `GetLifetimeReplicatedProps` of the UE 5.8.2 engine source the client was built with (`C:/riseonlinepoc/UnrealEngine-5.8.2-release`, paths under `Engine/Source/Runtime/Engine/Private/`). The peer report marked conditions `guessed` because it had no engine citation; with the exact source lines and the capture agreeing wherever a condition is observable, they are recorded as **verified** (the check disagrees with the peer). Where the capture can show a condition it does: `ReplicatedMovementMode` and `bProxyIsCharacterMovementActive` (`COND_SimulatedOnly`) are on the 23 peer-pawn opens and missing from the own pawn's open on ch=43; `SpawnLocation` (`COND_OwnerOnly`) is on the own controller's open; no open ever carries `ReplicatedMovement`, `AttachmentReplication.*`, the replay-only fields or the disabled `JumpMax*` fields.

| Declared by | Field | `cond` | Source line |
|---|---|---|---|
| `AActor` | `AttachmentReplication.*` (6) | `custom` | `ActorReplication.cpp:577-578`; active only while the root component does not replicate (`Actor.cpp:2052`) |
| `AActor` | `ReplicatedMovement` | `simulated_or_physics` | `ActorReplication.cpp:580-581`; active only while movement replicates (`Actor.cpp:2049`) |
| `AActor` | `bReplicateMovement`, `Role`, `RemoteRole`, `Owner`, `bHidden`, `bTearOff`, `bCanBeDamaged`, `Instigator` | none | `ActorReplication.cpp:566-573` |
| `APawn` | `RemoteViewPitch16` | `skip_owner` | `Pawn.cpp:1315` |
| `APawn` | `RemoteViewPitch` (deprecated) | `replay_only` | `Pawn.cpp:1312` |
| `APawn` | `PlayerState`, `Controller` | none | `Pawn.cpp:1307-1308` |
| `ACharacter` | `RepRootMotion.*` (13) | `simulated_only` | `Character.cpp:2145` |
| `ACharacter` | `ReplicatedBasedMovement.*` (9) | `simulated_only` | `Character.cpp:2146` (active override `Character.cpp:2100`) |
| `ACharacter` | `ReplicatedServerLastTransformUpdateTimeStamp` | `simulated_only_no_replay` | `Character.cpp:2147` |
| `ACharacter` | `ReplicatedMovementMode`, `bIsCrouched`, `bProxyIsCharacterMovementActive`, `bProxyIsJumpForceApplied`, `AnimRootMotionTranslationScale`, `ReplicatedGravityDirection` | `simulated_only` | `Character.cpp:2148-2153` |
| `ACharacter` | `ReplayLastTransformUpdateTimeStamp` | `replay_only` | `Character.cpp:2154` |
| `ACharacter` | `JumpMaxHoldTime`, `JumpMaxCount` | `never` | `DISABLE_REPLICATED_PROPERTY`, `Character.cpp:2142-2143`; sets `COND_Never` (`UnrealNetwork.cpp:94-108`) |
| `AController` | `PlayerState`, `Pawn` (RepNotify always) | none | `Controller.cpp:832-834` |
| `APlayerController` | `TargetViewRotation`, `SpawnLocation` | `owner_only` | `PlayerController.cpp:5005-5012` |
| `APlayerState` | `Score`, `bIsSpectator`, `bOnlySpectator`, `bFromPreviousLevel`, `StartTime`, `PlayerNamePrivate` | none | `PlayerState.cpp:430-435` |
| `APlayerState` | `CompressedPing` | `skip_owner` | `PlayerState.cpp:437-438` |
| `APlayerState` | `PlayerID`, `bIsABot`, `bIsInactive`, `UniqueID` | `initial_only` | `PlayerState.cpp:440-444` |
| `AGameStateBase` | `GameModeClass` | `initial_only` | `GameStateBase.cpp:256` |
| `AGameStateBase` | `SpectatorClass`, `ReplicatedWorldTimeSecondsDouble`, `bReplicatedHasBegunPlay` | none | `GameStateBase.cpp:254-262` |
| `AGameState` | `ElapsedTime` | `initial_only` | `GameState.cpp:194` |
| `AGameState` | `MatchState` | none | `GameState.cpp:193` |
| `AWorldSettings` | all six fields | none | `WorldSettings.cpp:392-400` |
| `UActorComponent` | `bIsActive` (RepNotify `OnRep_IsActive`), `bReplicates` | none | `Components/ActorComponent.cpp:3079-3080` |

Fields declared by the game (`MMO_Native_Player`, the Blueprint classes): their `GetLifetimeReplicatedProps` is native code behind Themida and the dump carries no `LifetimeCondition`, so no static source read so far shows their conditions (they can be read, see "Needs a live read"). Without evidence of a condition they carry none: the prototype writes all of them without one, its 203 open tapes match the capture bit-exactly and the live client did not kick (above); the 197 captured ch=3 RPC fields walk to 0 bits left (prototype `docs/live-kick-investigation.md`, iter-59 item 1). One exception has evidence:

| Field | `cond` | Evidence | Status |
|---|---|---|---|
| `mana`, `MaxMana` (`ModularPlayerCharacter_C`, `NPC_C`; declared by `MMO_Native_Player`) | `owner_only` | the official server wrote them on the own pawn's open (ch=43) only, never on the 23 peer-pawn opens nor the 7 NPC opens, although `hp`/`MaxHp` are on all of them (`data/world-actor-repstate.jsonl`) | **guessed** (row in `guessed-values.md`; settled by the condition read under "Needs a live read"); the field status is `guessed` because of the condition only, type and handle are verified |

RepNotify: the catalog has no key for it and the server does not need it (the client runs its own `OnRep_*`). Known from the dump: `m_BoxDropType` (`OnRep_BoxDropType`), `bIsActive` (`OnRep_IsActive`).

### Step 3: the generic `Actor` layout

`catalog/udp/classes/actor.toml` (new, `phase = 1`): `/Script/Engine.Actor` with the 15 `AActor` commands and their conditions; handles 1–15 in the build layer. Evidence: these are the first 15 commands of every one of the 8 classes in `data/replayout-cmd-tables.json` (root-first `FClassNetCache` order, prototype `docs/pc-rpc-sequence.md` "Grammar"), verified on the capture walks; `UClass::SetUpRuntimeReplicationData` copies the super class's `ClassReps` first (`CoreUObject/Private/UObject/Class.cpp:5619-5623`) and `FRepLayout::InitFromClass` walks `ClassReps` in order (`Engine/Private/RepLayout.cpp:6104`). The codegen does not flatten super chains yet; the record is the base Task 14 can use.

### Step 4: component sub-objects

| Class | RepLayout handles | Evidence | Status |
|---|---|---|---|
| `CharacterHelperComponent_C` | `bReplicates` 1, `bIsActive` 2 | its checksum `0xcaaaee3e` equals the recomputed `UActorComponent` checksum over ClassReps `[bReplicates, bIsActive]` in that order (G-P1-06), so it owns no replicated property and its ClassReps are exactly those two; `FRepLayout::InitFromClass` numbers commands in ClassReps order (`RepLayout.cpp:6104`); two bools, no struct to flatten | verified |
| `SocialSystemComponent_C` | `bReplicates` 1, `bIsActive` 2, `IsAway` 3 | its checksum `0xa012a0a3` equals the `UActorComponent` checksum folded with `IsAway` (G-P1-06): ClassReps `[bReplicates, bIsActive, IsAway]` ; the meaning of `IsAway` is unresolved (note in the record; lead: c2s `Server_SetStatus(IsAway)`), it is not written in Phase 1 | verified |
| `BP_BehaviorComponent_C` (NPC sub-object) | `bReplicates` 1, `bIsActive` 2 | same as `CharacterHelperComponent_C` (checksum `0xcaaaee3e`) | verified |
| `ChatArea_Base_C` | the 15 `AActor` handles | already in the build layer (`replayout-cmd-tables.json`) | verified |
| pawn movement component | – | not a replicated sub-object; movement travels by RPCs (above) | verified |

The peer report listed the `CharacterHelperComponent_C` and `SocialSystemComponent_C` handles as needing a live read; the checksum recomputation settles them, so they are not on the live-read list. The official server never wrote a RepLayout block for any component in the capture (every `SocialSystemComponent` / `CharacterHelperComponent` content block in `data/pcap-rpc-sequence.jsonl` has `bHasRepLayout = 0`), so Phase 1 does not write component properties either; it only needs their export and their RPCs.

## G-P1-04: `InitNpcClinet.NpcType` and `BoxDropType`

**Result:** both parameters are plain `uint8` (no `UEnum` behind them) and take 8 bits on the wire after the send bit. Catalog: `catalog/udp/rpcs/mmo_player_controller_c.toml`, `MMOPlayerController_C.InitNpcClinet`, parameters `NpcType` and `BoxDropType`: type `u8` (natural width 8), the `guessed` status removed (they now take the record's `verified`), the evidence in `note`. Nothing is build specific, so `catalog/builds/2026-12-04/udp/rpcs.toml` is unchanged.

Why the parameter record alone was open: the dump writes `enum` for an enum-backed `ByteProperty` **member** (1720 member records carry it, e.g. `Actor.RemoteRole`: `ByteProperty`, `enum: ENetRole`), but writes no `prop_flags` and no `enum` for a **UFunction parameter**: `ClientTravelInternal.TravelType` is `ByteProperty size 1` there (`data/class-net-field-tables.json:1156`) although it is `ETravelType` (G-X-02). The peer report says the dump records nothing for a legacy `TEnumAsByte` at all; that is true for parameters only, members do carry it. The member records are what settle this case.

| Value | Evidence | Status |
|---|---|---|
| `NpcType`: `u8`, 8 bits | `InitNpcClinet` parameter `NpcType` `ByteProperty size 1` (`data/class-net-field-tables.json:2731`, dump index 133, flags `0x5020CC0`). Its source member `NpcTable.m_tNpcType` is `ByteProperty` at offset 50 **without** `enum` in the dump (`docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`) and `uint8_t m_tNpcType` in `docs/RiseOnline-Win64-Shipping_SDK-Ingame.h:58453` (struct `NpcTable`, line 58442). Ghidra: no `ENpcType` data type, no enum value-name strings (peer report item 2). Wire: the prototype walker decodes all 47 distinct calls (one per NPC, chSeq 855–946; the 85 decoded occurrences include 38 resends of the same bunches) with 8 bits for it and 0 parameter bits left; 28 distinct calls carry a non-zero value (16, 21, 22, 31) followed by the three `int32` parameters, which would misalign with any narrower width (`data/pcap-rpc-sequence.jsonl`, capture `zone-20261204-141121-multi`, frames 1917–2060) | verified |
| `BoxDropType`: `u8`, 8 bits | Parameter `ByteProperty size 1` (same table). The member it mirrors, `MMO_Native_Player.m_BoxDropType`, is `ByteProperty` **without** `enum` in all 13 dump records (offset 3852, flags `0x18001140010225`, RepNotify `OnRep_BoxDropType`) and `uint8_t m_BoxDropType` in the SDK header line 32563 (struct `MMO_Native_Player`, line 32482). Ghidra: no `EBoxDropType` type, the only strings are `BoxDropType`, `m_BoxDropType`, `OnRep_BoxDropType` (peer report item 2). Wire: the value was 0 in all 47 distinct captured calls, so only the send bit was written and the width is not exercised on the wire | verified (static) |
| Control: `ClientTravelInternal.TravelType` = `ETravelType`, 2 bits | Already in the catalog (`enum:ETravelType`, `bits = 2`, note: `PlayerController.h:1426`, `EngineBaseTypes.h:767`, `TRAVEL_MAX = 3`); Ghidra has the `ETravelType` and `TRAVEL_*` strings (peer report item 2) — the discriminator that finds an enum where there is one | verified |

`BoxDropType` stays `verified` on the static evidence, but its parameter's `Enum` pointer must be read before any non-zero `BoxDropType` is written (later phases; Phase 1 writes only town NPCs, value 0): see "Needs a live read". `NpcType` needs no read (its 8 bits are proven on the wire).

## G-P1-06: class export checksums

**Result:** every class and archetype the server exports by path in Phase 1 has its checksum in the build layer `catalog/builds/2026-12-04/udp/classes.toml` (R-PROTO-11), each with `source` and `status = "verified"`. The base layer holds none: `catalog/udp/constants.toml` has no checksum record (the `behavior_component_class_checksum` the gap list names is not in this catalog), so nothing was removed there. Four classes got a new base record so the build layer can carry their checksum: `BP_BehaviorComponent_C`, `MMOGame_C`, `MMOHud_C`, `SpectatorPawn` (`catalog/udp/classes/{bp_behavior_component_c,mmo_game_c,mmo_hud_c,spectator_pawn}.toml`, `phase = 1`).

What the value is: `InternalWriteObject` writes `GetNetworkChecksum(Obj)`, which is the class checksum of the object itself when it is a class and of its class otherwise (UE 5.8.2 `Engine/Private/PackageMapClient.cpp:4277-4288`). A class object, its `Default__` archetype and every instance or sub-object of the class therefore carry the same value; the catalog keys it by class. The checksum starts from the super class's and folds only the properties the class owns (`CoreUObject/Private/UObject/CoreNet.cpp:181-184`, `251-254`): a class that owns no replicated property has the checksum of its super chain.

Inventory of exports with a checksum in the capture `zone-20261204-141121-multi` (prototype `data/udp-channel-map.json`, `data/pcap-rpc-sequence.jsonl`, `data/level-actor-opens.jsonl`, `data/actor-class-spec.json`; the second capture `zone-subnet-all` has the same values where it has the export). Level and package objects (`L_Dorion`, `PersistentLevel`) are exported with checksum 0 and are not classes; they are outside this item.

| Class | Exported as | Checksum | Evidence (frames of zone-20261204-141121-multi) | Status |
|---|---|---|---|---|
| `MMOPlayerController_C` | `Default__MMOPlayerController_C` | `0xe4b6c635` | ch=3 open, frame 1450 (zone-subnet-all frame 101) | verified |
| `MMOPlayerState_C` | `Default__MMOPlayerState_C` | `0xc13859ad` | frame 1458 (zone-subnet-all frame 108) | verified |
| `MerchantProxyLite_C` | `Default__MerchantProxyLite_C` | `0x19cb6a25` | 53 exports, first frame 1461 | verified |
| `ModularPlayerCharacter_C` | `Default__ModularPlayerCharacter_C` | `0xbe8ab91b` | 24 exports, first frame 1451 | verified |
| `NPC_C` | level actors by name (`AdrianWeaponMerchant`, …) | `0x3d06ca97` | 47 `InitNpcClinet` replies (one per NPC, frames 1917–1983; frames 2001–2060 resend them); actor-channel opens ch=121/145/148/310/311 (frames 1693, 1720, 1724, 1930); the client's own reference in `ServerGetNpcClinet` (c2s frame 1911). ch=338/341 (frames 2107, 2113) are `NPC_C` actor channels too, but their actor (NetGUID 69 / 45) was already exported by an `InitNpcClinet` reply, so those opens export only its `BehaviorComponent` | verified |
| `SocialGameState_C` | `Default__SocialGameState_C` | `0x866dda2b` | ch=44 open, frame 1484 (zone-subnet-all frame 134) | verified |
| `WorldSettings` | `WorldSettings_1` | `0x6670e028` | ch=46 open, frame 1486 | verified |
| `ChatAreaMaradon_C` | `ChatAreaMaradon_2` | `0x295e1466` | ch=45 open, frame 1485 | verified |
| `MMOHud_C` | class `/Game/MMO/Blueprints/MMOHud.MMOHud_C` (`ClientSetHUD`) | `0x295e1466` | frame 1450 | verified |
| `MMOGame_C` | class (SocialGameState_C `GameModeClass` pre-export) | `0x295e1466` | frame 1484 (zone-subnet-all frame 134) | verified |
| `SpectatorPawn` | class `/Script/Engine.SpectatorPawn` (`SpectatorClass` pre-export) | `0x90c22486` | frame 1484 (zone-subnet-all frame 134) | verified |
| `SocialSystemComponent_C` | sub-object `SocialSystemComponent` of the local controller | `0xa012a0a3` | c2s frame 1544, s2c frame 1547; recomputed (below) | verified |
| `CharacterHelperComponent_C` | sub-object `CharacterHelperComponent` of the local controller | `0xcaaaee3e` | c2s frame 1911, s2c frame 1917 (frame 2001 is its resend); recomputed (below) | verified |
| `BP_BehaviorComponent_C` | sub-object `BehaviorComponent` of level NPC actors | `0xcaaaee3e` | the `NPC_C` actor-channel opens ch=121/145/148/310/311 (frames 1693, 1720, 1724, 1930) and ch=338/341 (frames 2107, 2113); recomputed (below) | verified |
| `ChatArea_Base_C` | never exported (super class of `ChatAreaMaradon_C`) | `0x295e1466` | derived (below) | verified |

### The `BehaviorComponent` / `CharacterHelperComponent` ambiguity

Both readings in the sources were partly wrong. `0xcaaaee3e` is exported for **both** sub-objects, and it belongs to neither alone: it is the checksum of `UActorComponent`.

- `BehaviorComponent` is not a class. It is the name of a sub-object of the level NPC actors (`data/static-actor-classes.json` key 3400199742: outer an `NPC_C` actor; `data/level-actor-opens.jsonl` frames 1693–2113). The dump has no class of that name; the property `BehaviorComponent` of `BP_NPC_Base_C` (super of `NPC_C`) is typed `BP_BehaviorComponent_C` (super `NativeBehaviorComponet`, super `ActorComponent`), and no class derives from `BP_BehaviorComponent_C`.
- `CharacterHelperComponent` is the sub-object of the local `MMOPlayerController_C` (property `CharacterHelperComponent: CharacterHelperComponent_C`, super `CharacterHelperSystem`, super `ActorComponent`). It **is** exported by path with checksum `0xcaaaee3e`: c2s frame 1911 (the client's reference in `ServerGetStatus`), s2c frame 1917 (`ClinetGetStatus`), `data/pcap-rpc-sequence.jsonl`. Frame 2001 carries the same bunch again (same chSeq 853, same NetGUID 141900): a resend, not a second observation. The peer report's "never exported by path in any capture, needs a live read" is wrong; so is the prototype comment `zone-udp-server.js:320` ("BehaviorComponent — UActorComponent on the player pawn").
- Recomputation with the engine algorithm (CRC-32 per `FCrc::StrCrc32`, four bytes per character, fed with the lower-case name, the lower-case C++ type and the array dimension of every owned replicated property, `CoreNet.cpp:76-125`): `UActorComponent` with ClassReps `[bReplicates, bIsActive]` (both `uint8` bitfields, `Engine/Classes/Components/ActorComponent.h:267`, `322`) gives **`0xcaaaee3e`**; the opposite order gives `0xbf9c15c6`. Folding the one property `SocialSystemComponent_C` owns, `IsAway` (`bool`), onto it gives **`0xa012a0a3`**, the captured value. So `CharacterHelperComponent_C` and `BP_BehaviorComponent_C` own no replicated property and `SocialSystemComponent_C` owns exactly `IsAway`. The script (Python, 20 lines) is reproduced here:

```python
T = []
for i in range(256):
    c = i
    for _ in range(8):
        c = (c >> 1) ^ 0xEDB88320 if c & 1 else c >> 1
    T.append(c)
def strcrc(s, crc):                      # FCrc::StrCrc32: 4 bytes per TCHAR
    crc = ~crc & 0xFFFFFFFF
    for ch in s:
        v = ord(ch)
        for _ in range(4):
            crc = (crc >> 8) ^ T[(crc ^ v) & 0xFF]; v >>= 8
    return ~crc & 0xFFFFFFFF
def prop(name, cpp, chk, dim=1):         # GetPropertyChecksum, CoreNet.cpp:84-86
    return strcrc(str(dim), strcrc(cpp.lower(), strcrc(name.lower(), chk)))
ac = prop('bIsActive', 'uint8', prop('bReplicates', 'uint8', 0))
assert ac == 0xcaaaee3e
assert prop('IsAway', 'bool', ac) == 0xa012a0a3
```

### Shared `0x295e1466`

`ChatAreaMaradon_C` (super chain `ChatArea_Base_C`, `LevelBoundActor`, `Actor`), `MMOHud_C` (`NativeHUD`, `HUD`, `Actor`) and `MMOGame_C` (game mode chain to `Actor`) are exported with the same value. Three unrelated chains can only agree if none of them owns a replicated property: `0x295e1466` is the checksum of `AActor`. It is not a mis-attribution; the wire key is the exported path, so the collision is harmless. The peer report reads it the same way.

`ChatArea_Base_C` is never exported, so the peer listed it as needing a live read. It does not: `ChatAreaMaradon_C` derives from it, its RepLayout holds only the 15 `AActor` commands (prototype `data/replayout-cmd-tables.json`), so neither owns a replicated property and `ChatArea_Base_C` has the same checksum `0x295e1466` (`CoreNet.cpp:181-184`). It is in the build layer for completeness; Phase 1 never exports it.

## G-P1-08: units and ranges of the Phase 1 fields

**Result:** every quantity of every Phase 1 record has a `unit` and a `range` (629 fields annotated by this task: TCP messages, replicated class fields, RPC parameters, NMT parameters, packet-layer fields). `ro-codegen validate` now checks this: a quantity with a meaning but without `unit` or `range` in a Phase 1 record is the warning `MissingUnitOrRange` (R-PROTO-1). A quantity is a number, vector, rotator, quaternion or time, also as array element; an enum (its values are the range), a constant, a boolean, a string, an object and a struct need neither. A field without meaning is reported by `EmptyMeaning` instead (its unit follows from the meaning). After this task the real catalog has no `MissingUnitOrRange` warning.

Files: `catalog/tcp/opcodes/{actor,character,combat,inventory,login,movement,other,system}.toml`, `catalog/udp/classes/{chat_area_maradon_c,merchant_proxy_lite_c,mmo_player_controller_c,mmo_player_state_c,modular_player_character_c,npc_c,social_game_state_c,world_settings}.toml`, `catalog/udp/rpcs/{mmo_player_controller_c,mmo_player_state_c,modular_player_character_c}.toml`, `catalog/udp/nmt.toml`, `catalog/udp/packet.toml`, `catalog/tcp/frame_types.toml` (new), `catalog/builds/2026-12-04/tcp/frame_types.toml` (new), `tools/ro-codegen/src/validate/{finding,mod,tcp,rep,packet}.rs`.

### Unit vocabulary

| Unit | Meaning |
|---|---|
| `uu`, `uu/s`, `uu/s²` | Unreal units (1 uu = 1 cm), their speed and acceleration |
| `deg`, `deg/s` | degrees (FRotator axes, yaw), angular speed |
| `1/256 turn`, `1/65536 turn` | an angle quantized to a byte or a u16 |
| `s`, `ms` | seconds, milliseconds |
| `unix_s` | seconds since 1970-01-01 UTC |
| `ticks_100ns` | FDateTime: 100 ns ticks since 0001-01-01 |
| `qpc_ticks` | QueryPerformanceCounter counts of the client |
| `points` | game points: HP, MP, stats, weight, attack, defence, resistance, mastery, gear score, national points, skill points |
| `level`, `rank`, `grade` | a level, a ranking position, a grade |
| `percent`, `ratio` | 100 = whole; a unitless factor (scale, time dilation) |
| `count`, `elements`, `bytes` | a number of things; the element count or byte length of what follows |
| `id`, `index`, `code`, `flags`, `flag`, `argb`, `checksum`, `sequence number`, `version` | identifiers and codes: no arithmetic, the range names the valid values |
| `gold`, `bytes/s` | coins; a transfer rate |
| `opaque (...)` | a value the server stores or echoes without interpreting it; the parenthesis says why |

Not covered by the check: `rep_movement` (`ReplicatedMovement`) and `root_motion_source_group` (`RepRootMotion.AuthoritativeRootMotion`) are composite engine types without a wire form in the model yet (G-P1-02, Task 14); their members get units when Task 14 models them. Vector ranges are "any finite f64 per component": the engine quantizes, it does not bound (UE 5.8 `WriteQuantizedVector`, `ro_protocol::ue::quantize`).

A range is the range of the wire type unless the client clamps the value or the meaning restricts it; a clamp cites the handler (for example `0x145647DF0` clamps the percent bonus types of 0x13/02 to 0..=100, `0x145755660` clamps SmoothSync velocity to ±2500 uu/s). A unit that is a guess says `guessed` in its text and has a row in `docs/phase-1/guessed-values.md`; the field keeps the status of its layout.

### Step 1: the warnings at the start

`ro-codegen validate` at `a2d47e8` printed 204 warnings (the gap list's "66" is an older state): 71 `Phase1NotVerified`, 113 `UnresolvedType`, 18 `EmptyMeaning`, 2 `MissingHandle` (`.superpowers/sdd/phase-1/validate-warnings.txt`, peer map `peer-re-results.md` "Item 4 — warning map"). Grouped by message:

| Group | Warnings | Phase 1 | Resolution |
|---|---|---|---|
| TCP 0x02 c2s and 0x02/0x02 s2c `smooth_sync_state.angular_velocity_{x,y,z}` | 6 `Phase1NotVerified` | Task 33 relays the c2s state as s2c broadcast; the server never makes up a value | unit `deg/s` verified: `SmoothSync_FillStateFromActor` (0x14575A350) multiplies the physics angular velocity by 57.2957763671875; range: not clamped by the sender (0x145755660). Stays `guessed`: the wire width depends on the pawn's SmoothSync settings `syncAngularVelocity` (+0x324) and `isAngularVelocityCompressed` (+0x32A), which no source shows; register row |
| TCP 0x03/0x05 s2c `entries.post_state_value`, `post_state_byte` | 2 | not sent: Phase 1 writes `inner_sub` ≠ 1 (Tasks 23, 35) | meaning of the state not resolved; stays `guessed`, unit `opaque`; register row |
| TCP 0x31/0x01 s2c `bags_list` (50 incl. members) and `premium_infos` (5) | 55 | Task 23 sends both lists empty (plan Task 23, K85, G-P1-11) | **verified** now: `MMOClient_Handle_0x31_InventoryFullSync` (0x14563AAD0) reads every bag element as 0x68 raw bytes into `TArray<InventorySlotInfo> BagsListDb` (SDK `PlayerControllerNative`+0xC40), the same reader as `inventory_list`, whose elements captured frames prove; premium elements are 0x10 raw bytes into `TArray<PREMIUM_MAININFO> PremiumInfoAllDB` (+0xBB0), SDK layout `Type` u8 +0, `ActiveServer` u8 +1, padding, `DateTime ExpirationDate` +8 (unit `ticks_100ns`) |
| TCP 0x82 c2s `protected_wrapper_value`, `builder_zero_byte40`, `builder_const_word48` | 3 | decoded, kept and logged without a kick (K91 item 12, Task 32) | values are builder constants or written inside the Themida wrapper; stay `guessed` (G-P1-12, K69); unit `opaque`; register row |
| 18 structs without member meanings (`AutoLootSettings` … `ZoneNetworkChannel`) | 18 `EmptyMeaning` | sent empty (K85, G-P1-03) | not filled: K85 lifts them; the peer's member meanings (`peer-re-results.md` cluster 5) are the starting point when a later phase fills one |
| `CharacterHelperComponent_C`, `SocialSystemComponent_C` missing handles | 2 `MissingHandle` | — | Task 1 (G-P1-02) |
| `InitNpcClinet.NpcType`, `BoxDropType` | 2 `Phase1NotVerified` | Task 35 | Task 1 (G-P1-04); units here: `code`, 0..=255 |
| `CharacterAnimals.ItemFlag` | 1 | animal list sent empty | K85 (G-P1-05) |
| `Client_ReceiveSystemMessage.SystemMessageType` | 1 + 1 `UnresolvedType` | not sent | K85 (G-P1-07) |
| `AntiCheatMessageToClient.Message` | 1 | — | the open question is the bit width of a byte parameter (G-X-02), not unit or range; unit set: `bytes`, opaque |
| 112 other RPC/NMT parameters with open type | 112 `UnresolvedType` | records not needed in Phase 1 (`UnresolvedType` is reported for every record whatever its phase) | G-X-01 |

No unit or range of a field Tasks 23, 33 and 35 fill is open. The units of values Phase 1 always sends as 0 or empty (rental and expiry times of items and runes, rune values, premium time, the item bonuses of 0x13/02 of a level-1 character without items, the king tax value) are guesses in the register; 0 means "none" in every captured row.

### Step 3: login burst 0x12

**Meaning (verified):** s2c 0x12 is the carried item weight and the maximum weight, not a generic stat-slot setter as the peer report (`peer-re-results.md` 4A) says. The client handler `MMOClient_Apply0x12_StatPair` (0x1457B2780; the name is a Ghidra label) stores the first u32 in `MMO_Native_Player.m_sItemWeight` (+0x12A0) and the second in `m_sMaxWeight` (+0x129C) and fires `OnWeightChange(nWeight, nMaxWeight)`; the catalog record `0x12 s2c item_weight_update` already says so. Units: `points (weight)`.

**The captured values:** the login burst of `zone-20261204-141121-multi` (frame 1490, prototype `data/tcp-reply-plan.json`) carries (205, 0) ten times; the same session's equip replies carry (1778, 15050), the character's real weights. (205, 0) cannot be derived from character state: the maximum 0 contradicts the character, and 0x13/02 (frame 1490 too) overwrites both members right after (`MMOClient_Handle_0x13_CharStateStruct` 0x145647DF0 writes +0x129C and +0x12A0). **The client does not wait for it:** the handler only stores the members and raises the event; it sends nothing back and sets no login state. (On a pawn whose role byte +0x168 is 3 the same function instead sends the pair to the server as c2s 0x12; that branch is not the received message's.)

**Decision (K99):** at login the server sends ONE 0x12 with the character's real item weight and maximum weight, never the captured (205, 0) (R-PROTO-9). Every later change is pushed to the client when it happens, in the same tick: picking up, dropping, receiving or losing items, any inventory or equipment change, and every stat change that moves a derived value (weight, maximum weight and the other stats) sends the matching message (0x12, 0x13/02, …). Phase 1 (Task 23) has only the login send; the pushes are built with the systems that cause the change (items Phase 4, stats Phase 3) and are gap-list items.

### Step 3b: frame type per server-to-client message (K94 P3)

**Form change against K94 P3:** K94 P3 says "catalog fact"; a `[[fact]]` has no per-build form (a fact in the build layer without a base record is a `DanglingOverride`, and a base fact must carry its value), so the kinds are `per_build` `[[constant]]` records with a string value, the designed per-build mechanism (R-PROTO-11). The test `every_phase_1_s2c_message_has_a_known_frame_kind` (`tools/ro-codegen/tests/facts.rs`) checks that every Phase 1 s2c message has one and that each is `cipher`, `plain` or `compressed`. Each Phase 1 s2c message has a per-build constant `TCP_FRAME_TYPE_<MESSAGE>` (base `catalog/tcp/frame_types.toml`, value in `catalog/builds/2026-12-04/tcp/frame_types.toml`; a `[[fact]]` cannot vary by build). `compressed` means: the zlib envelope (opcode 0x04, frame type 1) when the payload has at least `tcp.zlib.server_send_min_body` bytes, otherwise a cipher frame. `ro-net-tcp` maps `cipher` to type 0 and `plain` and `compressed` to type 1. The client decides by the type byte alone, so the kinds are official-server behaviour (R-PROTO-10), status `observed`.

| Message | Kind | Evidence |
|---|---|---|
| 0x78 `login_sub_tunnel` | cipher | type 0, sent before the cipher starts (`tcp.cipher.nonce_frame_before_start`); prototype `docs/opcode-examples.md` |
| 0x01 `login_result`, 0x35/0x01 `zone_info`, 0x12 `item_weight_update`, 0x13/0x02 `char_state_attr_delta`, 0x80 `pong` | cipher | `data/tcp-reply-plan.json` frame types 0 (0x35 frame 1448; 0x12 and 0x13 frames 1490, 2217, 2351, …); `docs/opcode-examples.md` |
| 0x02/0x02 `position_smoothsync_broadcast`, 0x05 `actor_init_transform`, 0x08/0x00, 0x08/0x01, 0x09, 0x14, 0x18, 0x19, 0x29/0x02 | plain | `data/tcp-reply-plan.json` frame types 1 (0x02: 94 frames; 0x05: 3387; 0x08: 1483, 1490, 5399, …); `docs/opcode-examples.md`. One 14-byte 0x08/0x00 of another capture is listed there with type 0: not followed (K94 P3: 0x08 leaves as type 1) |
| 0x04 `zlib_envelope_s2c` | plain | `tcp.frame.type_plain` (the client forces type 1 for compressed frames, 0x1456CA530) |
| 0x03/0x01 compact and full, 0x03/0x05, 0x03/0x06 | compressed | `tcp.zlib.server_compressed_opcode_actor_spawn`: every 0x03 payload of 121 bytes or more is compressed (272 frames), the largest uncompressed one has 90 bytes (the 50-byte compact self record travels as type 0) |
| 0x31/0x01 `inventory_full_sync` | compressed | `tcp.zlib.server_compressed_opcode_inventory_sync`: all 8 captured payloads (5662 to 12639 bytes) |

### Step 3c: K96 speed modifiers

The modifier model is the one of `docs/phase-1/character-values.md` §5 (Task 6; static Blueprint bytecode of `MMOCharacter_C`, `.superpowers/sdd/phase-1/peer-re-followups.md` "Speed combine operator"), restated here only as far as this table needs it:

- `SpeedPercend` (+0x101C) is **one slot**. `MagicType4DamageEvent` assigns it `Speed / 100` of the effect that arrives, or `0.0` when the speed type is 22 or 47 (`EX_Let` at `.uexp` 0x8486, then `SetSpeedPercent`). The assignment never reads the old value: nothing accumulates, the **last write wins** — a later buff also overwrites a 22/47 zero (verified).
- `MagicType4DamageRemoveEvent` resets the slot to 1.0 (`SetSpeedPercent(1.0)`, 0x8fcd) even while another effect is still active (verified). Task 36 must model this reset.
- The mount writes `MaxWalkSpeed` directly: a **base swap**, independent of `SpeedPercend` (verified; only the cm/s unit of `content.mount.speed` is guessed, K98 O-4).
- **Open (native):** whether `SetSpeedPercent` computes base × pct or base × (1 + pct), and whether it clamps. Until it is observed, K96 applies: the server keeps its own ceiling and does not reject a move it cannot judge.

Base values: live read of the in-world Priest (`peer-re-live-reads.md` item c), `MaxWalkSpeed` 450, `MaxPlayerWalkSpeed` 150, `SpeedPercend` 1.0; per-mode bases K98 (O-5): run 450, walk 150, sit 0 uu/s (character-values.md §5b). Capture check: the horizontal speed of the c2s and s2c 0x02 velocity bytes of `tests/golden/2026-12-04/tcp-frames.jsonl` clusters at 442–458 and 891–912 uu/s (the second matches a mount speed of 900); a few slower frames exist as well (c2s at 149.9 and 139.2 uu/s, three each; s2c between 44 and 335 uu/s), so walking or accelerating appears too. The server sends the per-skill percent in 0x23 and aggregates nothing (prototype `server/components/zone-tcp-server.js:1546-1552`; client handler 0x145640E60 does no arithmetic).

| Modifier source | Content column | Unit | Effect | Phase that wires it |
|---|---|---|---|---|
| Run, walk, sit (`EWalkType` 0, 1, 2) | none: pawn movement defaults (live read) | absolute uu/s (450, 150, 0) | selects the base; the selection is guessed (K98 O-5, character-values.md §5b) | 1 (Task 36) |
| Mount (`EWalkType` 3) | `content.mount.speed` (`MountInfoServerDT.Speed`, 900..1100) | absolute uu/s (unit guessed, K98 O-4) | base swap: written into `MaxWalkSpeed` (verified) | 1 (Task 36) |
| Skill and item buffs / debuffs (speed up 6, speed down 40) | `content.magic_type_4.movement_speed_percent` (`Speed`, 1..200; 100 = unchanged) | percent (`percent_x1`, verified in `docs/data/tables/magic_type_4.md`); slot value `Speed / 100` | sets the one `SpeedPercend` slot; last write wins; a remove event resets it to 1.0 | 3 |
| Speed types 22 (freeze) and 47 (stun) | `content.magic_type_4` rows of these types | — | set the slot to 0.0 (verified); a later effect overwrites it; `SetFrezePlayer` (root) speed 0 is guessed | 3 |
| Transform | `content.magic_type_6.movement_speed` (the only row holds 0) | unresolved (guessed in `docs/data/tables/magic_type_6.md`) | unresolved | 3 |
| **Mount speed bonus of sets and items** (not in character-values.md §5c) | `content.item_set.increase_mount_speed`, `content.item_set_extra.increase_mount_speed` (`IncMountSpeed`, 0..50) | unresolved (guessed: percent of the mount speed; register) | the server sends the total in 0x13/02 attribute 33 `ESetUserAbilityPacketBonusType::IncreaseMountSpeed`; the client stores it in `MMO_Native_Player.m_IncreaseMountSpeed` (+0x13C8, handler 0x145647DF0, no clamp; verified); its use is not traced | 4 |
| **Speed debuff strength of sets** (not in character-values.md §5c) | `content.item_set.increase_speed_debuff_rate`, `decrease_speed_debuff_rate` (and `item_set_extra`, all 0), 0..50 | unresolved (guessed: percent of a speed debuff; register) | no 0x13/02 attribute carries it; whether the server scales the 0x23 `Speed` with it is not traced | 4 |
| Item and set movement-speed stat | none apart from the two rows above: `ITEMTABLE`, `ITEMEXT` and the title bonuses have no movement-speed column | — | — | — |
| Bonus caps (**not in character-values.md §5c**) | `content.bonus_max_limit`: no movement-speed row (`EBonusMaximumLimitType` has none) | — | — | — |
| Per-map movement setting | `WordMovementSetting` (jump, teleport, footsteps) | not a speed source | — | — |

Task 36 consumes this table together with character-values.md §5; the modifiers of phases 3 and 4 are gap-list items until they are wired.

## K94 P5: the player's TCP actor id

**Question (plan Task 23 Step 0):** is the `actor_id` of the zone TCP messages that name the player (c2s 0x03/0x01 and 0x03/0x03, s2c 0x05/0x03, 0x02, 0x09, 0x18 ...), which equals the pawn's `ModularPlayerCharacter_C.IRep` (prototype `docs/pc-rpc-sequence.md` "Zone TCP self state": c2s 0x03/0x03 names the pawn IRep 8795), a runtime id or an id the client or another system needs stable across entries?

**Finding: a runtime id. The instance allocates it per entry.**

| Evidence | What it shows |
|---|---|
| Catalog `catalog/tcp/opcodes/actor.toml` and every other record of the field: `value_source = "session actorId"`; prototype `docs/tcp-field-matrix.md` (generated from `data/tcp-field-matrix.json`) puts every `actorId` field in the category **session**, not **character** (rows of 0x02, 0x03, 0x05, 0x09, 0x18, 0x19, ...) | the authoritative field matrix treats it as a per-session value |
| Catalog `catalog/udp/classes/modular_player_character_c.toml` `IRep`: "Replication id (MMORelplicationComponet.IRep, int64)" | a replication id of the pawn, not a database key |
| The client resolves it through its actor registry (`MMOClient_ResolveActorByRegistry`, catalog 0x08 `character_helper_set_target`; prototype `docs/tcp-field-matrix.md` actor id rows "resolved via actor registry", "registry lookup key") | the registry holds the actors spawned in this session |
| Players and NPCs share the namespace: the 0x03/0x05 lists of `zone-20261204-141121-multi` carry NPC actor 259 and player actors 1862 ... 8795 in one id space (prototype `data/tcp-world-actors.json`) | an id of the world's live actors, not of the character table |
| Every system that must recognise a character across entries uses the character id: party frames 0x08 (`PlayerID` = own `MyCharacterId`), 0x03/0x01 `player_character_id` (`APlayerState::PlayerId` = character DB id), 0x31 `character_id`, the Socket.IO clan handshake `character_id` (`catalog/socketio/events.toml`) | nothing outside the zone session names the actor id |
| Prototype `docs/account-character-store.md` "Creation" item 8 keeps `actorId` per character | an emulator convenience (one id unique across the store and the replayed world actor table), not evidence: the same document lists it with the session values it took from the capture |

No source shows the client, the side services or saved data needing the id stable. Therefore (K94 P5) the instance allocates it on every entry: `ro_game::instance::ActorIdAllocator`, monotonic within the instance's lifetime (two entries of one character get different ids), with an injectable start for tests. The same value is the TCP `actor_id` and the pawn's `IRep` of the session (`Player::actor_id`, `ActorId::irep`). The first id of an instance is configuration (Task 34); it must not overlap the actor ids of the level NPCs (Task 35).

**Level NPCs (Task 35).** An NPC's `NPC_C.IRep` is an id of the same space. The 7 NPC opens of `zone-20261204-141121-multi` carry `IRep` 259, 263, 264, 274, 275, 296, 297 for AgathaQuest, AltheaPotionMerchant3, AltheaPotionMerchant4, GildedStorageKeeper2, GildedStorageKeeper3, SylasSupplyMerchant2, SylasSupplyMerchant3: the first five are 257 plus the actor's position among the 47 L_Dorion `NPC_C` sorted by name (byte order, positions 2, 6, 7, 17, 18), the two Sylas 256 plus their position (40, 41): somewhere between positions 19 and 39 the official counter took one id less, which the capture does not explain (the level export orders the actors the same way; no other NPC id appears in the capture). The id is a runtime value (K94 P5), so its exact number is not needed: the instance hands out the ids of a configured NPC range (`ZoneSetup::npc_actor_ids`; a first id of 257 matches the official ids up to position 18) in actor-name order when it sets up its world, and refuses a setup whose NPC ids overlap the players' range (`ZoneSetupError::ActorIdOverlap`). Both ranges are configuration (Task 34). The golden test `level_actors_golden.rs` normalizes `IRep` like a NetGUID.
## G-P1-01: Phase 1 coverage gate (Task 24)
The coverage document `docs/protocol/coverage.md` now has a section "Phase 1 gate" computed by `ro_codegen::generate::phase1_gate`, and the test `phase1_gate_has_no_open_item` (`tools/ro-codegen/tests/phase.rs`) runs it on the committed catalog (build 2026-12-04). A record needed for Phase 1 is classified as:
| Class | Meaning | Count (155 records) |
|---|---|---|
| complete | verified, nothing missing | 108 |
| lifted | the record carries `decision = "K85"` and a `decision_reason`; the open points of the record are not reported (`validate` skips them, a decision without a reason is an error) | 19: the 18 structs of G-P1-03 (`CharacterAnimals` also G-P1-05) and `Client_ReceiveSystemMessage` (G-P1-07). The `NMT_Login` options (G-P1-09) are already complete in the catalog (no open point), nothing to annotate |
| guessed | only the status `guessed` is open; the test requires a row in `docs/phase-1/guessed-values.md` naming the field (R-PROTO-10) | 13 records: `0x02` c2s/s2c angular velocity, `0x03/0x05` post-state tail, `0x82` report fields, `mana`/`MaxMana` of `ModularPlayerCharacter_C` and `NPC_C`, `AntiCheatMessageToClient.Message` (new register row, not sent: G-P1-29), `HandshakePacket.orig_cookie`, `PacketHeader.server_frame_time_ms`, and the HTTP objects `CheckResponse`, `CreateCharacterResponse`, `LogoutRequest`, `LogoutResponse` |
| observed only | status `observed` (seen in official prototype logs, not proven): not verified, not guessed, not lifted | 15 login HTTP objects (`LoginRequest` … `ServersResponse`, Task 7); they were outside the Phase 0 count of 125 (the gate now includes `http_object`). **Needs the user's ruling:** promote to `verified` (evidence: official responses in prototype `logs/server_fullproxy*.log`) or accept as observed |
| open | everything else | 0 |
Since the Phase 0 acceptance the 34 open records resolved as follows: 8 `udp_class` and 5 `tcp_message` records are now verified or reduced to registered guessed values (G-P1-02/04/06/08, Tasks 1-4, 14), `0x31/0x01` (55 points) and `InitNpcClinet` are verified, the 18 structs and `Client_ReceiveSystemMessage` are lifted by K85.
