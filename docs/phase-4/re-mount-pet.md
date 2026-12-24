# Task 13 — Mounts & pets (MAGIC_TYPE18 summon, mount/dismount, pets, registration, expiry, loot)

Static RE (kismet of `ModularPlayerCharacter`, `AI/Pet/pet`, `Mount_Pets`; the client UFunction→native map `data/ufunction-native-map.json`; one Ghidra decompile) + **live read 2026-12-21** (UE5Dumper injected, client on local LAN server only — 192.168.1.103 zone 22000/8443/2096, **no official address**; all reads read-only). No PII, no PAK key. One section per action, each with the c2s record + field layout, the server checks the client implies, and the s2c records / replicated properties the client needs.

## 0. Objects, native addresses, replicated fields (reference)

**Native UFunctions (image_base 0x140000000; each a *unique* address = a real body, not the shared 274-name thunk 0x1416C3720):**

| Function | Addr | Role |
|---|---|---|
| `MMOClinetObjectMng.SendPlayerChangeMount` | 0x14555E8E0 | ~~c2s 0x33 mount toggle~~ **DEAD — 0 callers in the client (see §2 correction 2026-12-21); not the live mount path** |
| `MMO_Native_Player.OnChangeMount` | 0x1455504F0 | apply mount change locally |
| `MMO_Native_Player.GetMount` | 0x14552E130 | current mount getter |
| `MMO_Native_Player.IsGetMount` | 0x145543460 | is-mounted |
| `MMO_Native_Player.IsGetPet` | 0x145543490 | is-pet-out |
| `MMO_Native_Player.SetMount` | 0x14556E020 | set mount |
| `MMO_Native_Player.SetPetId` | 0x14556FBC0 | set active pet id |
| `MMO_Native_Player.GetMountBoostSpeedValue` | 0x14552E150 | mounted speed (returns `DT_MountInfoDB[item].Speed`) |
| `PlayerControllerNative.ServerPlayerAnimalExchange` | 0x1455635B0 | **c2s** switch active mount/pet |
| `NativeGameMode.SetPlayerAnimals` | 0x14556FC50 | server set of the owned list |
| `GameManeger.UpdatePlayerAnimals` | 0x145577D70 | server refresh of the owned list |
| `GameManeger.GetPlayerAnimals` | 0x1455309B0 | owned list |
| `GameManeger.GetPlayerAnimalsWithAINCID` | 0x145530AB0 | owned list by AI-NC id |
| `ClientUpdateAnimal` (`OnClientUpdateAnimal`) | 0x1455125E0 | **s2c** push one owned entry |

**Player-pawn fields (`ModularPlayerCharacter_C`, live offsets, byte):**

| Field | Offset | Type | Live value | Meaning |
|---|---|---|---|---|
| `IsMount` | 3256 | int32 | 0 | **replicated** mount id (0 = on foot, >0 = mounted; drives `Init Mount Player`) |
| `IsPet` | 3260 | int32 | 0 | pet-out flag/id |
| `m_IncreaseMountSpeed` | 5064 | int32 | 0 | additive mount-speed bonus (item/buff) |
| `PlayerAnimals` | 10640 | `TArray<CharacterAnimals>` | count 0 | the owned mounts+pets ("Pets & Mounts" window source) |
| `AIPet` | 13568 | obj (`Pet_C`) | null | the spawned pet actor |
| `IsMountTest` | 15057 | bool | true | debug/test mount flag (local) |

**`CharacterAnimals` struct** (`/Script/RiseOnline/CharacterAnimals`, 24 B — one owned mount/pet entry):

| Field | Offset | Type | Meaning |
|---|---|---|---|
| `ItemId` | 0 | int32 | the mount/pet item id (`800450xxx` for mounts) |
| `SkillId` | 4 | int32 | granted skill id (the summon magic) |
| `Level` | 8 | int32 | entry level |
| `Type` | 12 | uint8 | mount vs pet discriminator |
| `UnixExprationTime` | 16 | int32 | **Unix expiry** (0 = permanent) — drives the expiry action |
| `Flag` | 20 | uint8 | state flag |

**`DT_MountInfoDB`** (live): 48 rows, row struct `MountInfoDT` (`/Script/RiseOnline/MountInfoDT`), row key = `ItemNum` (`800450xxx`). Field layout (struct offset → field):

`Name`@8 (item-id str), `mesh`@24 (SkeletalMesh soft ref), `AnimInstance`@64 (per-mount AnimBP class), `LeftKneeLocation`@72 / `RightKneeLocation`@96 (rider IK), **`Speed`@120 (float — absolute mounted `MaxWalkSpeed`)**, `AttackLocation`@128, `MountLocation`@152 / `MountRotation`@176 (rider attach transform), `ItemNum`@200 (int, mirrors key), `Star`@204 (u8 rarity 2–5), `NameShow`@208 (display name), `Image`/`Image_Enable`/`Image_Big`@224/232/240 (UI textures), `MountNameplateCoordinate`@248, `CharacterSocketData`@272 (array, rider socket offsets), `Status`@288 (bool). Sibling row structs `MountInfoServerDT`, `MountInfoMobileDT`. Observed speeds: 900 (Chubby/Dino/Greathound/Ospi/Sierra/Rhino), 980 (Sirius, Wild Fang), 1000 (Sacred Horse), 1050 (Simba) — higher star ⇒ faster.

---

## 1. Summon a mount/pet from its item (MAGIC_TYPE18)

