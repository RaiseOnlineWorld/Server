# P9-190 / P9-522 / C8 — equipment-hide, GM tools, death-match class greying (2026-12-28)

Static Blueprint/widget kismet RE. File-based only (no live client, no Ghidra). Source: `cue4parse-export`
`kismet`/`export` over build-17 PAKs with `RiseOnline-Win64-Shipping-Ingame_1701.usmap`; SDK header
`docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h`; catalog `catalog/` (enums, `udp/rpcs/*`). OBSERVED = read
from the decompiled Kismet / DataTable / class-net-field tables; INFERRED = reasoned, not directly in a body.
Game data only — no player names, no network addresses, no keys.

Tooling note: the `kismet` dump returns `StatementIndex` = null for the big `ExecuteUbergraph_*` functions, so
event-entry byte offsets (e.g. `ExecuteUbergraph(5333)`) cannot be mapped 1:1 to a statement; findings below
are cited by **function name + the decoded statement text**, not by token index, except where a jump target is
embedded in the node (`...[NNNN]`).

---

## P9-190 — equipment-hide rule (helmet / armour / wing / costume / "item 0")

### Where the toggles live
Two mirrored widgets (both read/write the same `BP_GameSettings_C` SaveGame):

1. **`PlayerInventoryBase_C`** — `MMO/Blueprints/UserInterface/UI_Kit/Widgets/Window/PlayerInventoryBase`.
   The character/inventory window. `tabHover2_C` toggle buttons (SDK `PlayerInventoryBase_C` @0x05A0+:
   `WingsHidePublic`, `WingsHide`, `HelmetHide_Equipments`, `HelmetHide`, `ArmorHide`, …). Click handlers
   (OBSERVED): `BndEvt__…_HelmetHide_…_onClicked`, `…_HelmetHide_Equipments_…`, `…_ArmorHide_…`,
   `…_WingsHide_…`, `…_WingsHide_1_…`, `…_WingsHidePublic_…`, `…_MattaHide_…`.
2. **`WB_ClassicSettingsGeneral_C`** — `UI/QualityMenu/HUD_UMG_Classic/WB_ClassicSettingsGeneral`.
   The classic Settings ▸ General panel. Checkboxes `HelmetLockCheck`, `HelmetLockCheck_OnlyYou`,
   `HideWingsCheck`, `HideWingsCheck_OnlyYou` + armour, with functions `Func_HideHelmet`, `Func_HideArmor`,
   `HideHelmetButton`, `HideArmorButton`, `HideHelmetClient_Server`, `HideArmorClient_Server`,
   `HideClientWingSelf`, `HideWingsAll`, `HideWingsSelf`, `Refresh HelmetHide/ArmorHide/HideWings`.
   (`WB_ClassicSettingsGame_C` carries the same `HelmetCheckHide` group for the other HUD skin.)

### Saved state (OBSERVED, `BP_GameSettings_C : SaveGame`, SDK @0x01F4+)
`HelmetCheckHide` / `HelmetCheckHide_OnlyYou`, `isHelmetHide`, `isHelmetHide_Equip`, `isArmorHide`,
`HideWings`, `HideWings_OnlyYou`, `isHideWings_Public`, plus `MattaHide` and `ArtifactHide`. Separately
**`MMOEquipModeSave_C.HideEquipmentFromOthers`** (SDK @0x02B8) = the **"Hide My Equipment Information"**
toggle (official PN 17.0.0).

### The toggle handler pattern (OBSERVED, `ExecuteUbergraph_PlayerInventoryBase` / `…_WB_ClassicSettingsGeneral`)
Every hide toggle does the same five steps, e.g. the HelmetHide_Equip branch:
```
Game Settings.Get HelmetHide_Equip(v)            ; read saved bool
Not_PreBool(v) -> v'                             ; flip it
Game Settings.Set HelmetHide_Equip(v', true, R)  ; store (+save flag)
GetOwningPlayer -> as Local_Player_Interface     ; the MMOPlayerController
  .LocalHideHelmetClient_Equip(R, false)         ; APPLY to the mesh
HelmetHide.setCheck(R) ; Game Settings.Save All Settings(true)
```
Apply call per type (OBSERVED): helmet-self `LocalHideHelmetClient_Equip(flag,false)`; helmet-full
`LocalHideHelmetClient(flag,false)`; wings `LocalHideWingsClient()` (both the OnlyYou and the Public toggle
call it); armour routes `ArmorHide onClicked → WB_ClassicSettingsGeneral.HideArmorButton →
HideArmorClient_Server → LocalHideArmorClient(Checked, StartGame)`.

