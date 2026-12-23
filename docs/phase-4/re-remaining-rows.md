# Remaining phase-4 rows — 13 T35 questions (static RE 2026-12-21/22)

Param shapes from Ghidra decompiles of the exec-thunks (FFrame readers: `FUN_1416c9f60`=FString, `FUN_14160e4e0`/`FUN_141686b40`=byte, `FUN_141686a90`=bool, `FUN_1416870c0`=int32, `FUN_1416877a0`=int64, `FUN_1416ab140`=struct). Thunks tail-call a vtable slot (the `_Implementation`/send).

## 1. Locomotion — `ServerChangeLocamatif` / `MultiChangeLocamatif`
- **`ServerChangeLocamatif(State: LocamatifEnum)`** — c2s Server RPC on `ModularPlayerCharacter` (called from the character ubergraph on an emote/posture input). **`MultiChangeLocamatif(Type: LocamatifEnum)`** — the NetMulticast that every client runs to apply the posture. Both are event stubs → the ubergraph body: the server validates then multicasts; `MultiChangeLocamatif` on a client sets the locomotion/anim posture.
- **`LocamatifEnum`** (BP, `blueprint.toml`): **BasiniEg 0** (head-bow/kneel emote), **Walk1 1**, **Walk2 2**, **Default 3** (MAX 4). These are the walk/posture styles.
- **`NativeLocomatifState`** (`character.toml`): idle 0, sit 1, … — the native-side locomotion *state* (the sit state etc.), **distinct** from `LocamatifEnum` (the player-chosen walk style). Server body = gate (alive, not mounted?) + `MultiChangeLocamatif`; the only observable write is the multicast posture.

## 2. Flight — `UcusDurum(Durum: bool)`
**CORRECTION (T35 impl, native+cooked-BP read):** `UcusDurum(Durum: bool)` has **NO sender in `ModularPlayerCharacter`** — it is not a c2s the character emits. (My earlier "called UcusDurum(true)/(false) from the ubergraph" was wrong — those are the event node/handler, not a send.) It is the flight-state applier (triggered elsewhere / server-driven); "Ucuş Durum" = flight state. Treat as a state toggle, not a character c2s.