- The owned entry (`CharacterAnimals`) carries a `SkillId` = the summon magic, which is a **`MAGIC_TYPE18`** skill (mount/pet summon; see `docs/phase-3/task-31-magic-types-6-18.md`). Using/activating the entry casts that magic.
- Casting MAGIC_TYPE18 → the server resolves the actor and delivers it **s2c**: a type-18 → **0x03 actor-spawn** of the mount/pet actor (plus a `Command_Emote`), surfaced to BP by `OnSpawnPetActor(iNum)` (pet) / the mount mesh-swap path (mount, §2).
- **c2s record:** no dedicated "summon" opcode — it is the skill-cast path (the magic's cast record) keyed by `CharacterAnimals.SkillId`. **Server check implied:** the player owns the entry (`PlayerAnimals` has it), it is not expired (`UnixExprationTime`), and the normal cast gates.
- **s2c:** `OnSpawnPetActor(iNum)` (E367, Event, ubergraph 187472) spawns `Pet_C` → stored in `AIPet` (+13568). For a mount, the spawn drives `OnChangeMount`/`Init Mount Player` (§2). Owned-list state also pushed by `ClientUpdateAnimal` (§5).

## 2. Mount / dismount (via the MAGIC_TYPE18 skill — NOT 0x33)

> **⚠️ CORRECTED (2026-12-21, T13 implementer + Ghidra `get_function_callers`).** The client **never sends c2s 0x33**: `MMOClinetObjectMng.SendPlayerChangeMount` @0x14555E8E0 has a native body but **zero callers** anywhere in the client (dead/legacy), and no shipped Blueprint names `PlayerChangeMount`. **Mounting and dismounting both go through the entry's MAGIC_TYPE18 skill** (§1/§10a): casting it → `SocialSystemNativeComponet.Server_UpdateSkillType18` (c2s) → the server sets/clears the replicated `IsMount`; `Client_UpdateSkillType18` (s2c) and the `IsMount` replication drive the local applier below. There is no **c2s** 0x33 toggle. (The old "c2s 0x33 wire" claim rested on the decompiled-but-uncalled sender body; retracted.) **Note:** 0x33 does exist as an **s2c** record — it is the server→client *mount update* that sets `IsMount` and raises `OnChangeMount` (full layout in **§12a**); the dead function is only the client-side *sender*.

- **c2s record — the skill cast, `Server_UpdateSkillType18` @0x1455ED640** (SocialSystemComponent net index 5830-block), fired by casting the `CharacterAnimals.SkillId` from the skill bar (§1, §10a). `SendPlayerChangeMount`/0x33 is not used.
- **Server checks implied:** the player owns a mount entry and it is unexpired; not already in the target state; not in a state that forbids mounting (combat/dead/sitting — note `Init Mount Player(true)` sets `isCloseOturma=true`, i.e. mounting closes the sit path, see Q-SIT in `re-combat.md`).
- **s2c / replicated:** the server sets the **replicated `IsMount` (int32 @3256)** to the mount id (0 to dismount). Its change drives `OnChangeMount(Id)` (E262, Event, ubergraph 187997) → `Init Mount Player(bool)` (E151): on mount it calls `SetMountEnabled(true)`, attaches the rider via `GetRaceMountPos` + `DT_MountInfoDB` transforms, swaps the mount visual through `MountPlayer(NewMesh, NewAnimInstance)` (E231, from the row's `mesh`/`AnimInstance`), and sets `isCloseOturma=true`; on `false` it detaches and clears. (`IsMount` is the server→client carrier; `OnChangeMount`/`Init Mount Player` are local appliers.)
- **Mounted speed:** `GetMountBoostSpeedValue` @0x14552E150 returns `DT_MountInfoDB[IsMount].Speed` (float, absolute `MaxWalkSpeed`, default 900), plus `m_IncreaseMountSpeed` (+5064) additive, then bounded by the net-driver run cap (`re-speed-blink` memo).

## 3. Dismount / dismiss

- **Dismount:** re-casting the mount's MAGIC_TYPE18 skill (or the server clearing it) → server sets `IsMount = 0` → `OnChangeMount(0)` → `Init Mount Player(false)` detaches. (Not a 0x33 toggle — see §2 correction.)
- **Dismiss a pet:** the pet actor (`AIPet`, `Pet_C`) is despawned when the server clears the active pet (`SetPetId`) and pushes `ClientUpdateAnimal` clearing the active entry, or removes the spawned actor (inverse of the 0x03 spawn). No dedicated client "dismiss" opcode was found — it is server-driven via the owned-list update.

## 4. Register a mount/pet item to the "Pets & Mounts" window

- Registration is **server-side**: using the mount/pet *scroll item* adds a `CharacterAnimals` entry to `PlayerAnimals` (set by `NativeGameMode.SetPlayerAnimals` @0x14556FC50 / refreshed by `GameManeger.UpdatePlayerAnimals` @0x145577D70).
- **s2c:** `ClientUpdateAnimal(isfind:bool, CharacterAnimals)` @0x1455125E0 pushes the new/updated entry (`isfind` = entry exists) → the client adds it to `PlayerAnimals` (+10640).
- **Client side (`Mount_Pets` widget):** UI-only — it builds the list from `PlayerAnimals` + `DT_MountInfoDB` (`Mount_CreateWidget` per slot, `ActiveTrue`/`CountActive`, `Get Mount Info Integer/String/Unix`). It carries **no network send** (whole-asset grep clean apart from unrelated aggregated forwarders). So registration is not a widget record; it is the item-use path + the `ClientUpdateAnimal` push.

## 5. Register an item into the P list (`ServerPlayerAnimalExchange`)

> **⚠️ CORRECTED (2026-12-21, T13 implementer).** `ServerPlayerAnimalExchange` is **not** a "switch active" call — it is the **registration/apply** call sent by the right-click registration dialog `Mount_Apply_Info` (confirmed: both apply paths in `ExecuteUbergraph_Mount_Apply_Info` @0x136ec/0x13f03 call `ServerPlayerAnimalExchange(IntToByte(slot), self.ItemID)`; the live log saw it for inventory slots 3, 4, 23, 24). It consumes the item and adds the `CharacterAnimals` entry to the P list. There is no separate "switch active" RPC — the active mount/pet is chosen by **casting the entry's MAGIC_TYPE18 skill** (§1), not by this call.

- **c2s record — `PlayerControllerNative.ServerPlayerAnimalExchange(itemslot: u8 (TEnumAsByte), ItemNum/ItemID: i32)` @0x1455635B0** (NetReliable|NetServer): register the item at `itemslot` (its `ItemID`) into the P list.
- **Server checks:** the slot holds a registerable mount/pet item; consume it (`EItemDeleteOperationType::DeleteOperationShopAnimal` = 5, §10a) and append the `CharacterAnimals` entry.
- **s2c:** `ClientUpdateAnimal(isfind, Info)` pushes the new/updated entry (and `ClientReciveAnimalsInfo` the full list). Summoning/mounting from it is the skill cast (§1/§2), not this call.

## 6. Expiry

- Each owned entry carries `CharacterAnimals.UnixExprationTime` (int32 @16; 0 = permanent). The window shows the remaining time (`Get Mount Info Unix`). **Server:** when now ≥ `UnixExprationTime`, the server removes/flags the entry and pushes `ClientUpdateAnimal` (or `UpdatePlayerAnimals`); if it was active, the mount/pet is dropped (clear `IsMount` / despawn `AIPet`). No client record — purely server-driven by the Unix stamp.

## 7. Death, damage, zone change, channel change, gate, town return (mount-drop triggers)

These are **server-authoritative drops**: the server clears `IsMount` (→ `OnChangeMount(0)` dismount) and/or despawns `AIPet`, pushing the change via replication / `ClientUpdateAnimal`. In the client BP:

- **Death / damage:** no BP-named mount-drop handler on the character — the drop is native (the server clears `IsMount` on death; a damage-dismount, if any, is a server rule). Flag: the exact "damage dismounts" threshold is native/server, not in the client BP.
- **Zone / channel change, gate, town return:** the character has `LoadZone`/`LoadZoneClinet`/`UnLoadZone` (E192/193/522), `TeleportGateInterface` (E515), `SendTownInterface` (E438), `OnClientGateTeleportCostError` (E266). A zone/channel/gate transition re-possesses the pawn, so `IsMount`/`AIPet` are re-established from the server's state after the join (the mount persists only if the server re-sends it). No client-emitted "drop on zone change" record; it follows from the pawn re-spawn + the server's post-join state.

**All of §6–§7 reduce to: the server owns `IsMount` and `PlayerAnimals`; the client only reacts to the replicated `IsMount` and to `ClientUpdateAnimal`.**

## 8. Pet loot behaviour

The pet actor is `Pet_C` (`AI/Pet/pet`, stored in `AIPet` +13568). Auto-loot:

- **Range:** `GetLootNpc` scans `Pet_C.LootNpcList` (dead mobs that dropped loot) and keeps only those within **`GetDistanceTo ≤ 6000.0` uu (≈60 m)**; a loot NPC farther than 6000 is removed from the list. It picks the **nearest** one.
- **Seek:** `OnSetLootTarget` / `ChangeSeekTarget` steer the pet to the chosen `LootNpc` (follow via `BehaviorComponent` `OnBeginFollow`).
- **Pick-up:** on arrival the pet loops the NPC's loot and calls **`self.AIOwnerPlayer.AIGetLootItem(index, self.LootNpc)`** per item — i.e. it drives the **owner's normal loot request** (the same c2s loot path as manual looting, see `re-loot`/`zone-gameplay-loot`), not a pet-specific record. So: the pet picks up **whatever the owner is entitled to loot** from mobs within 60 m, one item at a time, through the owner's loot RPC. Gold is part of the same loot. **Server check:** the owner's normal loot-ownership rule (damage list / level gap) still applies — the pet cannot loot what the owner could not.

## 9. Transform (type-6) — not a mount/pet (kept for disambiguation)

The type-6 morph is its own RPC pair: c2s `Server_UpdateSkillType6` @0x1455EDC90 (~0x90-byte transform struct) → s2c `Client_UpdateSkillType6` @0x1455D7E80, applied via `OnTransformEvent` @0x145555870 (swaps mesh/skeleton). Not a MAGIC_TYPE18 spawn; listed so it is not confused with a mount.

## 10. Captures mined

Decoded capture logs under `C:/riseonlinepoc/captures` hold **no mount/pet record** (no 0x33, no mount/pet 0x03 spawn in the decoded `.md`/`.jsonl`): the `phase3-markers-*.md` has only regen/drop markers, and `social-records-*` is chat/auction. The official `proxy-20261210-*.pcapng` raw captures were **not** decoded for mount/pet this pass (no 0x33 isolated). So the 0x33 wire here rests on the **native-body decompile** (§2), not a capture. **Flag:** to byte-confirm the 0x33 payload and the mount/pet 0x03 spawn wire, decode a session where the player mounts (none captured yet).

## 10a. Registration, the P list, and the skill bar (T26 follow-up — the user is right)

The user's recollection is **correct**, and it corrects the earlier "it's an inventory item" framing: **a mount/pet never stays in the bag.** It becomes an entry in the owned-animals list (the "P" window), from which its **summon skill** goes on the skill bar; casting that skill brings the mount/pet. Settled statically:

- **Right-click "register" consumes the item.** The item-delete reason enum has a dedicated value **`EItemDeleteOperationType::DeleteOperationShopAnimal = 5`** (`catalog/enums/rise/item.toml`). Registering a mount/pet *scroll* uses the item up (delete-op 5) and the server adds a **`CharacterAnimals`** entry to the player's owned list. The item does **not** remain in the inventory.
- **Which record carries the list vs one entry (both s2c, UE RPCs — catalog `udp/rpcs`):**
  - **`ClientReciveAnimalsInfo(NewPlayerAnimals: array<CharacterAnimals>)`** (`MMOPlayerCharacter_C`, NetReliable|NetClient) — the **whole owned-animals list** (`value_source character:animals`), sent on login / when the P window needs the full set. It fills `PlayerAnimals` (pawn +10640).
  - **`ClientUpdateAnimal(isfind: bool, Info: CharacterAnimals)`** (`PlayerControllerNative`, NetReliable|NetClient) — a **single add/update** (`isfind` = the entry exists) after a register/expiry/change.
  - **Not 0x31** — that is the event-room block (`re-events`); animals ride these two UE RPCs, not a TCP opcode.
- **Register the item into the P list = `ServerPlayerAnimalExchange(itemslot: u8 (TEnumAsByte), ItemNum/ItemID: i32)`** (c2s, NetReliable|NetServer), sent by the right-click registration dialog `Mount_Apply_Info` (§5 correction). `itemslot` = the inventory slot of the scroll, `ItemID` = its item number. **This is the register/apply, not an "activate/switch".** (CORRECTED 2026-12-21: the earlier "switch active" reading was wrong.)
- **A bought animal can arrive with no item.** Because the entry is a server-side `CharacterAnimals` and the shop path uses the `DeleteOperationShopAnimal` grant, a purchased mount/pet can be pushed straight into the list via `ClientUpdateAnimal` / `ClientReciveAnimalsInfo` **without ever being an inventory item** — it simply appears in the P window.
- **P window → skill bar → summon.** Each `CharacterAnimals` entry carries a **`SkillId`** (§0: the summon magic, a `MAGIC_TYPE18` skill). In the P window (`Mount_Pets`) you drag the entry's **`SkillId` onto the skill bar** (`SkilBarCoklu`); **casting that skill is the summon AND the mount/dismount** (MAGIC_TYPE18 → `Server_UpdateSkillType18` → server sets/clears `IsMount` / spawns the pet → `OnSpawnPetActor`/`OnChangeMount`, §1–§2, §12). So: *register with `ServerPlayerAnimalExchange` (consume item) → entry in P list → drag its skill to the bar → cast it to summon/mount, cast again (or server clear) to dismount*. **No c2s 0x33 is ever sent** (CORRECTED 2026-12-21: `SendPlayerChangeMount` has zero callers; the earlier "0x33 to mount/dismount" was wrong).
- **How many entries:** `PlayerAnimals` is a dynamic `TArray<CharacterAnimals>` (no fixed size in the struct); any per-character or per-type cap (mounts vs pets) is **server-side** — not a client constant (flag).

## 11. Open / confirm-live

- The mount/pet **0x03 spawn wire** (how the client tells mount from pet; actor class + follow params) — byte layout still from BP relay only; capture or a native dig would byte-confirm.
- The **damage-dismount** rule (if any) and the exact **death** mount-clear are native/server, not in the client BP.
- `ServerPlayerAnimalExchange` param layout (the selected entry key) — address known @0x1455635B0; a decompile would give the exact arg.

## 12. What spawns the pet (and mount) actor on the client — G-P4-83 (static, 2026-12-21)

**Pet — `OnSpawnPetActor(iNum)` is the record that makes a pet appear.** It is a Blueprint event on `ModularPlayerCharacter_C` (E367, `Event`; the native `MMO_Native_Player.OnSpawnPetActor` is a BlueprintImplementableEvent — a bare exec-thunk, body in the BP). Its handler (ubergraph, decoded):

1. `if IsValid(self.AIPet)` → `DynamicCast<Pet_C>(self.AIPet).K2_DestroyActor()` — **destroy the existing pet** first (so a re-summon swaps it).
2. Look up the pet DataTable row by **`iNum`** (the pet number), then `BeginDeferredActorSpawnFromClass(self, Pet_C, transform, …)` and set on the new actor: **`PetName`** (row.PetName), **`LootRadius`** (row loot radius — the pet's pickup range, cf. §8), **`SpawnSSid = row.PetID`**, **`Instigator = self`** → `FinishSpawningActor` → **`self.AIPet`** (pawn +13568).

So the pet is a **client-spawned `Pet_C` actor** stored in `AIPet`; **`iNum`** is the single argument = the pet's DT row key (its PetID), and the visual/name/loot-radius come from the pet DataTable, not the wire. `MMOSpawnPet` (E222) is the small forwarder that raises this.

**What triggers `OnSpawnPetActor` — investigated 2026-12-21 (T13 follow-up), not fully resolved statically; here is what is ruled in/out:**
- **`SetPetId` @0x14556FBC0 writes the pet id to `IsPet` @+0xCBC (3260)** — exactly analogous to `SetMount`→`IsMount` @+0xCB8. So the pet id lives at +0xCBC, server-set.
- **`OnSpawnPetActor` is a `BlueprintImplementableEvent`** (native `MMO_Native_Player.OnSpawnPetActor` on the shared 0-script thunk `0x1416C3720`); its FName strings (`0x149dc8040`/`0x149dc9cc0`, ASCII "OnSpawnPetActor") have **zero code xrefs**, so it is **not** raised by a `FindFunction("OnSpawnPetActor")` call. It is raised either by the engine's RepNotify dispatch (if `IsPet` is `ReplicatedUsing=OnSpawnPetActor`) or by a cached-UFunction `ProcessEvent` set up at class registration — neither leaves an inline string xref.
- **It is NOT the generic skill executor.** `MMO_Native_Player.ExecuteSkill` @0x14551EFF0 → `ExecuteSkill_body` @0x145785060 looks up the MAGIC row (`g_MAGIC_TABLE_TMap` by magic id) and dispatches on the row's **exec-type at +0x80 and +0x84 (values 0–5 only: none / skill1 / skill2 / buff3 / buff4 / buff5)** — there is **no type-18/summon case**, and the trailing data struct `param_5` (4 ints + a vector) is read **only as the buff target location** by the type-3/type-5 branches. So the "4 trailing bytes" of a landed skill feed buff location, **not** a PetID, and the generic cast landing does not spawn the pet.
- **`Client_UpdateSkillType18`** (`SocialSystemNativeComponet`, one of the `Client_/Server_UpdateSkillType1..9,18` pair family) is the **GM skill-editor** RPC (it carries a MAGIC_TYPE18 DB row), **not** the per-cast summon result — correcting the earlier attribution.
### 12a — the carrier is a TCP s2c record, NOT replication (T13 implementer, 2026-12-21)

The T13 implementer's Ghidra evidence corrects the replication guess: **`IsMount` and `IsPet` are NOT UE-replicated** (both absent from `ModularPlayerCharacter_C`'s net-field table, whereas `m_bInvisibilityType`, `m_bResHpType`, `hp` are present), so there is **no RepNotify**. The mount reaches the client over **TCP**, and the pet almost certainly the same way:

**s2c 0x33 (mount) — layout decoded.** Dispatch routes opcode 0x33 to `MMOClient_Handle_0x33_PlayerChangeMount` @**0x14563FF50** (so **0x33 is s2c, not c2s** — another correction to the old §2). The handler reads, in order:
- **`[i32 value]`** at +0 (the mount value — the mount item num / change; 0 = dismount),
- **`[i64 target_actor_IRep]`** at +4 (the target actor's network id; resolved via `MMOClient_ResolveActorByRegistry(reg, RepType=0 PlayerRep, IRep)`),

then posts the mount BP event to the resolved pawn (`MMOClient_PostActorBPEvent`, descriptor thunk `0x145634030` → applier) → `OnChangeMount` writes `IsMount` @+0xCB8 and the mount speed/state (`FUN_1457a2480` sets the run value / `+0x197`). **Because the target is addressed by IRep, the same 0x33 updates any player → observers see another player's mount.** (The 0x03 full-char struct also carries `mount_item_num` at struct-offset +0xCB8, next field `is_helmet_hidden` at +0xCC2 — there is no +0xCBC/pet field in the 0x03 struct.)

**The dispatch table** is at `.data` ~`0x153604xxx` as `{handlerStart_rva, handlerEnd_rva, meta_rva}` triples, handlers laid out contiguously in `0x14563Fxx…0x146409xx`; the 0x33 entry is at `0x153604f0c` (= RVA 0x0563FF50). The third RVA is shared metadata, not a name, so handlers are not individually labelled in the image.

**Pet handler — RESOLVED: there is NO pet s2c handler (byte-search, 2026-12-21).** Using a bounded exact byte search (`search_byte_patterns`; its `mask` arg is broken, so exact patterns only), the disp32 `BC 0C 00 00` (= offset 0xCBC) was scanned image-wide and mapped to instructions. In the **entire s2c handler block `0x14563F000–0x145641000` there is not a single reference to 0xCBC** — so, unlike the mount (0x33 writes +0xCB8), **no s2c TCP handler writes `IsPet` (+0xCBC) or spawns the pet.** The only real `+0xCBC` accesses in the whole `MMO_Native_Player` code are:
- **`SetPetId` @0x14556fc32** — `mov [rsi+0xCBC], eax`, the BlueprintCallable setter (write);
- **one read** at `0x1455434a1` — `cmp dword ptr [rcx+0xCBC], imm8`, an "is a pet active?" check.
(The other `BC 0C 00 00` hits near the pawn code are false positives: `mov r12d, 0xCBC` as an immediate at 0x1455c72a4, and `jz`/`jmp` rel32 displacements of 0xCBC at 0x145776120/0x1455bbcdf — not field accesses.) Sanity check: the method correctly finds the mount write `89 86 B8 0C 00 00` (`mov [rsi+0xCB8], eax`) at `0x14556e090` in `SetMount`.

**Conclusion:** the pet is **not** carried by a dedicated wire record in this client — there is no 0x33-style pet opcode to decode. `IsPet` (+0xCBC) is written only by `SetPetId` (invoked from Blueprint/native-via-ProcessEvent), and `OnSpawnPetActor` is raised from the BP summon path, **not** from a TCP handler and **not** from the generic skill executor (§12). This matches the server side (no pet record emitted) and the Node prototype (nothing on +0xCBC): the pet-on-wire is simply unimplemented as a standalone record. **Most likely real architecture:** the owner spawns its `Pet_C` locally through the summon BP (SetPetId + OnSpawnPetActor), while **observers see another player's pet as an ordinary server-spawned, network-replicated `Pet_C` actor** (a separate actor channel), not via the owner's +0xCBC. To confirm the observer path and the summon trigger, the live check is still the cleanest (summon a pet; watch `IsPet` @+0xCBC and `AIPet` @+13568 on the owner, and whether a `Pet_C` actor channel opens for an observer) — client closed now.

**Mount — no separate actor; it is `IsMount` + a mesh swap.** `SetMount(Id)` @0x14556E020 is the BP-callable setter that writes the int `IsMount` @+0xCB8 (3256) = the mount id (0 = none, >0 = mounted); on the wire it is set by the **s2c 0x33 record** (§12a), **not replication**. The pawn BP keys everything on **`IsMount > 0`** (`GetNativeAnimStateInstance`, `UpdateAnimData`, `Init Mount Player`): on a non-zero value `OnChangeMount(Id)` (E262) → `Init Mount Player(true)` attaches the rider (`GetRaceMountPos` + `DT_MountInfoDB` transforms) and swaps the mount mesh via `MountPlayer(NewMesh, NewAnimInstance)` (E231) from the row's `mesh`/`AnimInstance`. The native `OnChangeMount` body is the stripped BP-event stub (vtable+0xED0 = the shared no-op `0x1412B41B0`), i.e. all mount visuals are in the BP.

**How observers see another player's mount/pet:**
- **Mount:** NOT replication (§12a — `IsMount` is absent from the net-field table). The **s2c 0x33 record carries `[i32 value][i64 target_actor_IRep]`** and is applied to the pawn the IRep resolves to, so the server sends it for any player and **every observer's client** runs `IsMount > 0` → `OnChangeMount`/`Init Mount Player` and shows that player's mount mesh.
- **Pet (differs from mount):** the OWNER's `Pet_C` is spawned **locally** by `OnSpawnPetActor(iNum)` → parented via `InitializeSpawnerData(owner, OwPlayerID, OwPartyID, OwClanID)`; `AIPet` (+13568) holds the handle. But there is **no pet s2c handler and no +0xCBC on the wire** (§12a) — so the owner's path is BP/summon-driven, not a 0x33-style record. For an **observer**, the pet is therefore most likely an **ordinary server-spawned, network-replicated `Pet_C` actor** (its own actor channel), independent of the owner's `IsPet`/+0xCBC — to be confirmed live (does a `Pet_C` channel open for an observer?). (`Pet_C.GetLootNpc` / `AIOwnerPlayer` are client-side, §8.)

**Pawn offsets (live-confirmed 2026-12-21):** `IsMount` +0xCB8 (3256, mount id), `IsPet` +0xCBC (3260), `AIPet` +13568 (spawned `Pet_C`), `PlayerAnimals` +10640 (owned list), `IsMountTest` +0x3AD1 (15057).

## 13. LIVE — A8 mount values + the pet "no spawn record" bug (2026-12-21, G-P4-83)

Game PID 30200, local server 192.168.1.103 (netstat-verified, no official), read-only. Char = the observation Priest (character_id 3), Dorion. Pawn `ModularPlayerCharacter_C` @0xA0AA0000. Cross-checked against the local server console log (`tmp/p4-server-console.log`, build d70957b1).

### 13.1 A8 — registration + ride (confirmed live)
- **`PlayerAnimals` (+0x2990 / 10640): 8 entries**, `CharacterAnimals` stride 24 B. Live field order confirmed: `ItemId@0, SkillId@4, Level@8, Type@12(u8), UnixExprationTime@16, Flag@20(u8)`. The 8 ItemIds (= the 8 "mount or pet registered" log lines 21:19:06–23, in order): 508149330, 508149140, 800450110, 800450350, 508149350, 508149250, 800450100, 800450230. All have **Level=0, Type=0, Flag=0**; each `UnixExprationTime` ~1800469146–163 (set at registration).
- **`IsMount` (+0xCB8 / 3256) is the mounted item id, not a bool.** Live = **800450350** = entry i=3 exactly; server log `21:19:33 mount changed mount_item=800450350` matches. 0 = on foot (log shows `mount_item=0` on dismount). `IsMountTest` (+0x3AD1) = true.
- **Mounted `MaxWalkSpeed` = 1100.0** (unmounted base 450). `m_IncreaseMountSpeed` (+5064) = 0, so no additive bonus stacked; 1100 is `DT_MountInfoDB[800450350].Speed`. (`cmc+0x101c` speed-buff multiplier not sampled this pass — no buff active; it multiplies on top of 1100 when a speed buff runs.)

### 13.2 The mount/pet discriminator is the ITEM, not `CharacterAnimals.Type`
`Type` (@12) is **0 for all 8 entries**, including the one the user cast as a pet (508149330). The server distinguishes by **item id / item data**: `508149xxx` → pet (log `pet changed … pet_item=508149330`), `800450xxx` → mount (`mount changed mount_item=800450350`). So a server that keys mount-vs-pet off `CharacterAnimals.Type` would be wrong — key off the item. (Correction to the §0 table's "Type = mount vs pet discriminator".) The user's 8 = 4 pets (508149330/140/350/250) + 4 mounts (800450110/350/100/230).

### 13.3 The pet bug — why no pet appears
**Server side (log):** the pet cast arrives and is classified correctly — `21:19:39 pet changed (no record: its spawn record is not known) character_id=3 pet_item=508149330` (again at 21:23:36). The server knows it is a pet change but **has no spawn record to emit**, so it sends nothing.

**Client side (live):** nothing fired — `IsPet` (+0xCBC) = **0**, `AIPet` (+13568) = **null**, and **no live `Pet_C`** in the world (only `Default__Pet_C` template). So the client never ran its pet-spawn path, consistent with the server emitting no record.

**What the client's pet-spawn path IS (static):** a pet is created on the **owner's own client** by the BlueprintImplementableEvent **`OnSpawnPetActor(iNum)`** (native→BP; native thunk 0x1416C3720) in `ModularPlayerCharacter`: `BeginDeferredActorSpawnFromClass(self, Pet_C, MakeTransform, …)` → `FinishSpawningActor` → **`self.AIPet = <Pet_C>`** → **`InitializeSpawnerData(self, OwPlayerID, OwPartyID, OwClanID)`** (parents the pet to the owner for client-side ownership/loot checks). `SetPetId` (native @0x14556FBC0) sets `IsPet` (+0xCBC). So for the OWNER the pet is a **client-local** actor parented to the owner — not an independent networked actor on the owner's own view.

**It is NOT a 0x33-style record.** `MMOClient_Handle_0x33_PlayerChangeMount` @0x14563FF50 decompiled: reads `[i32 mount_id][i64 target_actor_IRep]`, resolves the actor, posts **only** `OnChangeMount` (invoker 0x145634030) with the mount id — **no pet branch, no sub-type field**. With §12a (no pet-specific s2c handler; `0xCBC` absent from the handler block), **there is no dedicated pet opcode in this client build.** So `OnSpawnPetActor` is triggered by some *other* native path, and that trigger is the missing piece the server must reproduce.

**Open (focused next pass, no live client needed):** pin the exact native caller of `OnSpawnPetActor` — the two candidates are (a) the **MAGIC_TYPE18 cast-answer path** (`Client_UpdateSkillType18` / the pet skill's client handler calling it locally on the owner) vs (b) the peer's **actor-list `unit_type=3` (UnitPet)** path (server spawns the pet as an ordinary actor entry, client spawns the visual for it). Evidence so far leans (a) for the owner's own view (the owner spawns `Pet_C` locally via `OnSpawnPetActor`, parented by `InitializeSpawnerData`), with (b) plausible for how **observers** see another player's pet. The FName-xref route is a dead end (name-pool indexed); pinning it needs tracing the pet skill's `MAGIC_TYPE18` client cast handler and/or `GetUnitType` (@0x14553A9E0) consumers. Until then the server fix is: emit whatever record makes the owner's client run `OnSpawnPetActor(iNum)` for `iNum` = the pet.

### 13.4 Auto-loot (static; live pending a pet existing on the client)
`Pet_C.GetLootNpc` (client-side, §8) picks the nearest dead monster in its radius and calls **`AIOwnerPlayer.AIGetLootItem(index, LootNpc)`** — i.e. the **owner's normal loot path**, so a pet's auto-loot would send the **same c2s loot record as a manual pick-up** (owner-driven), not a pet-specific record. (Exact c2s opcode + fields of `AIGetLootItem`, its cadence, and whether gold is included = a focused kismet trace, queued.) This matches the server already accepting the owner's loot requests within 45 m while a pet is out: once the pet is visible client-side, auto-loot rides the normal loot records. The "Magical Looter" fairy (item 800751000, slot 13) is a **separate** worn-item auto-loot (20 m) — its own scan loop and c2s record, to be settled in a focused pass (can be live if the user wears it).

## 16. The pet is CLIENT-DRIVEN on the owner — Follow(1) + GotoBox(11) via the shared BehaviorComponent (static, 2026-12-21, G-P4-83 group)

Decoded from `Pet_C` = `AI/Pet/pet` (kismet) + `Default__DropBox_C` (A10). This answers "is the pet server-driven (NPC-like) or local to the owner?": **local to the owner's client.** The pet uses the **same `BP_BehaviorComponent_C` as monsters**, but — unlike a server monster, whose component is inert on the client (§15) — the pet is an **owner-spawned client actor** whose `Pet_C` Blueprint ubergraph actively drives that component on the owner's machine.

**Behaviours used (confirms the `EAIBehaviorType` hint):** the pet's BehaviorComponent binds `OnBeginFollow`, `OnBeginGotoBox`, `OnEndSeek` (events E5/E6/E4). So it uses **Follow = 1** and **GotoBox = 11**, plus Seek — the shared AI enum, not a pet-specific one. No `npc_ai_setting` / pet DT row drives it (the pet is not an AI-table NPC; its behaviour is configured in the `Pet_C` BP and executed client-side).

**Spawn/init (`ExecuteUbergraph_Pet`):** `AIOwnerPlayer` = the owner `ModularPlayerCharacter` (cast), `OwnerPlayerControllerNative` = the owner PC; `BehaviorComponent.OwnerPlayer = AIOwnerPlayer`; `FollowBehaviorConfig.TargetTags = ["<" + owner PlayerName]` (follows the owner by name tag); `SetBBKeyTargetActor(AIOwnerPlayer)`, `SetSelfActor(self)`, **`ChangeBehavior(1 = Follow, true)`** → default state is Follow-the-owner (`FollowDistance` 200 from the component). `SetViewTarget(AIOwnerPlayer)` on its movement component.

**Loot run (`GetLootNpc` E10 + the ubergraph loop):**
1. `GetLootNpc` scans a candidate dead-box list, computes `GetDistanceTo` for each, and keeps the **nearest within `TempDistnace = 6000.0` cm (60 m)** → `SeekBox`.
2. `SetLootSeekTarget(SeekBox)`; `ChangeBehavior(1)` and the BehaviorComponent transitions to **GotoBox**; `OnBeginGotoBox` (E6) jumps into the ubergraph loot loop (offset 3061).
3. The loop iterates **`LootNpc.BoxInventory`** (the `DropBox_C.BoxInventory` `TArray<InventorySlotInfo>` from A10): for each index, `OwnerPlayerControllerNative.CheckLootOptions(ItemNum)` (the owner's per-item auto-loot filter) then **`AIOwnerPlayer.AIGetLootItem(index, LootNpc)`** — i.e. the **owner's own loot call**, one per slot.
4. Then back to Follow.

**Answers to the loot questions (Group 1 item 3):**
- **Which c2s record:** the **owner's normal per-slot loot record** — `AIGetLootItem(index, LootNpc)` is the same call a manual box pick-up uses (not a pet-specific opcode; no "by the pet" flag). The box is `DropBox_C`; the item is `BoxInventory[index]`. (Exact loot opcode/fields = the existing loot path, `zone-gameplay-loot` memo; the pet adds no new wire record.)
- **How often:** driven by `GetLootNpc` re-scanning (per behaviour tick while idle/following) for a box ≤ 60 m; it loots the nearest, item by item, then re-scans.
- **Gold:** each item is gated by `CheckLootOptions(ItemNum)` (the owner's loot-filter options); whether gold is a `BoxInventory` entry or a separate auto-gold grant is not settled here (TBD — check `CheckLootOptions` / the box's gold field).
- **Reach:** the pet scans 60 m, but the **server accepts the owner's loot only within 45 m** (peer), so effective auto-loot = 45 m. **Once the pet exists client-side, auto-loot works with no new server record** — it rides the owner's existing loot requests.

**Server implication (the pet bug, §13):** the server does not need to drive the pet's movement or loot — it only needs to make the pet **appear** on the owner's client (fire `OnSpawnPetActor(iNum)`); from there the owner's `Pet_C` BP does Follow + GotoBox + per-item `AIGetLootItem` by itself, and the server just honours those loot requests (already does, ≤45 m). For **observers**, a separate networked `Pet_C` would be needed (unconfirmed; the owner path is local).

## 17. Magical Looter (fairy 800751000) — worn auto-loot, DIFFERENT record from the pet (live + static, 2026-12-21)

Item **800751000** "Magical Looter" (shop text: "A magical hand helps you to loot items within 20 m incl. pvp zones; right-click to equip"). Live-confirmed worn: it occupies **`EquipmentArray` SlotNumber = 5** (index 5), `Duration=1` — **not slot 13** (the "13" in the item DB is the item's equip-slot *type*, not the live `EquipmentArray` index; the live slot is 5). Peer's server log + my live reads settle how it works:

- **c2s record = `ModularPlayerCharacter_C.TyLooatMagic(TargetBox)`** (UDP server RPC, NetReliable|NetServer, bits 17; `TargetBox` = the `DropBox_C` actor ref) — per the server log (sends at 22:03:01 net_guid 2054, 22:03:30 net_guid 2056). This is a **native** RPC (not a BP function; its name is not ASCII-resolvable in the image, so the exact native caller/loop isn't pinned statically — residual).
- **Gate / state (native pawn fields):** `CanCheckForLoot` (bool @13328), `LootRights` (array @13336, owner rights), **`CurrentOpenLootBox` (@13576)** = the box being looted (caught live pointing at a live `DropBox_C` `0x7FEF4102CC00`, which was then **destroyed** between reads = the loot completed), `SpecialOpenLootBox` @13608. `FairyActor` (@15200) is the cosmetic fairy component (added by `CospPlayItemKon`, socket "FAIRY") — separate from the loot logic.
- **Trigger / cadence:** client-triggered **per box** as boxes appear within ~20 m (the two log sends are 29 s apart = one per kill/box, not a tight poll). The server does the actual looting (phase-8 stub on our server → currently unserved).
- **What the client expects back:** the standard loot result — the server loots the box and the box is **removed** (observed: the targeted `DropBox_C` was destroyed). Same answer family as a manual pick-up (inventory update + box removal); gold handling is server-side.

**Key contrast — Magical Looter vs pet loot (two different mechanisms):**
| | Magical Looter (worn) | Pet (§16) |
|---|---|---|
| c2s | **`TyLooatMagic(TargetBox)`** — one call per box, server loots the whole box | **`AIGetLootItem(index, LootNpc)`** — the owner's per-slot loot call, client iterates `BoxInventory` |
| driver | native loot code on the player (gated by `CanCheckForLoot`) | the `Pet_C` BP (Follow + GotoBox) on the owner's client |
| range | ~20 m (item text) | 60 m scan, 45 m server-gated |
Both can be active at once (independent triggers). Neither needs a new server opcode beyond honouring the respective loot request.

## 18. The `OnSpawnPetActor` native trigger — bounded residual (static, 2026-12-21)

Goal: pin exactly which native path fires the owner's `OnSpawnPetActor` BIE (so the server can reproduce it). Findings:
- `OnSpawnPetActor` resolves to the **shared BlueprintImplementableEvent thunk `0x1416C3720`** (the same thunk backs every BIE), so xrefs to it cannot isolate the pet caller, and the FName string (`0x149dc9cc0`) is name-pool-indexed with no code xref.
- **No BP calls it** (clean grep across `ModularPlayerCharacter`, `MMOPlayerController`, `AI/Pet/pet`) → it is native-triggered.
- The mount/pet summon skill is **MAGIC_TYPE18**: `Server_UpdateSkillType18` (c2s @0x1455ED640) and the s2c answer **`Client_UpdateSkillType18` @0x1455D7830**. The latter is an exec-thunk that reads one struct param and tail-calls a **vtable virtual at `SocialSystemNativeComponent` vtable+0x838** — the real skill-18 answer handler. That virtual is the most likely `OnSpawnPetActor`/mount dispatch site.
- There is **no dedicated pet opcode** (§12a: no `0xCBC` s2c handler; `0x33` is mount-only, §12a/§13). So the pet summon does not ride a 0x33-style record.

**`g_MAGIC_TYPE18_TMap` pinned (2026-12-21):** the MAGIC_TYPE18 state map `Client_UpdateSkillType18` writes is at **`0x14c377ad0`** — an array of 256 `TMap`s (stride `0x50`, indexed by `skillId & 0xff`; `LEA RBX,[0x14c377ad0]` in `FUN_1456d8830`). The writer stores the 4 payload ints at `entry+0xc/0x10/0x14/0x18`. Finding the **reader** (the code that consumes this map and might reach `MMOSpawnPet`) needs an instruction-operand scan for LEAs of `0x14c377ad0` — Ghidra's xref index doesn't record the computed LEA (so `get_xrefs_to` returns nothing) and whole-image operand scans time out, so this needs a scripted scan (a `run_script_inline`-style operand search, currently disabled) or the official pet-summon capture. Address pinned here for that future pass.

**Conclusion (honest bound):** the exact wire record that fires `OnSpawnPetActor` is not resolvable by static analysis alone — it is behind the `SocialSystemNativeComponent` vtable+0x838 virtual (needs that vtable base, a B6a-style resolve) and/or confirmable only by **capturing the official server's pet-summon packet**. What is certain and actionable for the server: the owner's client *has* the full pet-spawn path (`OnSpawnPetActor` → `Pet_C` local spawn → Follow/GotoBox/loot, §16); it simply never fires because our server emits "pet changed (no record)". The server fix is to send the MAGIC_TYPE18 **pet** answer (the `Client_UpdateSkillType18` pet variant, or whatever the official server sends for a pet cast) so the client runs `OnSpawnPetActor(iNum)`. Pinning the exact bytes = capture of the official pet summon, or resolve `SocialSystemNativeComponent` vtable+0x838.

## 18a. `g_MAGIC_TYPE18_TMap` readers — scanned (scripts enabled), NOT the pet trigger (2026-12-21)

With `run_script_inline` enabled, I scanned every executable block for RIP-relative `LEA`s into the map range `[0x14c377ad0, 0x14c37cad0)`. **7 functions** touch `g_MAGIC_TYPE18_TMap`, and none spawns a pet:
- `FUN_1456d8830` — the **writer** (`Client_UpdateSkillType18` handler, §18): stores the 4 s2c payload ints into the entry for `skillId & 0xff`.
- `load_MAGIC_TYPE18_from_sqlite @0x1456188c0` — **loads** the map from the client sqlite (the MAGIC type-18 rows) at startup.
- `FUN_1455dbec0` — a **BP-callable getter** `GetMagicType18Info(skillId) → {5 ints}`: looks the entry up and copies its fields into the BP out-struct (returns found/not). This is the only reader exposing the data to game logic.
- `FUN_14120f040`, `FUN_148b33030` — CRT **static init** (register the 256×0x50 array, element ctors `FUN_1455f7360`/`FUN_1455fca40`).
- `FUN_148e1ec60` — CRT **static dtor** (frees the 256 slots); `FUN_145601190` — runtime **clear** (empties all 256 on reset/logout).

**Conclusion:** `g_MAGIC_TYPE18_TMap` is purely the **per-skill MAGIC_TYPE18 parameter store** (sqlite-loaded + server-updated, read by one BP getter). No native reader calls `OnSpawnPetActor`/`MMOSpawnPet` or spawns `Pet_C`. So this lead is **closed — it is not the pet-on-screen trigger.** Combined with §18 (skill-18 answer only updates this map) and §12a (no pet opcode), the owner-side `OnSpawnPetActor` BIE is fired by native code reached through the pet skill's Blueprint summon logic (which reads `GetMagicType18Info`) via `ProcessEvent`; pinning that exact call site needs the **live `OnSpawnPetActor` UFunction object address** (GObjects, needs the client open) then a scripted scan for `LEA`s to it — or the official pet-summon packet capture. The map hypothesis is eliminated.

**String-xref route also exhausted (2026-12-21):** a scripted scan for RIP-relative `LEA`s to the `"OnSpawnPetActor"` FName string (`0x149dc9cc0`) returned **0 hits** — the name is referenced by its FName *pool index* (a precomputed uint32), not the string address, so the native `FindFunction`/`ProcessEvent` caller can't be found via the string. All static routes to the `OnSpawnPetActor` caller are now exhausted (shared BIE thunk, index-based FName, map-readers ruled out). The only remaining pinpoint methods: (a) **client open** → read the live `OnSpawnPetActor` UFunction object address from GObjects, then scripted-scan for `LEA`s to that runtime address; or (b) **capture** the official server's pet-summon packet. Everything resolvable without the client is done.

## 19. F2 — who calls OnSpawnPetActor, and from which record (2026-12-22)
**The animal-list record path is fully resolved; the pet-actor spawn trigger is NOT statically resolvable.**

`ClientUpdateAnimal` (s2c) exec thunk `0x1455125E0` deserializes **(isfind: bool, record: CharacterAnimals)** and calls the real handler at vtable+0x1178 = **`0x145678620`**. That handler (decompiled) does ONLY data maintenance of the PlayerAnimals array (on the pawn sub-object `*(pawn+0x928)`, array ptr @+0x2990, count @+0x2998, capacity @+0x299c):
- the record is **6×int32 = 24 bytes** (stride 0x18): `ItemId`@0, `SkillId`@4, `Level`@8, `Type`@12 (written as a byte: `(char)param_3[3]`), `UnixExprationTime`@16, `Flag`@20 (byte: `(char)param_3[5]`) — confirms the CharacterAnimals layout and that Level is a full int32 while Type/Flag are bytes.
- **`isfind=true`** → linear-search PlayerAnimals for an entry whose `ItemId` matches; if found, overwrite all 6 fields in place and return (**replace-by-ItemId**); else append. **`isfind=false`** → append (grows via `FUN_1412b6e20(0x418,...)`). This confirms F3's isfind semantics.

**Crucially, `0x145678620` does NOT call `OnSpawnPetActor`** — updating the animal list does not spawn the pet actor. So the pet-actor spawn is a SEPARATE trigger (the summon/activate path), consistent with §16-§18: `OnSpawnPetActor` is a native **BlueprintImplementableEvent** on `MMO_Native_Player` whose FName is name-pool-indexed (0 LEA xrefs), is not implemented in `ModularPlayerCharacter_C` / `MMOPlayerCharacter_C` / `MMOCharacter_C` / `Mount_Pets` BP graphs, and sits behind the shared BIE thunk `0x1416C3720`.

**F2 verdict: needs a live catch.** Who calls `OnSpawnPetActor` (and the record that carries the spawn) cannot be proven from the client binary statically. It must be caught live (L1): put the exec-thunk→UFunction watch in place, have the user cast the pet skill, and read `IsPet`@+0xCBC / `AIPet`@+13568 + the caller frame at the moment of spawn. Closed static-side as **needs a live cast**.

## 20. F3 — CharacterAnimals Level/Type/Flag + ClientUpdateAnimal.isfind: handler vs Mount_Pets window (2026-12-22)
**Handler side** (`0x145678620`, see §19): stores the full 24-B record — `Level` int32@8, `Type` byte@12, `Flag` byte@20 — into PlayerAnimals; `isfind=true` overwrites the entry with the matching `ItemId` (replace-by-ItemId), `isfind=false` appends. So isfind is "I already have this animal, update it" vs "new animal, add it."

**Mount_Pets window side** (`WBP` `Mount_Pets` BP): iterates `MMOPlayerCharacter.PlayerAnimals` and reads **only `ItemID` and `UnixExprationTime`**:
- `SetEnable(ItemID, <name text>, UnixExprationTime, …)` — picks the slot image by ItemID and sets enabled/expired from the expiry;
- `MMOGetUTCFromUnixTimeStamp(UnixExprationTime)` — shows the expiry date;
- the `UnixTimeSortBy` helper sorts the list by `UnixExprationTime`.

**`Level`, `Type`, `Flag` are NOT read by the Mount_Pets window, nor by `MMOPlayerCharacter_C` / `ModularPlayerCharacter_C` anywhere** (grep over all three BPs = no `.Level`/`.Type`/`.Flag` reads on a PlayerAnimals entry). So the client stores these three fields but does not act on them — they are server-authoritative/informational. What `Type`/`Flag`/`Level` drive **server-side** (e.g. pet tier, mount-vs-pet discriminator, bound flag) is not in the client and would need a server body or a capture to prove — close that sub-part as **needs a capture**. The client-side behavior (stored, ignored by UI; UI keys on ItemID+expiry) is proven.

## 21. F4 — emote items of Kind 223: what they become when registered (2026-12-22)
`Inventoryv2_C.IsMountPets(ItemNo, Index)` looks up `GetItemTable(ItemNo).Kind` and tests it against **221, 222, 223**, OR-ing all three; any match opens the same apply dialog (`Mount_Apply_Info_C`, `MountApplyInfoShowUI(ItemNo, Index)`) and returns `MountPetsItem=true`. So **Kind 223 is handled identically to pet (221) and mount (222) in the client**: a right-click opens `Mount_Apply_Info`; its confirm sends `PlayerControllerNative.ServerPlayerAnimalExchange((u8)slot, ItemNum)` and the inventory refreshes ~0.2 s later (the slot empties → the item is consumed). The item therefore **becomes a `PlayerAnimals` ("P" list) entry** — the exact same registration the pet/mount products use (see [[character_animal]] and §13-§20).

The client does **not** distinguish 223 from 221/222 (same OR branch, same dialog, same `ServerPlayerAnimalExchange`), so whatever makes a Kind-223 item an "emote" (vs a rideable mount or a follower pet) is a **server-side / data distinction**, not a client branch. What the server does differently for 223 (e.g. registers an emote/action rather than a spawnable companion) would need a server body or capture — close that sub-part as **needs a capture**; the client registration path is proven identical.

## 22. L1 — pet summon chain FULLY DECODED (static, 2026-12-22; supersedes §18/§19 F2 "not resolvable")
End-to-end, only the final native s2c hop is live-only:
1. **UI:** `Mount_Pets` only lists/selects (one `Mount_Set_Image_C` per `DT_PetInfoDB` row; left-click highlights, no RPC). Selecting → `MountApplyInfoShowUI(Index)` sets `self.Index` on `Mount_Apply_Info`.
2. **c2s (confirmed):** `Mount_Apply_Info` confirm → **`PlayerControllerNative.ServerPlayerAnimalExchange(byte ApplyType = Conv_IntToByte(self.Index), int ItemID = self.ItemID)`** (native UDP RPC, catalog idx 173, MMOPlayerController_C, verified). ApplyType=the registration/apply-action slot; ItemID=the pet/mount item number.
3. **s2c list handlers (confirmed, native RPC + BP event impl):** `ClientUpdateAnimal` → `OnClientUpdateAnimal(isfind, Info)` (updates the "P" list by ItemID, Array_Set/Add; = native 0x145678620, §19) and `ClientReciveAnimalsInfo` → sets the whole `PlayerAnimals` list on load. **Neither spawns the pet.**
4. **The actual spawn — `OnSpawnPetActor(int iNum)` (ModularPlayerCharacter_C, E367, BlueprintImplementableEvent) — full BP body decoded:** if `self.AIPet` valid → `Cast<Pet_C>.ClosePet()` + `K2_DestroyActor()` (dismiss current); `GetDataTableRowFromName(DT_PetInfoDB, name = iNum)`; spawn transform = `GetActorForwardVector()*-200` (behind player); `BeginDeferredActorSpawnFromClass(Pet_C, transform)`; `SetStringPropertyByName(PetName)`, `SetIntPropertyByName("SpawnSSid", row.PetID)`; `self.AIPet = FinishSpawningActor(...)`. **`iNum` = the `DT_PetInfoDB` row key (the pet id)**, resolved server-side from the ItemID.
5. **The ONLY live-only hop:** `OnSpawnPetActor` has **no BP caller anywhere** (tree-wide grep: defined only in ModularPlayerCharacter, no xref) → it is fired by the **native C++ s2c handler that processes the server's ack to `ServerPlayerAnimalExchange`** (the pet-summon/activate reply). Pinning that native caller address needs a live read / native disasm (L1 live residue).

Design note (K103): pets/mounts have **no equipment slot** — they live on the hotkey/skill bar and are "used" from there; the summon IS this animal-exchange path (a near-empty `MMOSpawnPet` MMOKeyInterface entry exists but carries no decoded net logic / no confirmed caller). **F2 is thus resolved to the BP spawn body + full chain; only the native ack→BIE hop remains live-only (L1).**

## 23. The server body of `TyLooatMagic` (cooked `MMOPlayerCharacter`, 2026-12-22, Task 35)

The RPC is declared in the Blueprint, so its server body ships with the client (`ExecuteUbergraph_MMOPlayerCharacter`; in-memory script offsets). Entry 0x1135C:

1. Nothing without `IsMagicHand` on the pawn, without a valid `TargetBox`, or without the box's `BoxOwnerNPC` (0x1135C to 0x113C0).
2. Nothing when the box's `MagicOpen` is set (0x113CA).
3. The distance from the pawn to the box, or from the pawn to `BoxOwnerNPC`, must be below 3300 (0x113EF to 0x114FB). The client's `DropBox_C` calls it only up to 2000 (0x66D).
4. `MagicOpen` of the box is set (0x11505): a box is looted by magic once, whoever asks.
5. For every entry of `BoxInventory` (0xA17 to 0xC93): `CheckLootOptions(ItemNum)` of the pawn's controller, and `ServerLootItemGet(index, box)` when it is true and `ItemNum` is above 0.

So **the server applies the player's auto-loot filter** to the magic loot. `CheckLootOptions` (0x14550E760, body 0x145677830), in its order:
- 900000000 (gold) passes; an item without a row does not.
- `SellPrice` 1 passes.
- The price is `BuyPrice / 5`, plus the premium's sell percent (kind 5) of it; below a `MinSellPrice` that is not 0 the item does not pass.
- `Countable` 1: the answer is `IsCounteableLoot`.
- An `ItemClass` that is not 0 must be in `ItemClassList`.
- An empty `ItemKindList` passes; otherwise one of its groups must take the item, by `Kind`, `Class` and `Ext` (`ro_game::loot::filter` is the port, group by group).

`ServerLootItemGet` is called for each entry; it sends `DropItemSucces(slot)` for a taken entry and `LootError(text)` for several refusals. Its whole body was not read.

## 24. The pet is a server actor: official captures (2026-12-22, G-P4-83, Task 13)

**Corrects sections 12, 13, 16, 18, 19, 22 where they call the pet client-local.** Those sections read Blueprint code that ships with the client and assumed that the client runs it. The captures show the server running it: official pets are actors of the server. The bodies fit that reading: `OnSpawnPetActor` has no caller in the client because the server raises it (a listen/dedicated build of the same Blueprint), and `IsPet`/`AIPet` stay empty on a client.

### 24.1 What the captures hold

Source: `ro-pcap walk-tcp` and `walk-zone` on six official captures (S2, S3-D, D6A-L, D6B-L2, `phase3-official-20261212-173003`, `phase3-anvil-20261212-203244`). All pets are other players'; in no capture did the recording player have one out.

| Record | Count | Content |
|---|---|---|
| UDP open of a dynamic actor, archetype `Default__Pet_C` (`/Game/MMO/AI/Pet/Pet`) | 40 | checksum 0x3d06ca97, that of `BP_NPC_Base_C`: the class owns no net field. Every tape has 344 bits: `RemoteRole` simulated proxy, `Owner` and `Controller` (one NetGUID, the pet's AI controller, never exported), `Role` authority, **`Instigator` = the owner's pawn** (an actor opened just before; a monster names itself), `bProxyIsCharacterMovementActive`, `ReplicatedMovementMode` 1, `IRep` = the pet's actor id, `hp` 6, `MaxHp` 6, `SpawnSSid` = `DT_PetInfoDB.PetID` (100211, 100031). No `bHidden`. Then the empty block of its `BehaviorComponent`, as for a monster |
| s2c 0x03/0x05 entry with `unit_type` 3 | 40 | answers the client's c2s 0x03/0x05 with the `IRep`: selector 1, nation 0, HP 6/6, mana 2000/2000, name **`<Owner>`** (the owner's character name in angle brackets, in 40 of 40), level 50, box drop type 0, AI HP turn 0, clan -1, tail 3 with an empty name |
| s2c 0x02/0x02, actor kind 1 | over 1,000 | the pet's movement, the same states as a monster's |
| Channel close | all `Relevancy` | the pet or the viewer went out of range |

**Movement** (velocity bytes and positions): a state every 0.25 to 0.33 s; it rests 234 to 437 cm from the standing player nearest to it, taken as its owner (median 292, 23 stops of one pet); follows at 400 to 500 cm/s in Dorion and 592 to 618 in the field; one leg at 867 far from every player near it. **Side trips**: from rest it walks 5 to 6 m or more at about 600 cm/s, turns within one state and comes back at 735 to 742 cm/s (one pet with 209 states in 79 s; its owner is not identified). That fits the loot run the user describes, but no box was matched to it. Beside a standing owner it also takes a short walk about every 10 s (445 cm/s, about 1.5 m).

**The own pet** (`official-drop-all-20261222`, the user's recording with a pet out, a newer client build; only the class's tape and checksum were read, both unchanged): 5 opens of `Pet_C`; **4 name the recording player's own pawn as `Instigator`** (the pawn whose `RemoteRole` is the autonomous proxy), 1 another player's. So the owner's client gets its pet as every other client does. Every summon is a new actor with a new actor id. Three of the four closes are `Destroyed`, one `Relevancy`.

**What ties the pet to its owner is `Instigator`, nothing else.** Checked in the class data of our build (prototype `data/replication-inventory.jsonl`, live property dump): `AIOwnerPlayer` and `OwnerPlayerControllerNative` of `Pet_C` and `OwnerPlayer` of `BP_BehaviorComponent_C` have no net flag and no handle, as `PetName`, `LootRadius`, `LootNpc`, `LootNpcList`, `LootLocation`, `m_unitType` and `m_bNation`; `Owner`, `Instigator` and `SpawnSSid` have it. The 45 decoded opens read to their last bit without another reference, and the `BehaviorComponent` block is empty. The checksum 0x3d06ca97 is that of 2026-12-04 (40 exports in the captures of that build); the newer build has the same.

**The server moves the pet.** Its `RemoteRole` is the simulated proxy on the owner's connection too (4 of 4 own opens), so no client has authority over it, and other players' pets come as s2c 0x02/0x02. The AI of `Pet_C` (`GetLootNpc`, `ChangeSeekTarget`, `OnBeginGotoBox`) is therefore the server's.

**The pick-up is the server's.** While the pet is out, the boxes are picked up without any client request (no `TryToLootBox`, `LootItem`, no `OpenLootContainer`); the owner gets `ClientReceiveLoot`. Without the pet every pick-up follows the player's `LootItem` at 17 to 232 cm.

**Measured by the RE peer** on 194 pick-ups of the user's own pet (capture 2026-12-22, build 2026-12-17; UDP and zone TCP; horizontal):

| What | Value | Ours |
|---|---|---|
| Speed to a box | 600 cm/s (1,303 of 1,309 states) | 600 |
| Speed of the follow | mostly 750 cm/s, 404 to 1,182 (the player steps at 675 and 900) | 750; 1,182 beyond 1,500 cm (guessed rule) |
| Order | the box nearest to the pet (104 of 108 choices), one after the other | the same; it goes on from box to box and home when none is left |
| Pick-up | median 304 cm from the box, 95 % within 504, largest 591; after about 0.18 s when it already stands within 350 | it stops at 350 cm and takes after 180 ms |
| Death to pick-up | median 3.8 s, 2.5 s with one box waiting, longest 29 s | no delay of its own: the box's appearance, the walk, 180 ms |
| Start | pet up to 5,412 cm from the box, player up to 3,930 | the box within 6,000 cm of the pet (K238) |
| Filter | a box with nothing it allows is left alone | the same |
| Life of a looted box | ends about 30 s after the pick-up | starts again at the pick-up |

### 24.2 The hypotheses

| | Hypothesis | For | Against | Records it needs |
|---|---|---|---|---|
| a | The owner's client spawns the pet after an answer to the cast | the Blueprint `OnSpawnPetActor` ships with the client | no caller in the client (§18, §18a, §19), no record that reaches it (§12a); the server sends pets to others as actors, so an owner with a local one would need a second rule to not see two | an unknown one: nothing can be built (R-PROTO-1) |
| **b + c** | **The server spawns an actor of `Pet_C`, opens its channel, lists it as unit type 3 and moves it** | 40 of 40 captured pets of others, and the own pet of the recording of 2026-12-22 (4 of 4 opens) | none | the three above, all known; built. **Confirmed on UDP**; the own pet's list entry and movement on TCP wait for the decode of the new build's zone stream |
| d | A field of the player's spawn or state record | – | `IsPet` (+0xCBC) has no wire carrier (§12a), and an actor of its own needs none | none |

(b) and (c) are one mechanism: the list entry alone gives no actor, and the channel alone gives no name or level.

### 24.3 What was wrong, and what the server does now

Compared line by line with the official server (evidence A to F of 2026-12-22: 9 opens of the user's recording and the 40 above; the Blueprint of `Pet_C`: `AIOwnerPlayer = Cast<ModularPlayerCharacter_C>(GetInstigator())`):

| Official | Our server until now | Now |
|---|---|---|
| the cast is accepted (0x19, 0x20), then a `Pet_C` channel opens 0.15 to 0.30 s later | the cast was accepted and **nothing else was sent**: the server only noted that a pet was out. This alone is why no pet appeared | the channel opens at the next interest update |
| `Instigator` = the owner's pawn, open before | – | the same; a connection opens the pet only after that pawn's channel |
| `Owner` = `Controller` = the pet's AI controller, `SpawnSSid` = `PetID`, `IRep` = the TCP id, HP 6/6, empty `BehaviorComponent` block | – | the same, bit for bit |
| 0x03/0x05 entry, unit type 3, `<Owner>` | the client could not ask, as it had no actor | the same, byte for byte |
| 0x02/0x02 of kind 1 every 277 ms (187 to 317) | – | the same at the interval of the monsters (200 ms, K146/K149) |
| it comes out 200 cm behind the player | – | the same |
| a teleport of the owner is followed by 0x05 with kind 100 for the pet | **the pet ended** (a guess of Task 13) | it comes along with that record |
| the server loots without a request | it only let the **player** loot from 45 m | it loots by itself (24.1) |
| the same cast dismisses it, close `Destroyed` | the note was cleared | the same |

`ro_game::pet` (rules, state, records), `instance::pets` (per tick), `content.pet` (item to `PetID`; an item without a row takes the pet of its summon skill, guessed). It starts no loot run, and breaks one off, while its owner rides or is stealthed (ours). It outlives its owner's death (observed) and loots nothing meanwhile. While a pet is out, another pet's skill only dismisses it; a second cast calls the new one (5 of 5). It goes when its owner logs out or leaves the zone or channel, and stays gone until it is called (guessed).

**The range** is one value, `udp.pet.loot_range_cm`: 6,000 cm **from the pet** (K238 (4), which amends K202's 45 m), as the client's `GetLootNpc` scans. The owner's own reach by hand (`LootRangeCm`) no longer grows while a pet is out.

**The ride** (13 mountings and 13 dismountings of the user, one mount, same recording), after the cast's 0x19 and before its 0x20:

| | Records in one frame | Without the speed buff |
|---|---|---|
| Up | 0x13/0x02, **0x11 (slot flag 4) of the run speed buff**, 0x33 | 0x33 |
| Down | 0x33 with 0, 0x13/0x02, **0x23 of that buff with the time it has left** (it ran on: 3,122,531 ms, 12.4 s later 3,110,144) | 0x33 |

No s2c 0x24 anywhere in the recording: ours pushed one at every mount change. Only `BuffType` 6 leaves; types 1, 2 and 11 stayed. Three rides went on through town returns and gates; ours ended them. The server's speed check takes the mount's speed as before, without the push.

### 24.4 Trying it

The new table needs one `ro-import import` before the first start. Register a pet, put its skill on the bar, cast it on foot in Lunaskar. Look for: the pet behind you within a second, with `<your name>` over it; it follows; kill a monster and stand still: it goes to the box, stops about 3.5 m from it, the items arrive; several boxes one after the other; a town return takes it along; the same skill again: it goes. Server log: `pet comes out` with `npc_id`, `actor_id`, `net_guid`, then `actor channel opened … actor="pet"`.

### 24.5 What to look for in the recording of the user's own pet

1. `ro-pcap walk-zone --pets --capture <file>`: the line `pets: N opens of the connection's own pet, M of other players' pets`. **N above 0: hypothesis (b + c) holds for the owner too** (so it was on 2026-12-22, 24.1). The `(own) open` lines give frame, NPC id and HP.
2. N = 0 although a pet was out: `ro-pcap walk-tcp --capture <file> --from <cast frame> --to <+300 frames>`, from the c2s 0x19 of the pet's skill on. Any s2c record there that a mount's cast does not have is the candidate for (a) or (d).
3. The loot run: measured on 2026-12-22 (24.1). Still open: the distance at which a resting pet sets off.
4. Its ends: the close reason at the second cast (ours: `Destroyed`, guessed), and what a town return, a death, a mount and a stealth do to it.

To record: summon, stand 30 s, run 20 s, kill three monsters standing still, one more at 30 m or more, mount and dismount, town return, summon again, call it back.

### 24.6 The pet without its name (play test 2026-12-24)

**Seen:** a summoned pet showed no name over it; after a town return, or after a while, the name came.

**The development server's logs** (build 41655f58b and the day before; three summons, read locally, no name or address copied): each summon is `pet comes out`, the pet's channel opens 0.04 to 0.17 s later (after the owner's pawn, `Instigator` = that pawn), and the client's c2s 0x03/0x05 for the pet's id is answered 0.02 to 0.11 s after the open with the entry (`spawned` 1, `<Owner>`). The town return sends s2c 0x05 for the player and the pet's s2c 0x05 of kind 100; **the pet is not opened again and its entry is not asked for again**. So the three suspects of the task are ruled out: no replicated property carries the name (official: `PetName` is not sent; section 24.1), the owner's pawn is open before the pet (the `waits` gate of `zone::udp_join::replicate`), and there is no second open. No 0x03/0x05 answer of that day named a player.

**What the client does with the name** (cooked `Pet` package, `ExecuteUbergraph_Pet` read to the end with the field paths and names of the cooked format; old build 2026-12-04): `ReceiveBeginPlay` branches on `IsDedicatedServer`. Only the **server** branch takes `GetInstigator()`, casts it to `ModularPlayerCharacter_C` (else prints `spawn olamadi` and calls `ClosePet`), and calls `SetPlayerName("<" + AIOwnerPlayer.PlayerName + ">")`, the follow tag and `ChangeBehavior(1)`. The **client** branch only sets the cull distance of the `MonsterName` widget component to 500 and of its mesh to the draw distance setting. So the client shows the pet's name from the TCP entry (`short_body.player_name`, written by the 0x03 handler to `PlayerName`), never from `Instigator`.

**The one difference from the official server in the first second:** the official server follows **every** 0x03/0x05 answer with a 0x03/0x06 list, an empty one (6 bytes) when the answer names no player: 452 of 452 such answers in `phase3-official-20261212-173003` (4 of them with pets; `ro-pcap walk-tcp`), and the pet's answer of the recording of 2026-12-22 (`evidence-official-pet.md` B). Our server sent the 0x03/0x06 only when it had a player entry, so after a pet's (and every monster's and NPC's) answer nothing followed. Movement is not a difference: other players' pets get no 0x02/0x02 while they stand (first state 685 to 895 frames after the entry in that capture), as ours.

**Fix (2026-12-24):** every answer with an entry is followed by its 0x03/0x06, empty when it names no player (`zone::tcp_session::replies::actor_list`). Tests: `loot::pet::the_first_open_of_a_pet_gets_its_entry_and_the_empty_identity_list`, `loot::pet::the_empty_identity_list_is_the_official_six_bytes`, and the updated NPC answers of `actor_list`, `remote_tcp`, `npc_wire::entry` and the golden run.

**Not proven (guessed):** that the empty 0x03/0x06 is what makes the client show the name. The client's 0x03 handler (`MMOClient_Handle_0x03_ActorSpawn` 0x1456410F0) was not read for what sub 0x06 does after its loop, nor where `BP_NPC_Base_C` fills its `Monstername` widget (its package is not in `zendecoded`). If the name still comes late after this fix, the live read below decides:

1. Summon on our server; right after the pet appears, read the pet actor (`Pet_C`): `PlayerName` (MMO_Native_Player), `monsterNamee`, the `Monstername` widget's text and visibility, `isHpHudFinish`, `RegTime`.
2. Read them again after a town return, and compare. `PlayerName` set but the widget empty points at a refresh event the client waits for; `PlayerName` empty points at the 0x03 handler not applying the entry (then read 0x1456410F0's 0x05 and 0x06 branches for a pending table that the 0x06 list or a later record flushes).
3. Also note the distance from the camera to the pet when the name is missing: the client culls the pet's name widget beyond 500 cm (above), which would hide it while the camera is farther, on the official server too.

> **Superseded by section 24 where they differ** (class data, 49 decoded opens, and the Blueprint's `GetInstigator()`): `OwnerPlayer` is a property of `BP_BehaviorComponent_C`, is not replicated and is in no captured pet; the owner is the `Instigator`. The super class is `BP_NPC_Base_C`. The loot AI runs on the server. The two sections below are kept as the peer wrote them.

## Official-capture PET decode (2026-12-22, live official session, UDP :7000) — Q1/Q2/Q4 first pass

Source: official-drop-all capture (zone UDP port 7000) walked with ro-pcap `walk-zone` + client files (zendecoded `Content/MMO/AI/Pet/pet`). No names/addresses/keys (K125).

### The pet is a UDP actor channel
- Class: `/Game/MMO/AI/Pet/Pet` (Pet_C, dynamic), **parent `MMOCharacter_C`** — the same character base as players/NPCs, so its replicated layout = MMOCharacter_C handle map + Pet_C additions.
- Archetype checksum `0x3d06ca97`. In the session: 5 opens / 5 distinct actors, closes `Destroyed x3` + `Relevancy x1`; 23 actor RepLayout blocks (first handle 5, actor payload 31..344 bits), 5 sub-object RPC blocks, 0 actor RPC blocks.
- It is NOT a TCP zone actor; it rides the UDP zone channel like other characters.

### Owner tie (answers "which field ties it to its owner" — and the G-P4-83 client-never-shows-pet bug)
- Pet_C own properties: **`OwnerPlayer`** (replicated reference to the owning player actor), `AIOwnerPlayer`, `OwnerPlayerControllerNative`.
- `OwnerPlayer` is what the client uses to attach/recognise/show the pet. Hypothesis for G-P4-83: if the server spawns Pet_C but `OwnerPlayer` is unset or resolves to a NetGUID the owning client has not been told about, the client accepts the channel but never shows the pet. Fix direction: replicate `OwnerPlayer` as an already-known player NetGUID to the owner.

### Pet-specific props / loot AI
- Props beyond MMOCharacter_C: `PetName`, `m_unitType`, `m_bNation`, `LootRadius`, `LootNpc`/`LootNpcList`, `LootLocation`, `SeekTarget`, `NearIndex`, `NewTargetDistnce`, `OldTargetDistance`.
- Loot is CLIENT-side AI on the actor: `BP_BehaviorComponent` + `BT_GenericAI`; functions `GetLootNpc` → `OnSetLootTarget` → `SetLootSeekTarget` → `ChangeSeekTarget` → `OnBeginGotoBox`; picks a `LootNpc` within `LootRadius`, its `NativeCharacterMovementComponent` walks it to the box. Item delivery to the bag stays the server's `ClientReceiveLoot` (new build field index 108) to the OWNER, not the pet. Dismiss = `ClosePet`; death = `OnDeathServer`.

### Pending (next pass)
- Q1 exact c2s summon record (skill-bar cast → Pet_C channel open), Q3 movement cadence/speed, Q5 dismiss/relog/death, Q6 other players' pets as observer. Pet_C property VALUES (owner id, spawn location) need the peer's handle map (Pet_C not yet in ro-pcap's catalog; it decodes the channel/checksum/structure but not the field values).

## G-P4-83 cause — why the client never shows a server-spawned pet (client files, 2026-12-22)

Pet_C (`/Game/MMO/AI/Pet/Pet`, parent MMOCharacter_C) resolves its owner on the client in `ExecuteUbergraph_Pet` (run from `ReceiveBeginPlay`):
- `self.AIOwnerPlayer = Cast<ModularPlayerCharacter>(<owner ref>)`
- `self.OwnerPlayerControllerNative = Cast<PlayerControllerNative>(...)`
- `self.BehaviorComponent.OwnerPlayer = self.AIOwnerPlayer`
- then `IsLocallyControlled()` branch; and every owner-dependent step is gated by `IsValid(self.AIOwnerPlayer)` / `IsValid(self.OwnerPlayerControllerNative)`: `SetBBKeyTargetActor(AIOwnerPlayer)`, movement `SetViewTarget(AIOwnerPlayer)`, display name `Concat('<', AIOwnerPlayer.PlayerName)`, `OwnerPlayerControllerNative.CheckLootOptions(...)`, `AIOwnerPlayer.AIGetLootItem(...)`.
- `UserConstructionScript` sets `self.m_unitType = 3` (the pet unit type). MMOCharacter_C reads `m_unitType` for FX/display branches (e.g. `m_unitType == 0` = player path), so a pet (3) takes the non-player branch.

Cause (matches the observed official pet = UDP Pet_C actor with an `OwnerPlayer` replicated ref + a matching TCP unit, m_unitType 3): if the server spawns Pet_C but the client cannot resolve the owner — `OwnerPlayer` replicated as null or as a NetGUID whose player channel was not opened on that client first — the `Cast<ModularPlayerCharacter>` yields null, `AIOwnerPlayer`/`OwnerPlayerControllerNative` are invalid, and the owner-gated BeginPlay path (attach/follow/loot/name) never runs. Combined with a missing matching TCP unit, the client has nothing to tie the pet to and does not show it.

Fix direction for our server: (1) replicate the Pet_C UDP actor's `OwnerPlayer` as an already-known player NetGUID (owner's actor channel opened BEFORE the pet's), (2) set `m_unitType = 3`, (3) send the matching TCP unit that ties pet→owner. Byte-level handle proof (which handle carries OwnerPlayer, handles {5,36}) is on the peer's decoder side.

Note: walk-zone field NAMES for ModularPlayerCharacter_C index >=76 on the patched build are the OLD table; rename via the build-diff mapping (e.g. 212 = DestroyInventoryStack, 108 = ClientReceiveLoot, 221 LootItem, 228 OpenLootContainer, 260 TryToLootBox). Pet loot = server ClientReceiveLoot (108); hand loot = TryToLootBox/OpenLootContainer/LootItem.

## CORRECTION (peer byte-proof + BP confirm, 2026-12-22) — supersedes the OwnerPlayer/parent/local claims above
Peer decoded the pet to the last bit (evidence: sdd/2026-12-19-phase-4-item/pet-evidence-official.md). Corrections to the two sections above:

- **Owner tie is NOT `OwnerPlayer` and `OwnerPlayer` is NOT replicated.** The wire owner link is the native **`Instigator`** (RepLayout handle 15) = the owner's player pawn. `Owner`/`Controller` on the pet = the pet's own AI controller. The tie to the matching TCP unit is **`IRep`** (handle 56). CONFIRMED from the Blueprint: `ExecuteUbergraph_Pet` does `AIOwnerPlayer = Cast<ModularPlayerCharacter_C>(GetInstigator())`, then `BehaviorComponent.OwnerPlayer = AIOwnerPlayer` — so `OwnerPlayer` is a LOCAL BehaviorComponent variable derived from `GetInstigator()`, not a replicated property. All owner-gated steps use `AIOwnerPlayer` (from Instigator).
- **Parent is `BP_NPC_Base_C`** (which derives MMOCharacter_C), not MMOCharacter_C directly.
- **Summon and dismissal are the SAME skill cast (TCP 0x19, type 18) used as a toggle; the SERVER spawns the pet.** The earlier "spawned locally by the owner's client" (old §12a/§13) is refuted.
- **G-P4-83 fix direction (corrected):** the server must set the pet's **Instigator** to the owner's already-known player pawn NetGUID (so `GetInstigator()` resolves on the owning client and the `Cast<ModularPlayerCharacter_C>` succeeds), and send the **IRep** tie to the matching TCP unit. Do NOT rely on replicating `OwnerPlayer` (it is not sent).
- **GetLootNpc loot radius = 6000.0 cm (60 m), measured from the PET**: `GetLootNpc` sets `TempDistnace = 6000.0` and compares `GetDistanceTo(lootNpc)` (context = self = the pet) against 6000.0.

### Pet identity table (answers "what says this is a pet + the pet number")
`DataTables/Pet/DT_PetInfoDB` (DT_PetInfoDB), keyed by **ItemNum** (the summon item id). Fields per row: **PetID** (the pet number), **PetName**, NameShow, mesh path, Status. Examples: ItemNum 508149400 → PetID 100031 "Otto"; 508149190 → PetID 100211 "Kitty (Siamese)"; 508149280 → PetID 100019 "Puppy3". The type-18 magic/skill cast references the summon ItemNum; the authoritative pet number/name/mesh is this table, not the magic row.