### The item-0 / "nothing worn" rule (OBSERVED — the core of the row)
The actual mesh hide is done by rendering a **cosmetic item id of 0** in the slot. Proven by the two hides
that `PlayerInventoryBase_C` applies inline (rather than via the interface), `Artifact` and `Matta_0`:
```
Artifact():  ItemID = Torso.InventoryItemStruct.ItemID
             <char>.CospPlayItemKon(5,  SWITCH(ArtifactCheck){ false: ItemID ; true: 0 })
Matta_0():   <char>.CospPlayItemKon(16, SWITCH(MattaCheck){   false: EquipmentArray[16].ItemID ; true: 0 })
             <char>.CospPlayItemKon(17, SWITCH(MattaCheck){   false: EquipmentArray[17].ItemID ; true: 0 })
```
So **hide = `CospPlayItemKon(slot, 0)`; show = `CospPlayItemKon(slot, <real equipped item id>)`**. Item id
**0 is the sentinel for "render nothing in that slot"** (= empty / hidden). Slot indices are
`EEquipmentSlotDef` (catalog): 1 Helmet, 5 Pauldron (artifact), 14 CospreWings, 15 CospreHelmet,
16/17 CospreGloveLeft/Right (the "Matta" pair).

**Behaviour when the slot is empty (hide-armour-item-0):** the "show" branch feeds the slot's real id, which
for an empty slot is already **0**; the "hide" branch feeds **0**. Both paths therefore render nothing, so
**toggling hide on an empty slot is a visual no-op** — there is no special "nothing worn" case, because the
empty value and the hidden value are the same sentinel (0). The client never needs a `== 0` guard.

### Scope tiers (OBSERVED)
- Helmet: **self** (`HelmetHide_Equip` / `LocalHideHelmetClient_Equip`) vs **full** (`HelmetHide` /
  `LocalHideHelmetClient`). Matches PN 3.3.1 (own-screen helmet hide).
- Wings: **self** (`HideWings_OnlyYou`) vs **public/all** (`isHideWings_Public`) — PN 9.0.2.
- Armour/helmet **ClientServer** variants (`HideArmorClient_Server`, `HideHelmetClient_Server`) replicate the
  hidden state so **other players also see it** — PN 16.0.2. The character broadcasts this with the
  `ModularPlayerCharacter_C` cosmetic-hide NetMulticast RPCs (`MultiCastHide*` / `HelmetHidingEquip_Multicast`,
  seen in the class-net-field tables / SDK).
- `HideEquipmentFromOthers` (`MMOEquipModeSave_C`) = "Hide My Equipment Information" (PN 17.0.0).

### What is NOT in the BP (INFERRED native)
`CospPlayItemKon`, `LocalHideHelmetClient`, `LocalHideArmorClient`, `LocalHideWingsClient` are methods on the
owning player / `Local_Player_Interface` (`ModularPlayerCharacter`). They are not emitted as BP bodies in these
widgets and are not property-dumped, so the per-slot mesh swap for helmet/armour/wings is on the character
(likely native). The **item-0 contract is proven** by the in-widget `Artifact`/`Matta_0` calls above; the
helmet/armour/wing apply funcs follow the same `(slot, hide?0:realId)` shape.

**⇒ P9-190 resolved (client side).** Hide = draw cosmetic item id 0 in the slot; unhide = draw the real id;
an empty slot (id already 0) makes hide a no-op (0 is both "empty" and "hidden"). Toggles in
`PlayerInventoryBase_C` + `WB_ClassicSettingsGeneral_C`, state in `BP_GameSettings_C` /
`MMOEquipModeSave_C.HideEquipmentFromOthers`, scopes self/full/public + replicate-to-others.

---

## P9-522 — GM tool branches

### GM per-user admin panel = `WBP_RAP_UserPage_C`
`MMO/Blueprints/UserInterface/Emre/GameRAP/WBP_RAP_UserPage` (the GameRAP / RiseAdminPanel). Every button fires
a `SocialSystemComponent` `Server_Gm*` RPC on the typed target name (OBSERVED in `ExecuteUbergraph_WBP_RAP_UserPage`):

