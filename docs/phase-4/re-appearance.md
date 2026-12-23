# Appearance sync + respawn dialog — Phase-4 RE (B10)

Static kismet (`C:\riseonlinepoc\zendecoded\Content\MMO`). The client sends several appearance records at entry/equip from its **saved local settings** (`MMOGameSetting` / `EquipHidingSave`), and the server is expected to mirror them to observers. No PII, no official address. Offsets are `mem 0x…`.

## B10 — appearance calls the client sends (helmet/wing hide, cape skin)

Source of truth = the client's own **Game Settings** (`isHideWings_Public`, `HideWings_OnlyYou`, `HideWings`, the helmet-hide flags) persisted in `EquipHidingSave`. The client pushes them to the server so **other players see the right hide state** (the `MultiCast*` mirrors). These are fire-and-forget from the owner's view (no reply needed for the owner); the server's job is the broadcast.

| c2s record | Args | Sent by (client) | Mirror to observers |
|---|---|---|---|
| **`ServerHideHelmet`** | `(hide:int, slot:int)` | `SyncHelmetToServer` → `ServerHideHelmet(Conv_BoolToInt(hide), 1)` (slot **1** = helmet); also `ModularPlayerCharacter` ubergraph m0xd115 with `(HelmetItemNum, SlotItem)` | **`MultiCastHideHelmet(ItemID, SlotItem)`** (m0xd136) — applies the helmet hide on every client's copy of this pawn |
| **`HelmetHidingEquip_Server`** | `(hide:int, slot:int)` | `SyncCospHelmetToServer` → `HelmetHidingEquip_Server(Conv_BoolToInt(hide), 15)` (slot **15** = costume/cosplay helmet); also m0xf086 | (same helmet-hide multicast path) |
| **`ServerhideWing`** | `(hide:int)` | `SyncWingsToServer` → `ServerhideWing(Conv_BoolToInt(hide))`; also m0xd396 `(Item)` | **`MultiCastHideWing(ItemID)`** (m0xd3ae) — applies the wing hide on observers |
| **`ChangeCapeSkinBonusType`** | `(SelectedSkinType)` | `MMOPlayerController.Set_UI_Position` → `MMO_Native_Player.ChangeCapeSkinBonusType(EquipHidingSave.SelectedSkinType)` (m0x533c) | sets the cape-skin bonus type from the saved selection |

`ApplyWingsVisibility` (ModularPlayerCharacter) computes the local wing visibility from `isHideWings_Public` ∨ `HideWings_OnlyYou` ∨ `HideWings` ∨ `IsWingsHiddden` — i.e. the client both applies the hide locally and syncs it.

**Not in the client BPs → native (next pass, Ghidra):**
- **`ServerGetStatus`** — no kismet sender in `ModularPlayerCharacter`/`MMOPlayerController`/`MMOCharacter`; a native c2s (likely a status/stat refresh request at entry). Flag.
- **`ClientExternalBonusInfo`** — no kismet handler; a native s2c pushing external/event bonus info. Flag.

**Server rule:** accept `ServerHideHelmet(hide, slot=1)`, `HelmetHidingEquip_Server(hide, slot=15)`, `ServerhideWing(hide)` at entry and on the hide toggles, store the per-pawn hide flags, and **broadcast them to nearby observers** (the `MultiCastHideHelmet`/`MultiCastHideWing` equivalent) so other clients render the helmet/wing hidden; apply `ChangeCapeSkinBonusType(type)` to the pawn's cape-skin bonus. The owner needs no reply. `ServerGetStatus`/`ClientExternalBonusInfo` are to be characterised natively.

### Hiding the armour (`ServerHideArmor`, Task 35)

Read in the cooked packages; the whole path is proven.

- **Client.** The settings menu calls `MMOPlayerController_C.CosplayArmorHiding(Condition)`. It sets the own `IsArmorHiddden` and calls the pawn's `HideArmor2(item, slot)`, whose body (ubergraph 0xD1C2) is `ServerHideArmor(item, slot)`. The slot is 18 (`COSP_BREAST`) while a costume is worn, else 4 (the armour). The item is the costume's number or `EquipmentArray[4].ItemNum`, and 0 to hide.
- **Server body** (ubergraph 0xD1E3): `MultiCastHideArmor(ItemID, SlotItem)` with the same two values and no condition.
- **`MultiCastHideArmor`** (0xD204): the pawn's own client ignores it. An item other than 0 clears `IsArmorHiddden` and calls `ChangeLookItem(SlotItem, {item, 1000})`; 0 sets the flag and clears the look of slot 18.
- **The 0x03 entry.** The client writes the entry's armour byte unchanged into `IsArmorHiddden` (`MMOClient_Read0x03FullCharStruct` 0x1457ACC00): 1 = hidden, the opposite sense of the multicast's item, where 0 = hidden (`docs/phase-8/re-world-item-residues.md`, "Armour hide").
- **When the client sends it.** At the entry only while the option is on (item 0), and at every toggle of the option (0, or the worn item); never at a plain equip. The settings widget itself was not decoded; the handler bodies were.
- **Open (G-P4-174).** A player who wears neither armour nor costume and turns the option off sends item 0 too, so the request cannot be told from "hide".

The server keeps the flag (`is_armor_hidden` 1 when the item is 0) and answers with the multicast. It checks that the item is the one worn in the slot: the official body does not, and a changed client could show others any item.

## B10 neighbourhood — the dead-player dialog (revive here vs return to town)

`UserInterface/DialogPopup/DeadPlayerDialog` (a god-widget; dead-specific logic below). It is the player death/respawn dialog (there is **no revive item** — see `re-combat.md` RE-17 closure). Records it sends to `MMOPlayer_Character`:
- **`RegeneServer()`** (m0x52a) — the **respawn/regenerate** action behind the `reSpawnBtn` ("Respawn", switched to "OK" in some states). This is the return-to-respawn record.
- **`ServerRegeneSkillIsOkey(bool)`** — **accept (`true`, m0x4f6) / decline (`false`, m0x5b8, m0x978)** an offered regeneration (a resurrect-skill offer, e.g. a priest's revive — the "revive here" acceptance). The branch at m0x4e8 chooses `ServerRegeneSkillIsOkey(true)` vs `RegeneServer()` on an int compare (the offer state).
- Gated by s2c **`ClientCheckEventOrPvp(IsInEventOrPvp, IsTownAllowed, IsRegenDlgAllowed, IsSkorTablosuAllowed)`** (m0x82a): the dialog shows the regen option only when `IsRegenDlgAllowed`; event/PvP maps restrict town return / regen / scoreboard. So **what the client waits for** is this `ClientCheckEventOrPvp` answer to decide which buttons are offered.

**Server (cross-check `crates/ro-game/src/death`):** serve `RegeneServer()` (respawn at bind/town) and `ServerRegeneSkillIsOkey(true/false)` (accept/decline a resurrect offer), and push `ClientCheckEventOrPvp(inEventOrPvp, townAllowed, regenDlgAllowed, scoreboardAllowed)` to gate the dialog. The exact "revive-here-cost vs town" split (which button is which, any item/gold cost) is the remaining detail — confirm against the server's death module and/or a live death.
