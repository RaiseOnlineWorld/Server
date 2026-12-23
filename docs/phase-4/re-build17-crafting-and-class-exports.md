# Build 17.0.0 — batch 5 (Crafting) + package exports (MyCharacter_C / AICharacter_C / ChatArea_Base_C)

2026-12-23. Method: CUE4Parse `save` (combined .uasset) string-scan for the Crafting UI, and CUE4Parse `export` (JSON reflection) for the three classes. Full per-class export JSONL (every export: Type/Name/Flags/Class/Properties) is at `C:\riseonlinepoc\exports\build17-export-mycharacter-aicharacter-chatarea.jsonl` (424 KB, not committed — shared scratch). No official address/GUID, no player names (K125).

## Batch 5 — Crafting
CAUTION (peer): this section is only what the UI **widget names** show. The anvil upgrade is a real, separate system in the captures + catalog with its own records — do NOT read the absence of a separate Upgrade/Anvil/Enchant *widget* name as "crafting is the upgrade system". The anvil upgrade exists independently; it just was not found as a distinctly-named widget in this .uasset scan (its UI may be folded into Crafting/* or named differently). Trust the captures/catalog over the widget-name inference here.
- **UserInterface/Crafting/Crafting**: "Search recipes", "Weapon Crafting", gating "You cannot craft item while gathering.", failure "Missing materials!" and "Invalid Crafting Group - Desc : {dsc}", success "Item has been successfully crafted." → opens CraftingSuccesReward_C.
- **UserInterface/Crafting/CraftingSuccesReward**: `RewardWarpBox` (the reward reveal box).
- The `plus_*` / `mini-plus` art under Crafting/Image is the +N enhance-level visuals. (This does NOT mean crafting and anvil-upgrade are the same system — see the caution above; the anvil upgrade has its own capture/catalog records.) Crafting has no kebab socket event in the widget → it rides a TCP opcode / RPC, not socket.io (confirm the opcode from a capture when crafting is exercised).
- Gathering data asset: `MMO/MMOObje/CareerDatabase/Mining` (+ Alchemy GatheringSpeedPotion, Leatherworking GathererShoulder{Legendary,Mythic,Unique} gear). Mine/gather world nodes are placed actors + DataTables, not UI widgets (gathering DropTime lives on the node asset — see re-build17-tcp-diff.md).

## Package exports (for the build-17-layer report)

### MyCharacter_C — local player pawn template (92 exports, 76 BP functions)
Components: MMORelplicationComponet, NativeCharacterMovementComponent, SkeletalMeshComponentBudgeted, Capsule, input-binding objects (Action/Axis/Key/Touch). This is the **keybind → action map + rotation replication**, not a net-heavy class.
- Rotation sync: **`PlayerServerSetRotation`** (c2s server RPC), `PlayerMultiSetRotation` (multicast), `MyRotationSendForce`, `SetPlayerRotationEvent`, `MyPlayerRotation`, `RepRotationTime__{Update,Finished}Func` (timeline-smoothed). `Multi_PlayMontage`, `Multi_PlaySound` (multicast cosmetic).
- Skill bar: `MMOSkill1..MMOSkill10`, `MMOSetAlanSkill` (area skill), `MMOSetDefaultSkill`, `MMOSkillBarChange`, `MMOSkillMenuOpen`, `MMOWaitSkillMove`.
- Menus/actions: `MMOInventoryMenuOpen`, `MMOCharacterMenuOpen`, `MMOBigMapMenuOpen`, `MMONpcSlect`, `MMOSpawnPet`, `MMOGetItemRepair`/`MMOSetItemRepair`, `MMOTargetRAttack`, `MMOTargetSelectKeyInput`, `MMOSlectTargetView`, `MMOOturmaKalma` (sit/stand).
- Movement: `MMOMoveForward`/`MMOLookRight`/`MMOLookUp`/`MMOJumpPress`/`MMOWheelUp/Down`, `AutoRunCalisiyor` (auto-run), `MMOStopOtoMove`, `MMOSwimMove`/`SwimmingDirection`, `LockMovement`, `MMODisabledInput`, `RunDedect`/`RunSound`, gating `IsRotateYapabilirmiyim`/`IsYuruyeBilirmiyim`/`IsTargetStop`.

### AICharacter_C — NPC/monster base pawn (39 exports, 27 BP functions)
Components: MMORelplicationComponet, NativeCharacterMovementComponent, SkeletalMeshComponentBudgeted, Capsule.
- Death/respawn (server): `OnDeathServer`, `Respawn Server`, `GetRespawnServerTransform`, `WaitShowDeadServer`, `HideBodyMosterDamege`, `OnDissolve`/`Dissolve__{Update,Finished}Func`/`CloseDissolve` (death dissolve VFX), `AIDestoryBegin`.
- Combat/damage: `OnAIDamageGameThread`, `SetAnyDamege`, `AIFlyAtack`, `Assign Target`, `PerforStateChange`.
- Spawn/info: `SetMonsterInfo`, `AIMinimapSet`, `GetOzelNation` (special nation), **`OnNpcDropBoxSpawn`** (drop-box spawn hook — ties to the UDP 7000 loot path), `OnPawnRecvSocketInfo` (socket info received on spawn), `OnCheckStillInWorld`, `InitBeginFinish`/`initBeginPlay`.

### ChatArea_Base_C — per-zone region/trigger volume (38 exports, 31 BP functions) — NOT a chat widget despite the name
Components: BoxComponent (overlap trigger), SceneComponents. This is the **zone-region manager** that loads/saves the zone DB and reloads the client zone when the player crosses the boundary.
- Zone id/init: `GetZoneID`, `InitZone`, `ZoneInitBp`, `SetZoneFlag`, `UpdateZoneInfoBp`, `SetCountMap`, `ScaleLevelBound`.
- Enter/leave: `PlayerEnterArea`, `PlayerLeaveArea`, `ReceiveActorBeginOverlap`, `ReceiveActorEndOverlap`.
- DB + network: `LoadDB`, `LoadZoneDB`, `LoadDBNetWork`, `LoadNetWork`, `SaveDB`, `SaveZoneDb`, `MakeNetWorkInfo`/`MakeNeworkInfo`, **`ReloadZoneClinet`/`ReloadClinetZone`** (the client-zone reload on boundary cross).
- Culling/nav: `CullDistanceVolumBol`/`CullDistanceVolumCarp`, `SetNavMesTransform`, `MapSwarmGuidFixer`.

Open (needs a capture or Ghidra): the Crafting TCP opcode; whether ReloadZoneClinet is a server push vs a local reload; AICharacter OnNpcDropBoxSpawn ↔ the UDP 7000 DropBox frame linkage (the zone-number loot path).

## shop-items §7 — Exile Island jail escape (files-only)
- **MMO/Blueprints/GateActor/BP_JailEscape**: the Exile-Island escape is a physical gate actor, not an item/scroll mechanic. Function `OpenJailGate`, distance-gated with message "The gate is too far", and a Niagara arrow `NS_JailEscape_ArrowJail` that points the jailed player at the gate. (So "escape" = walk to the gate and open it when close enough.)
- Export Scroll (item 810412000) is an ITEM DataTable row, not a packaged asset → look in data/database item tables, not the paks' .uasset set. dialog31 is an NPC dialog **type id** handled in BP dialog logic, not a named widget. Both are out of scope for a .uasset string-scan; resolve from the item table + a dialog capture.

### §7 jail/transfer — three questions (kismet bytecode, zendecoded OLD build; "The gate is too far" string identical in 17 so the logic is almost certainly unchanged — confirm on 17 when Ghidra is back)
BP_JailEscape ExecuteUbergraph decoded:
1. **Click/proximity distance**: `LessEqual_DoubleDouble( VSize(player − gate), 1500.0 )`. If the distance is **≤ 1500 uu** the escape path runs; if **> 1500** it calls `LocalLogObjeError("The gate is too far")`. So the checked distance is **1500 units (cm)**.
2. **Item 389041000 before sending JailEscape**: NO. BP_JailEscape contains no reference to 389041000 (or 38904*) and no HasItem/RemoveItem/inventory call anywhere in its bytecode. Within 1500 uu the click path only does `Decal.SetHiddenInGame(false)` + `IsShow = true` + `GetPlayerController → Cast<LocalPlayerInterface> → LocalShowBpJailEspace(self)` — i.e. it just opens the escape panel through the local-player interface. Any item-389041000 requirement therefore lives in the escape-panel / LocalPlayerInterface handler or is enforced server-side, **not** in the gate-click path. (Trace LocalShowBpJailEspace's implementation or a capture to confirm whether the panel's confirm consumes 389041000.)
3. **"/zc 5500" — does the client send everything typed after it**: not answerable from BP_JailEscape — `/zc`, `zc`, `5500` do not appear in this asset. `/zc` is a chat-command parsed by the chat-command handler (ModularPlayerCharacter / chat input), a different asset; scan that for the command split (whether it forwards the full trailing string or a parsed argument).
Other gate functions (old build): LeftClick/RightClick → ExecuteUbergraph; LoadGatePlayerTown + SetPlayerTownIndex (town load); CloseGate; a `PrintString('OpenJailGate')` debug (matches the 17 function name).