| Button | RPC (OBSERVED) |
|---|---|
| btnTeleportUser | `Server_GmTeleport(name, isSummon=false)` |
| btnSummonTest | `Server_GmTeleport(name, isSummon=true)` |
| btnSummonParty | `Server_GmSummonParty(name)` |
| btnGoto | `Server_GmUpdateUserPositionByValue(name, MakeVector(txtPosXGoto, txtPosYGoto, …))` |
| btnKill | `Server_GmKillPlayer(name)` |
| btnDC | `Server_GmDisconnectPlayer(name)` |
| authority btns | `Server_GmUpdatePlayerAuthority(name, {255, 1, 11, 12})` |
| btnResetStats / btnResetSkills | `Server_GmResetPlayerStatSkill(name, true)` / `(name, false)` |
| btnLevelChange | `Server_GmChangeLevel(name, lvl, byte)` |
| btnGetInventoryInfo | `Server_GmGetUserInventory(name)` |
| btnLoadUserInfo | `Server_GmGetUserInfo(name)` |
| GM-mode toggle | `Server_GmChangeGmMode(mode)` |
| btnCompleteKillQuests / btnResetQuests | `Server_GmQuestOperation(name, 1)` / `(name, 2)` |
| btnGiveITem | `Server_GmGiveRewardItem(name, …)` |
| btnExp/Gold/Rp/Acp Change | `Server_GmGiveRewardEx(name, iRewardType, amount)` |

(authority values map to the known tiers 0 GM / 250 limited / 1 player / 255 penalty; 11/12 are the extra GM
tiers the panel offers — values OBSERVED, tier labels from the GM-authority memory note.)

### iRewardType labels — RESOLVES catalog open row R-PROTO-1
`social_system_component_c.toml` left `Server_GmGiveRewardEx.iRewardType` (u8) as *"values not resolved … a
raw ByteProperty without an Enum pointer"*. Resolved here from the GM panel: each reward branch reads a
distinct textbox and passes a fixed `iRewardType` (OBSERVED, byte-const param of `Server_GmGiveRewardEx`):

| iRewardType | textbox read | reward kind |
|---|---|---|
| **1** | `txtExpText` | **Experience** |
| **2** | `txtGoldText` | **Gold** |
| **3** | `txtRpText` | **RP** (Rise Point) |
| **4** | `txtAcpText` | **ACP** |

`iRewardCount` (i64) = the amount of that kind. (These are the panel's give-reward indices; the server-side
`EGMCommandType` enum, catalog `system.toml`, lists the richer command set: `Type_ExpReward=10`,
`Type_GoldReward=11`, `Type_BPReward=12`, `Type_ItemReward=13`, `Type_ACPReward=26`.)

### `/Teleport <name>` direction and `/ch <name>`
Chat-typed GM commands are defined in the DataTable **`DT_ChatCommands`** (`MMO/DataTables/Chatting/
DT_ChatCommands`; row type `ChatCommandDT { Shortcut:FName, Description:FText, Usage:FText, Type:ECommandType }`).
Relevant rows (OBSERVED; `Type = ECommandType::Server` unless noted):
- **`/Teleport`** — Usage `/Teleport <name>`.
- **`/ch`** — Usage `/ch <name>`.
- `/PartyTeleport <name>`; `/Goto X Y Z` (goto location); `/where <name>` (get player zone);
  `/spy <name>` (detect macro); `/zblock <name>` (block Z attack); `/zcpvp <MapPort>` (GM to any pvp server);
  `/GiveItem <ItemID>`, `/RobItem <Slot>`, `/RaceChange <RaceID>`, `/NationChange <1 Orc|2 Human>`,
  `/ChangePlayerClass <ClassId>`, `/LevelJump <level>`, `/ResetPlayerLvl`, `/AllPointChange`,
  `/AllSkillPointChange`, `/Mute`,`/UnMute`, `/Banned`,`/UnBanned`, `/Hide`,`/UnHide`, `/NpcKill`,
  `/Cutoff` (kick), `/SpawnMonster <…>`, `/PauseEvent`,`/ForceCloseEvent`,`/ModifyEventTime`,
  `/ModifyEventScore`,`/RebaseUsers`, `/zonechange(/zc)`, `/ReLoadMagic`, `/MapCount`. Also
  **`/who`** (System; *"Lists all players in area"* — this is the long-open **P9-560**) and
  `/playerinfo <name>`.