## 3. Auto-loot options — `Server_SetAutoLootingOptions` / `Client_SetAutoLootingOptionsResult`
- **c2s `Server_SetAutoLootingOptions(AutoLootSettings)`** @0x145567FA0 — the struct holds **two int arrays** (`ItemKindList[]`, `ItemClassList[]` — the allowed kinds/classes) + flags (`IsCounteableLoot` byte, `MinSellPrice`). (The thunk unpacks both TArrays and the trailing flags.)
- **s2c `Client_SetAutoLootingOptionsResult(AutoLootSettings)`** @0x145514850 — the **same struct echoed back**. So **an echo IS expected after every set**; the client applies the filter **from the result** (the auto-loot engine + the UI both read the echoed settings — not UI-only). The server stores the options and echoes them; auto-loot (`TyLooatMagic`/normal loot) then honours `ItemKindList`/`ItemClassList`/`IsCounteableLoot`/`MinSellPrice` server-side (the client's `CheckLootOptions`, §re-mount-pet §16, filters by the same).

## 4. Rune socket 0x40 (details)
- **c2s `SendRuneSystemPacket` @0x14555ED90 → `FMMOClinetSocket_SendRuneSystem_0x40(byte a, byte b, byte c)`** (TCP **0x40**). The 3 bytes are the **action + two slot selectors** (op = socket/remove/upgrade; item-inventory-slot; rune-stone-slot / socket-index). BP callers = the rune-socket window (the UI that calls `SendRuneSystemPacket`; grep the rune widget to pin the exact window + which byte is which — the widget labels them). Client gates before send: `IsRuneStoneItem`/`IsRuneableItem`/`IsHavingAnyRuneSlot`/`IsHavingSameRune`/`GetRuneStoneGroupType`/`IsExpiratedRuneGradeUpdateScroll` (re-sets-runes T35 section).
- **s2c `OnRuinUpdatePacket`** carries the result; its per-`ErrrorCode` texts + the `IsBurnMaterial` flag (whether the material burned on failure) live in the **rune widget BP** (not enum-bound natively) → read the rune UI BP for the text table.
- Which **`DT_*RuneValue`** table a kind/slot draws from, and the **`LimitedSlot`** rule (a socket limited to a rune category) = the rune DataTables (`DT_...RuneValue`) → export from the PAK (`ERuinType` keys). The `RuinSlotDetails.SlotType` = `ERuinType`; `LimitedSlot` gates which `ERuinType` a given socket accepts.

## 5. Costume rune — `ServerKostumRuneItem` / `ClinetKostumRuneItem`
- **c2s `ServerKostumRuneItem(byte itemslot, byte ScrolSlot)`** @0x145562560 — socket a rune into a costume item: `itemslot` = the costume item's inventory slot, `ScrolSlot` = the rune-scroll slot. Sender = the costume-rune UI widget.
- **s2c `ClinetKostumRuneItem()` @0x1455177C0 / `OnClinetKostumRuneItem`** — applies the costume-rune result (updates the costume item's `ItemRuinSlot`); fires the BIE so the UI refreshes. Same `ERuinType` model as gear runes, on the costume band (§A9 costume slots).

## 6. Roco items — `ServerPlayerRocoItem`
- **c2s `ServerPlayerRocoItem(byte itemslot, int ItemNum)`** @0x145563C80 — register/apply a "Roco" item from `itemslot` (ItemNum = the item id).
- Server side: **`NativeGameMode.SetPlayerRocoItems` @0x145570200** sets the player's Roco item set; **`GameManeger.UpdatePlayerRocoItem` @0x1455781D0** refreshes it. "Roco" = a dedicated player item collection (a cosmetic/companion "Roco" feature — a persisted per-player item list, like the animal/mount list but for Roco items). The client sends the chosen item+slot; the server stores it in the player's Roco set and refreshes. (Exact Roco gameplay effect = the Roco DB/feature; the records are the set/update pair.)

## 7. Item link / shout — `Server_UserItemShowWithRegion`
- **c2s `Server_UserItemShowWithRegion(FString Message, int ItemId, int count, int duration, int rentalTime, int expiration, byte ItemFlag, RuneDetails struct, byte iType, byte iChatType)`** @0x1455EE2D0 — link an item into chat/shout with its full detail. **CORRECTION (T35 impl):** the 4 ints after `ItemId` are **`count`, `duration`, `rentalTime`, `expiration`** (the item's instance fields, as in the catalog) — NOT serial/rune ids. `ItemFlag` = the item flags; `RuneDetails` = the socketed-rune block; **`iType` is the constant `17`** (a fixed type tag, **not** `EShoutItemInfoType`); **`iChatType`** = the chat channel the link posts to.
- **s2c**: the broadcast rides the chat path (**0x27 `chat_item_link`** carries the linked item to the channel's viewers). **`Client_GetItemInfoShoutMsg(FString, FString, ItemInfo, byte EShoutItemInfoType)`** @0x1455D5070 → `OnGetItemInfoShoutMsg` shows the item-info popup when a shout/link is received/clicked (the two FStrings = sender + message, the struct = the item detail, the byte = `EShoutItemInfoType`). Clan variant: `NativeGameMode.ClanSend_SendItemInfoShoutMsg` @0x14550FE90. So: `Server_UserItemShowWithRegion` is the c2s; the chat link (0x27) is the broadcast carrier; `Client_GetItemInfoShoutMsg` is the detail-popup push.

## 8. `Server_PossesObject(int64 PossesObject)`
@0x1455EC300 — c2s to **possess a world object** (the int64 = the object's IRep/registry id). Used for fishing (possess the fishing float / fishing spot) and other interactable world objects. Sender = the fishing / object-interaction path (`MMOFishingArea`, re-professions). Server validates the player may possess that object and binds it.

## 9. TCP 0x11 `actor_flag_update` (c2s)
- **`FMMOClinetSocket_Send0x11_ActorFlagUpdate`** @0x14576ED50 — c2s, writes opcode **0x11** + **`slot_flag`** (byte, from pawn+0x14), **`item_instance_id`** (u32, from `param_1[2]`), **`kind_flag`** (byte, from pawn+0x15). So the record is `(slot_flag:byte, item_instance_id:u32, kind_flag:byte)`. Sent when an item's actor-level flag changes — `slot_flag` = the slot the item sits in, `item_instance_id` = the item's instance/serial, `kind_flag` = the flag/kind being set (e.g. a seal/lock/active state). Gated on the actor being valid and net-ready.

## 10. `Server_ScanRuneRates()`
@0x1455EC900 — **not a defined function in the client image** (no body resolved); a parameterless request. Given the name and the rune-rate context, it is a **GM/debug** call (dump the current rune socket/upgrade success rates); the reply (if any) is a GM-only rune-rate readout. Treat as GM-only (phase 8); no player path.

## 11. `Client_ClanCapeSkinUpdate(byte nCapeSkinID)` / `OnClanCapeSkinUpdate`
@0x145512D90 — reads one byte `nCapeSkinID`. **Confirmed: this is the CLAN cape (emblem) skin id** — the clan's cape design. → **move to phase 6 (clan)**; it is a clan-cosmetic push, not a personal item.

## 12. `ClientUpdateAnimal(bool isfind, CharacterAnimals Info)` — isfind effect
@0x1455125E0, `_Implementation` at **PC vtable+0x1178** (0x149EC3460+0x1178). The thunk reads `bool isfind` + a `CharacterAnimals` struct. **CORRECTION (T35 impl, native+cooked-BP read):** **`isfind=true`** → **replace the existing `PlayerAnimals` (+0x2990) entry with the SAME `ItemID`** (match by ItemID, overwrite it); **`isfind=false`** → **append** a new entry. Confirmed that **both the native handler and the Blueprint append on `false`** (my earlier "add"/"update in place" was right in spirit; precise rule = replace-same-ItemID on true, append on false). Paths: after a registration (`ServerPlayerAnimalExchange` → `ClientUpdateAnimal(false, newEntry)` appends), and after an expiry/change (`ClientUpdateAnimal(true, changedEntry)` replaces the same-ItemID entry). Whole list via `ClientReciveAnimalsInfo` (re-mount-pet §A8/§13).

## 13. `RobBagExpansionSlots(int iBagIndex)`
@0x14555A9E0 → vtable+0xde0. Reads one int `iBagIndex`. ("Rob" = this codebase's loot/grab prefix, cf. `RobItem`=loot.) It **claims/unlocks the expansion slots of bag `iBagIndex`** — the extra inventory bags (`iBagIndex` = which bag, 0..n). Intended server effect: validate the player owns a bag-expansion entitlement/item for that bag, unlock its extra slots (grow `InventoryArray` for that bag), and confirm. **CORRECTION (T35 impl):** it is **NOT sent by the bag/inventory UI** — its **only caller is the GM self page `WBP_RAP_SelfPage`**. So `RobBagExpansionSlots` is effectively a **GM** action (grant bag-expansion slots from the GM panel), not a player-facing bag-expansion purchase. (Phase 8 / GM, cf. re-gm.)

## Open (DT export / rune widget BP / GM / live)
- Q4: exact 3-byte roles of 0x40, the `OnRuinUpdatePacket` error-text table + `IsBurnMaterial`, the `DT_*RuneValue` tables + `LimitedSlot`, and the `ERuinType` value set → rune widget BP + DataTable export.
- Q6: the Roco feature's gameplay effect (Roco DB).
- Q10: `Server_ScanRuneRates` is GM/undefined — confirm server effect in re-gm.
- The `EShoutItemInfoType` value set (Q7) and the AutoLootSettings struct exact field offsets (Q3) → a live `read_functions`/enum read when the client is open.