How a command reaches the server: the client holds the table and sends the chosen command via the c2s RPC
**`SocialSystemComponent.Server_ExecuteServerCommand(Command:fname, Message:fstring)`** — *"Command = one of the
… command names of the client; Message = the arguments in the order of DT_ChatCommands.Usage"*, *full-GM only,
re-checked server-side* (catalog `social_system_component_c.toml`; results come back as `Client_CommandBan` /
`Client_CommandUnBan`). `ChatWidget_C` contains **no** command-string parsing (`ChatWindowGlobalCommand`
forwards; grep for command literals / `EqualEqual_StrStr` / `Server_ExecuteServerCommand` in the ChatWidget
kismet = 0 hits), so **the string→action dispatch, and therefore the direction of `/Teleport` vs `/ch`, is
server-native — needs Ghidra** for the exact binding.

**Direction (OBSERVED + INFERRED):** the structured analog is `Server_GmTeleport(name, isSummon)`, catalog
`isSummon` = *true: bring the target to the GM (summon); false: move the GM to the target*. The GM panel emits
**both** values — `btnSummonTest`("Summon")→`true`, `btnTeleportUser`("Teleport")→`false` (OBSERVED both ints
emitted; which button sends which is INFERRED from the button names + the catalog param meaning). Mapping the
two chat commands onto that (INFERRED, server-native): **`/Teleport <name>` = move the GM to the named player
(go-to, isSummon=false); `/ch <name>` = bring the named player to the GM (summon, isSummon=true)**. The
name-only usage and the Server type are OBSERVED; the summon-vs-goto binding of each chat command is the
inference and must be confirmed in the native `Server_ExecuteServerCommand` handler.

### `ClientCheatFly` / `ClientCheatGhost` / `ClientCheatWalk` triggers — native
These are **stock Unreal Engine `ACharacter` client RPCs** (catalog `udp/rpcs` build-2026-12-04:
`name = "ClientCheatFly|ClientCheatGhost|ClientCheatWalk"`, `source = Character.ClientCheat* in the class net
cache of ModularPlayerCharacter_C`). No Blueprint in any dumped widget (GameRAP UserPage, ChatWidget,
PlayerInventoryBase, settings, DeadPlayerDialog, JobEvent) references them, and they are **not** rows in
`DT_ChatCommands` nor GM-panel buttons. In stock UE they are invoked by the `CheatManager` exec commands
`Fly` / `Ghost` / `Walk` (server → `ClientCheatFly/Ghost/Walk` sets the client's movement mode). **native —
needs Ghidra**: the trigger is a GM's CheatManager console command; no Rise-specific BP wiring exists on the
client side. (The character also has `bCheatFlying` in its movement component, SDK @0x0579.)

**⇒ P9-522 resolved except the native pieces.** iRewardType = {1 Exp, 2 Gold, 3 RP, 4 ACP} (closes R-PROTO-1);
the full GM command inventory (panel RPCs + DT_ChatCommands) is enumerated; `Server_GmTeleport.isSummon`
true=summon/false=goto confirmed to be emitted by the panel's two teleport buttons; the `/ch` vs `/Teleport`
direction binding and the Fly/Ghost/Walk trigger are server-/engine-native (Ghidra).

---

## C8 — death-match class greying: family or job?

### The window = `JOB_Event_C`
`MMO/Blueprints/UserInterface/JobEvent/JOB_Event`. Opened after death in death-match mode: in
`DeadPlayerDialog_C` (`…/UserInterface/DialogPopup/DeadPlayerDialog`) the ubergraph, when
`IsDeadMatchModeActive()` is true, shows the `DeathMatchmenuSizeBox` button (`reSpawnBtn_1`), whose click
creates `JOB_Event_C` and calls `ExecuteEventByName("CreateClass")` (OBSERVED:
`GetorCreateCachedWidget(…, "…/JobEvent/JOB_Event.JOB_Event_C", …)` → `ExecuteEventByName(…,"CreateClass")`).
DeadPlayerDialog itself does no class greying — it only toggles that button's visibility.

### The window has exactly 4 class-FAMILY buttons (OBSERVED)
`Job_Event_Bttun_Warrior`, `Job_Event_Bttun_Rogue`, `Job_Event_Bttun_Mage`, `Job_Event_Bttun_Priest`, each
with `ClickMan` / `ClickWoman` (gender) + `İsCheckingButtonClick`. On click (OBSERVED,
`ExecuteUbergraph_JOB_Event`): sets `JobType = 1|2|3|4` (Warrior=1, Rogue=2, Mage=3, Priest=4),
`RaceType = 1|2` (man/woman), calls `CreateClass()`, then `.CheckingMan()` on the chosen button and
`.NotCheck()` on the other three.

### `CreateClass` keys everything on the FIRST DIGIT of JobID = the family (OBSERVED)
```
JobClassList.ClearChildren()
GetGameState -> MMOGame_State ; if IsDeathMatchMode():
  loop over GetDeathMatchSetting(Settingclass : TArray<DeathMatchCharacterData>):
     row = Settingclass[i]
     create Job_Event_Text ; SetText("In Text", row.Type) ; SetInt("Index", row.JobID)
     JobClassList.AddChildToWrapBox(widget)                       ; one entry per allowed job
  ; selection loop:
     firstDigit = StringToInt( Substring( IntToString(row.JobID), 0, 1 ) )
     if firstDigit == JobType:  JobClassList.GetChildAt(0).Selected() ; <family button>.CheckingMan()
```
`GetDeathMatchSetting` returns `TArray<DeathMatchCharacterData>` (SDK: `JobID:int32`, `Type:FString`, level,
stats, skill points, `SkillBarData/InventorySlots/EquipSlot/BagSlot`). The window groups/selects jobs by
`Substring(JobID,0,1) == JobType`, i.e. **the family digit** (DMCharacterData JobID 1xxx=Warrior, 2xxx=Rogue,
3xxx=Mage, 4xxx=Priest).

### No `SetIsEnabled` greying anywhere in the window (OBSERVED)
Across all of `JOB_Event_C` there are **0** `SetIsEnabled`/`SetEnabled` calls (and none on the 4 family
buttons). Selection state is purely visual — `CheckingMan` / `CheckingWoman` / `NotCheck` on the family
buttons and `Selected` / `isUnSelected` on the `Job_Event_Text` rows. There are 3 `AddChildTo…` (list
population) and no per-row disable. Confirm → `MMOPlayerController.sendDeathMatchReset(Index = selected JobID,
RaceType = gender 1/2)` (matches catalog `mmo_player_controller_c.toml`: params JobID + gender).

### Answer
The client death-match character window is organised **by class FAMILY**: four family buttons, and every
filter/selection keys on the **first digit of JobID** (the family, 1–4). It performs **no client-side
`SetIsEnabled` greying of individual jobs** — the set of selectable presets is exactly what the
server-authoritative `MMOGameState::GetDeathMatchSetting` returns (native). So, to the extent a just-died
class is withheld after death, the client represents and keys it at **family granularity**, which supports
**C8 option A (the whole class family is excluded)** over option B (only the exact JobID). The precise
post-death exclusion rule itself lives in `GetDeathMatchSetting` (server/native, needs Ghidra); the client
cannot grey a single job because it only groups by the family digit and never disables a button or row.

**⇒ C8 resolved (client side):** window = `JOB_Event_C`, 4 family buttons, first-digit-of-JobID keying, no
`SetIsEnabled`; the granularity is the FAMILY. Supports P9-129 option A. Server-side exclusion rule = native.

---

Row: P9-190 — client hides a slot by drawing cosmetic item id **0** (`CospPlayItemKon(slot,0)`), unhide draws
the real equipped id; empty slot (id 0) ⇒ hide is a no-op (0 = empty = hidden). Toggles in
`PlayerInventoryBase_C` + `WB_ClassicSettingsGeneral_C`, saved in `BP_GameSettings_C` /
`MMOEquipModeSave_C.HideEquipmentFromOthers`; self/full/public tiers, armour/helmet replicate to others via
`ModularPlayerCharacter` MultiCastHide*. P9-522 — GM panel `WBP_RAP_UserPage_C` → `SocialSystemComponent
Server_Gm*`; **iRewardType resolved {1 Exp, 2 Gold, 3 RP, 4 ACP}** (closes catalog R-PROTO-1);
`Server_GmTeleport.isSummon` true=summon/false=goto emitted by the two panel buttons; chat commands in
`DT_ChatCommands` (`/Teleport <name>`, `/ch <name>`, `/Goto`, `/who`=P9-560, …) sent via
`Server_ExecuteServerCommand` (full-GM, server-parsed); `/ch` vs `/Teleport` direction + `ClientCheatFly/
Ghost/Walk` (stock UE ACharacter cheat RPCs via CheatManager) are server-/engine-native (Ghidra). C8 — the
death-match class window `JOB_Event_C` has 4 class-FAMILY buttons and keys on the first digit of JobID; no
`SetIsEnabled` greying ⇒ granularity is the FAMILY (supports P9-129 option A); server exclusion =
`MMOGameState::GetDeathMatchSetting` (native). Evidence: cue4parse-export kismet/export of the named widgets +
`DT_ChatCommands` + SDK `_17.h` + catalog enums/rpcs. Game data only; no player data, addresses or keys.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
