# Live-read results against RE-live-list.md (2026-12-22, build 3794, local server, read-only)

Live == Ghidra addresses (fixed image base 0x140000000, no ASLR). Each item is reported to the peer as it lands. No player names/ids/addresses/keys here — only class offsets, enum values and function addresses (game data).

## A2 — `Default__DropBox_C` network defaults — DONE (unblocks G-P3-35, G-P3-37)

Read from `Default__DropBox_C`:
- `NetCullDistanceSquared` @+388 (0x184) = **225000000** → cull radius = sqrt = **15000 uu** (15 m)
- `NetUpdateFrequency` @+392 (0x188) = **100**
- `MinNetUpdateFrequency` @+396 (0x18C) = **2**
- `NetPriority` @+400 (0x190) = **1.0**
- Bonus: `NetDormancy` @+361 = **DORM_Awake** (enum DORM_Never0/Awake1/DormantAll2/DormantPartial3/Initial4/MAX5); `bNetLoadOnClient`=true, `bRelevantForNetworkReplays`=true, `NetDriverName`=`GameNetDriver`.

## A3 — pawn movement defaults — DONE (unblocks G-P2-19, Phase-8 T18 height/angular rules)

From `NativeCharacterMovementComponent` (the pawn's CMC) + `SmoothSync` CDO:
- `GravityScale` @+424 (0x1A8) = **1.0**; `GravityDirection` @+480 = (0,0,-1)
- `JumpZVelocity` @+432 (0x1B0) = **210.0**
- `MaxWalkSpeed` @+648 (0x288) = **450.0**
- `MaxStepHeight` @+428 (0x1AC) = **45.0**; `MaxOutOfWaterStepHeight` @+776 = **40.0**
- `WalkableFloorAngle` @+468 (0x1D4) = **44.7651°**; `WalkableFloorZ` @+472 (0x1D8) = **0.71**
- `bAlwaysCheckFloor`=true; `NavWalkingFloorDistTolerance`=10
- SmoothSync: `syncAngularVelocity` @+804 (0x324) = **SyncMode::XYZ (0)** (enum XYZ0/XY1/XZ2/YZ3/X4/Y5/Z6/NONE7/MAX8); `isAngularVelocityCompressed` @+810 (0x32A) = **false**; `sendAngularVelocityThreshold` @+704 = 0
- Not in the CMC: an explicit fatal-fall limit (fall-death is a gameplay/server rule, no client CMC field). World `GravityZ` not read this pass (engine default -980 unless WorldSettings overrides).

## A4 — pawn +0x14D4 / +0x14D8 / +0x14E4 at rest — DONE values (writers still open, G-P3-75)

Read live on the own pawn, at rest (standing, idle):
- +0x14D4 = **0**, +0x14D8 = **0**, +0x14E4 = **0**
- Neighbours (context): +0x14DC = **100**, +0x14E0 = **100** (look like paired caps/percentages).
- Writers are not resolved here — a value-at-rest read cannot show them; needs a watch or a disp32 static scan.

## A5 — the two shop-check bytes (G-P3-55 / RE8-26 d) — DONE values (writers open)

- `IsBuyingSucces` source: **pawn +0xF41 = 0x00** (false, not buying)
- `IsSellinSucces` source: **controller +0x13B2 = 0x00** (false, not selling)
- Both neutral/false at rest, matching the ported state. Writers remain non-static-resolvable (live watch while opening a shop, or disp32 scan).

## A6 — the four vtable slots — DONE

Captured both relevant instance vtable bases live (fixed in .rdata): pawn vtable = `0x149E99BE0`, controller vtable = `0x149EC3460`, SocialSystem vtable = `0x149F099A8` (from its CDO, object+0x00 — CDO vtable == instance vtable).

- **controller +0xFF8** (`Server_UpgradeAwakeLevel` Impl) = `0x1412B41B0` → an **empty no-op** (ICF-folded asio stub). Expected for a client→server RPC: the client-side Impl does nothing; the client only marshals+sends, the body runs server-side. **No client body to read — server-authoritative.**
- **controller +0x1088** (sign-in reward hours Impl) = `0x1412B41B0` → same empty stub, same conclusion.
- **pawn +0xFA0** (`CanAttack` Impl) = `0x14577C2F0` → a **real two-actor body** (attacker param_1, target param_2, `bForce` param_3). It gates on: attacker/target validity (GObjects index), flags +0x1591, a crit-section-guarded active-effect list scan for type **0x16**, +0xF00/+0xF40/+0xFF8(==4)/+0xed6(!=4)/+0x15d4 states, and the virtual **vtable+0x1060** busy-gate on both actors, then `FUN_1457cbb90` (final range/faction test). **It does NOT read mount state (+0xCB8 / IsMount).** → Being mounted does not block `CanAttack` client-side (the attack-ready gate `MMONativePlayer_RAttackReadyGate` likewise never reads +0xCB8). A mounted player can attack as far as the client is concerned; any dismount-on-attack would be a server/anim rule, not a client gate. (Also answers P4-ROD Q5.)
- **SocialSystem +0x838** (animal exchange Impl) = `0x1456C4260` → a **client→server send thunk**: it packs 5 dwords from the UFunction param frame (the `ServerPlayerAnimalExchange(byte Index, int ItemID)` args, L1 idx173) behind a type tag and calls `FUN_1456d8830` (the socket send). So the animal-exchange path's client side is marshal+send; no client-side animal logic.

## A7 — `EShoutItemInfoType` full enum (values 7–9 were past the old catalog) — DONE

`//Script/RiseOnline/EShoutItemInfoType`: None0, ItemDropBad1, ItemDropGood2, ItemDropPerfect3, ItemUpgradeFail4, ItemUpgradeSuccess5, ItemUpgradeDraw6, **ItemUpgradeDismantleFail7, ItemUpgradeDismantleSuccess8, ItemUpgradeDismantleDraw9**, MAX10. The catalog's 0–6 confirmed; 7–9 are the dismantle-result trio. (The Phase-5→7 RPC closed byte/int param-type sweep via `read_function_props` is the remaining A7 work.)

## A8 — `QuestTaskStatus` / accepted-quest record — DONE (unblocks Phase 5 first quest records)

`//Script/RiseOnline/QuestTaskStatus` is a `ScriptStruct : TableRowBase` (super_props 8), **props_size 160**, read live with `read_class`. It IS the accepted-quest / per-quest progress record. Fields (offset, type):
- `completed` @8 i32
- `task1..task5` @12,16,20,24,28 i32 (primary task counters)
- `task1..5_mg_sh` @32,36,40,44,48 i32
- `task1..5_mg_st` @52,56,60,64,68 i32
- `task1..5_rg_ar` @72,76,80,84,88 i32
- `task1..5_rg_as` @92,96,100,104,108 i32  (four parallel sub-task counter banks — mg_sh / mg_st / rg_ar / rg_as — alongside the five `taskN`)
- `AccepDate` @112 DateTime(8); `ComplateDate` @120 DateTime(8)
- `Count` @128 i32
- `RepeatableDate` @136 DateTime(8); `QuestExpirationDate` @144 DateTime(8)
- `QuestHash` @152 i32; `QuestGroup` @156 byte

`NewQuestDurum` is **not** present as a live object/enum/property name (likely an older/renamed identifier; "Durum"=status). The live accepted-quest record is `QuestTaskStatus` above. `ClinetUpdateAcceptedQuest` / `AddAcceptedQuestDynamic` exist as the s2c fill / add functions.

## A1 — class net field tables (~359 guessed indices, G-P2-31) — NOT a direct memory read

`read_functions` on a class returns its full UFunction inventory (e.g. `ModularPlayerCharacter_C` = **529** UFunctions with addr/flags/params), which is a useful input. But the **FClassNetCache index→name table** A1 wants is built in the NetDriver per-UClass at runtime; it is **not a UObject field this dumper can read**. So A1 cannot be closed by a live read. It needs reconstruction (walk each of the six classes' replicated properties + net RPCs in net-cache order via the inventory) cross-checked against the peer's captures (the proven anchors ClientSetLocation=12, MulticastResetLocation=216). Flagged for a dedicated static+capture pass, not the live sitting.

## A9 — GM reward types (`Server_GmGiveRewardEx.iRewardType`) — nothing new live

Confirmed earlier (static): `iRewardType` is a plain **u8 with no enum** in the client. A live read cannot assign meaning to the values — the mapping lives server-side / in a capture of a GM grant. No client-readable answer.

## A10 — cape bonus-source reader (SkinUsedBonusType 0 item/1 skin/2 king) — static Ghidra task, not a value read

The value at rest is readable, but A10 asks for the **reader** (which native consumer selects the stat source). That is an xref/disassembly task on the setter `ChangeCapeSkinBonusType`@0x14550CE80 (_Impl at a pawn vtable slot) and the recalc that consumes the field — folded into the static phase, not a live sitting item.

## A3 addendum — world GravityZ (live) — DONE

`WorldSettings` (live): `WorldGravityZ` @816 = **-980**, `bWorldGravitySet`=false, `bGlobalGravitySet`=false, `GlobalGravityZ`@820=0. The map does not override gravity; effective = engine default **-980** × `GravityScale` 1.0. Completes the A3 height rule (Phase-8 T18) alongside JumpZVelocity 210 and WalkableFloorAngle 44.765.

## A10 / G-P4-90 — cape bonus-source (SkinUsedBonusType) — static ceiling (2026-12-22)

**Enum pinned** (Ghidra reflection strings @0x149db7090/7170/71d0): `SkinUsedBonusType::UseItemBonus=0`, `UseSkinBonus=1`, `UseKingBonus=2` (matches the 0 item / 1 skin / 2 king meaning).

**Setter is an inert client stub.** The UFunction exec-thunk `ChangeCapeSkinBonusType` @0x14550CE80 unpacks one byte and calls `(*this_vtable + 0xC40)(this, byte)`. `this` is the pawn (same thunk family as `CanAttack`, which resolved on the pawn vtable). Pawn vtable 0x149E99BE0 **+0xC40 = 0x1412B41B0 = the empty no-op** (the ICF-folded stub). So on the client the setter does nothing through this path — the cape-bonus-source is applied server-side / via replication, not by a local setter body.

**Reader not statically isolable from the symbol side.** The enum value strings have **no code xrefs** (reflection-only), and the thunk's only xref is the UFunction's own Func-pointer (DATA @0x1535f67d0), not a caller. So which native consumer selects the stat source from `SkinUsedBonusType` cannot be pinned by string/enum/vtable xref.

**To close G-P4-90 needs one of:** (a) a live field-watch — in-world, read the pawn/controller byte that holds `SkinUsedBonusType` before/after changing the cape source (item vs skin vs king), then disp32-scan its readers (client needed); or (b) a server-body read of the stat recalc. The three enum values above are the usable static result; the reader stays open. (Confirms the earlier RE8-26(c) "focused-read/needs-live" call.)

---

# Box-delay (loot box appears instantly on our server) — static + live (2026-12-22, PID 37500, Dorion, local server)

**Peer question:** official server shows the drop box a little *after* the monster dies (death animation ends); ours shows it at once (death→box 0–15 ms). Where is the delay (or its absence)?

## (b) Static — the native death→drop path has NO timer (decisive)
- **`FUN_1457a0400` (0x1457A0400) = the authoritative damage/death apply.** It subtracts damage from the NPC HP (`+0x1054`, clamped ±200000); when HP reaches < 1 it sets the death flags, calls the death vfunc `vtable[0x1ff]`, then **inline and synchronously**:
  1. rolls loot via `FUN_1457921b0` (see below),
  2. builds a reward/drop descriptor object (0xA8 bytes, vtable `UNK_149f45668`) filled with the rolled item array **and the death world-location** (`dVar5/dVar27/ppplVar12` = NPC pos + z+25),
  3. dispatches it with **`FUN_14561ebe0(param_1, 1, descriptor)`** — the spawn/replicate call.
- **There is no `SetTimer`, no delay/sleep, and no animation-length read anywhere between the death detection and the `FUN_14561ebe0` drop dispatch.** The box is created the instant HP hits 0. → **Our side confirmed: the server dispatches the drop synchronously in the death handler, so on our server the box can be spawned at death+0.** 
- **This does NOT by itself explain the official delay** (an inline dispatch here says nothing about what the official server does). Do not conclude "the official server adds a delay / montage gate" until the captures (part a) show it. If the official box also opens at death+0 on the wire, the pause the user remembers is likely **client-side** — a `DropBox_C` Blueprint that shows/unlocks the box later (its `ReceiveTick` / ubergraph / `OpenTime`), not a server delay. That BP read is the follow-up if (a) comes back "official is also immediate."
- **`FUN_1457921b0` (0x1457921B0) = the loot-roll generator** (not the box spawner): rolls drop quality + items using the player drop-rate (`+0xf28`), premium-item-rate tables (modes `_DAT_14beeb6b8` 1/2/3 with party-share divisors 0.56/0.41/0.36/0.31/0.29/0.27/0.24 for 2..8 nearby party members), writes up to 12 result rows (0x54 B each) into the caller array. No actor spawn, no timer here either.

## (c) Live — the drop box actor fields (`DropBox_C`, props_size 922)
Read off live boxes during an active ROWA kill session (Magical Looter auto-looting). Key fields + offsets:
- `InitialLifeSpan` @100 (float) = **30** → the box actor auto-destroys 30 s after spawn.
- `IsOpen` @736 (bool, native), `BoxType` @737 (byte), `BoxOwnerNPC` @744 (obj), `BoxInventory` @752 (TArray<InventorySlotInfo>, elem 104 B), `LootRights` @768 (TArray<obj>).
- `FareOver` @784 (bool, native), `OpenTime` @792 (**double**, world-time stamp), `BoxLife` @904 (**double**), `IsHideLoot` @820 (bool, native).
- `OwnerID` @800 (FString — holds the looting character's name; **redacted**, PII), `OwnerParty` @816 (int, −1 = none), `LocalPlayer` @912 (→ our pawn).
- `PlayerSpecialItem` @824 (TMap<int, PlayerBoxItem(24B)>).
- **`Is Magic Hand` @920 (bool) = true, `MagicOpen` @921 (bool) = true** on the boxes we saw → the **Magical Looter** opens them through the "Magic Hand" auto-loot path (instant, bypasses the manual open). On a consumed box: `IsOpen`=false, `BoxInventory` count 0, `bActorIsBeingDestroyed`=true, `OpenTime`=`BoxLife`=0 (the timed-open stamps are only set on a manually-timed open, not the auto path).
- Net defaults on the box: `NetCullDistanceSquared` 225000000 (15000 uu), `NetUpdateFrequency` 100, `MinNetUpdateFrequency` 2, `NetPriority` 1, `NetDormancy` DORM_Awake, `RemoteRole` ROLE_Authority / local `Role` ROLE_SimulatedProxy (confirms it is a server-spawned replicated actor, client is a sim proxy).
- The dead NPC (`BP_NPC_Base_C`): `OnDeathDisappearTime` @13312 (double) = **60** (corpse lingers 60 s), `CanCheckForLoot` @13328 (bool), `LootRights`@13336, `LootExp/LootCoin/LootLoyalty/LootActionPoints` @13616/13620/13624/13776. No montage-length field gates the drop on the client side.

## (a) Capture (death-record → DropBox channel-open timing) — STILL TO DO
Needs the pcap/zone-capture parse (death opcode 0x14/0x84 → DropBox_C actor-channel open, per kill, per monster type) to quantify the *official* delay for comparison. Our side is already answered by (b): synchronous, no timer. Queued.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---

# B3/C2 — live EquipmentArray (2026-12-22, PID 37500, action-free, read-only)
`ModularPlayerCharacter_C.EquipmentArray` @offset 4336, TArray<InventorySlotInfo>, 40 slots, elem 104 B.
**InventorySlotInfo layout (live):** `ItemNum`@0 i32, `Amount`@4 i32, `SlotNumber`@8 i32, `Duration`@12 i32, `RemainingRentalTime`@16 i32, `ExpirationTime`@20 i32, `Ruin`@24 (64 B `ItemRuinSlot` — the rune-socket block, cf. B5), `SerialNum`@88 i64, `bFlag`@96 u8.

Current gear (item numbers are game data; no PII):
- Slots 1,3,5,7,8,9,10,13 occupied (main worn gear, seen in the first page): e.g. 242003001, 320110024, 800751000, 340110036, 160100041, 330150034, 241002001, 241005001.
- Slot 14 (810638130, Duration 4200), 15 (808270000) — appearance/costume range (0x302D….).
- Slot 18 occupied: ItemNum 0x302D5FC0 (~808.27M, costume/appearance range), Duration 0.
- **Slots 24–29 occupied: ItemNum 0x0B67A998..0x0B69EFA0 (~191.6M range), Amount 1, Duration 6400 each — the TOOL slots** (C2 / G-P3-66 table says tools = slots 24–30; six of the seven are filled).
- Slots 0,2,4,6,11,12,16,17,19–23,30 and **31–39 EMPTY** (SlotNumber −1, ItemNum 0).

**B3 status:** the costume/bag slots **[31..39] are all empty this session**, so their per-index kind/slot codes still can't be observed — B3 needs a sitting where costumes/bags/badges/bangle/gorget are actually worn. **C2 partly answered:** tool slots 24–29 are populated (confirms tools occupy the 24–30 band). The 104-B `InventorySlotInfo` with the 64-B `Ruin` socket block is confirmed live for every equipment entry.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## (a) Capture — official death → DropBox open timing (DECISIVE: official is ALSO immediate)
Source: `captures/phase3-official-20261212-173003_00001_20261212173003.pcapng` (official session, 217042 frames, ~40 min). Frame timestamps via tshark (`frame.time_relative`); events from `tests/golden/2026-12-04/phase3/official/udp-{death,opens,loot}.jsonl` (source_ref = `pcapng#frame`). Events found for this pcap: **37 `NPC_C.DeathNotify`**, **117 `DropBox_C` channel opens**, **38 `OpenLootContainer`**, 120 `BP_NPC_Base_C` opens.

**Matching caveat (honest):** the decoded `DeathNotify` carries no position/NetGUID in the jsonl (param_bits 1 — just the death flag on the NPC's channel), so death↔box cannot be **position**-matched from these records. Paired instead by **time**: each death → the next `DropBox_C` open. In a serial grind this is reliable, and the result self-validates (a tight sub-40 ms cluster). `DropBox_C` opens (117) far outnumber deaths (37) because an actor channel **re-opens on re-entering relevancy** — those re-opens are the far-out deltas and are excluded below (the relevancy/bandwidth caveat).

**death → next DropBox open, all 35 matched (ms):** 15,16,16,16,16,16,17,17,18,19,31,31,32,32,32,32,33,33,34,35,35,36, **587**, then 2221, 3120, 5027, 9073, 15882, 16631, 16999, 18883, 38408, 65766, 117142, 139808.
- **Clean spawn cluster (≤ 2 s, the real kills): n=23 → min 15 ms, median 31 ms, max 587 ms.** The 22 tightest split bimodally ~15–19 ms (10) and ~31–36 ms (12) — i.e. **1.5–3.5 net ticks** at the box's `NetUpdateFrequency` 100 (10 ms). One at 587 ms.
- The remaining 12 (2.2 s … 140 s) are relevancy re-opens / boxes that only came into range later → excluded from the spawn-delay number.
- **Monster type:** every death here is `BP_NPC_Base_C` archetype_checksum **1023855255** — a single mob type in this capture, so no per-type comparison is possible. The delta is effectively a **near-zero constant**, not type-/animation-length-following.

**DropBox open → next `OpenLootContainer`:** n=28 (≤10 s) → min 653 ms, median **1050 ms**, max 8167 ms. That ~1 s is the looter's reaction/auto-loot latency, separate from the spawn.

### Conclusion (what to build)
**The official server spawns/opens the drop box essentially immediately too — median ~31 ms (≈ next net tick) after the death, not "a beat later."** So the pause the user remembers is **NOT a server-side spawn delay** and must **not** be rebuilt as one. On our server the death path dispatches the drop synchronously (part b) → our 0–15 ms is in the **same regime** as the official 15–36 ms; the ~15 ms gap is just net-tick phase, not a behavioural difference. If a visible "box appears after the death animation" still needs matching, it is **client-side** — the `DropBox_C` Blueprint shows/unlocks the mesh+widget after the NPC death montage (its `ReceiveTick`/ubergraph/`OpenTime`), which is a client cosmetic, not a server timer. Recommend: do not add a server delay; if desired, match the client-side reveal in the `DropBox_C` BP.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Client-side reveal — `DropBox_C` Blueprint (static kismet, confirms the pause is cosmetic)
`DropBox` BP (`/Game/MMO/Blueprints/DropBox/DropBox`) functions: `ReceiveBeginPlay`, `ReceiveTick`, `BoxOpen`, `IsHidingBox`, `IsEmtyLoot`, `BoxLootFindItem`, `ExecuteUbergraph_DropBox`. BeginPlay/Tick/BoxOpen all jump into the ubergraph. The reveal is driven **entirely client-side** from `ReceiveTick`:

1. **Ownership hide** — `IsHidingBox` ("Gizle" = hide): `Gizle=false` only if `BoxType==0 && LocalPlayer.PlayerName==OwnerID` (you own it) **or** `LocalPlayer.PartId>-1 && PartId==OwnerParty` (your party); else `Gizle=true`. The ubergraph does `self.IsHideLoot = IsHidingBox()` then `SetActorHiddenInGame(self.IsHideLoot)`. → a box you have no loot right to is simply hidden, no timing involved.
2. **Proximity gate** — the open/loot branch runs only when `VSize(boxLoc − LocalPlayer.Loc) <= 300.0` (300 uu).
3. **Reveal + animation** (the perceived "beat"): cast `LocalPlayer`→`MMOPlayerCharacter_Interface_C`, call `BI_GetBoxTime(BoxTime)`; if `GetRealTimeSeconds() > BoxTime` → `BI_TryToLootBox(self)`, and if `!IsOpen` → `IsOpen=true` and **`BoxMesh.PlayAnimation(sandik_Anim_Sandik_Kapak, false)`** ("sandık/kapak" = chest-lid open animation). (`BI_GetBoxTime` returns 0.0 if the interface cast fails.) Else it PrintStrings `'failed kutu Time'` (leftover debug).
4. **F-key manual open** — within range + `WasInputKeyJustPressed(F)` + `GetRealTimeSeconds() > OpenTime` → `OpenTime = GetRealTimeSeconds() + 3.0` (a **3.0 s** re-open debounce), `FareOver=false`, `BoxOpen()`, show `DropBoxWidget` (`OpenDropBoxWidget(OwnerID)`).

**So the user's "box appears a little after the monster dies" is this client sequence** — the box actor already exists (server spawns it at death+~0, capture-confirmed), but the client only reveals/opens it once the player is within 300 uu **and** the per-player `BI_GetBoxTime` throttle elapses, then plays the chest-lid animation. **No server timer; no montage-length read on either side.** Our client shows it "at once" because the **Magical Looter / Magic Hand** path (`Is Magic Hand`/`MagicOpen`, live) drives `BI_TryToLootBox` immediately instead of waiting for the human to walk up. `OpenTime`/`FareOver` (the live fields that read 0 on auto-looted boxes) are exactly this client reveal clock, not a spawn stamp.

**Build guidance (final):** do not add a server-side box-spawn delay. If a visual "beat" is wanted, it lives in the `DropBox_C` BP reveal (proximity + `BI_GetBoxTime` throttle + `sandik_Anim_Sandik_Kapak`). The server side is correct as-is (synchronous spawn, matches official 15–36 ms).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Box-delay — refinement after peer's challenge (same client on our server shows it at once)
Peer's point: the user runs the **same client** on our server and sees the box at once, so a pure-client reveal would behave identically on official → something in the environment/server send must differ. Measured from the same capture:

**(1) Killing blow → DeathNotify → box** (combat-m1.jsonl groups 3 fully-recorded kills F1–F3; op8 = the monster-HP update, decreasing):
- **F2 (clean, HP tail … 356 → 76 ≈ killing blow):** `DeathNotify` lands **−2 ms** vs the last combat record (i.e. simultaneous with the killing blow), and the `DropBox` open **+29 ms** after it. → on official, **DeathNotify is NOT late relative to the killing blow, and the box is +29 ms** — the same 15–36 ms regime, no server hold.
- F1/F3: their combat windows are noisy (F1 shows HP bouncing = adds/relevancy; F3 only 13 recs, the kill itself not in the window), so only F2 gives a clean killing-blow→death→box. One clean kill, stated as such — not fit to a rule.
- **Ours (for comparison, from the native path + our server):** killing blow, death and box all within ~0–15 ms (synchronous dispatch, part b). → **official and ours are the same server regime.**

**(4) DeathNotify coverage:** 37 `DeathNotify` vs 117 `DropBox` opens vs 38 `OpenLootContainer` vs 120 `BP_NPC_Base_C` opens. The 117≫37 is actor-channel **re-opens on re-entering relevancy** (one box re-announced many times), not 117 kills. 37 deaths ≈ 38 loots ⇒ `DeathNotify` is sent ~once per killed+looted monster. So the 23 clean death→box pairs stand for ~23 real kills where both the death and the first box open were in relevancy.

**So the server does not delay the box.** Then why does official *look* later while ours is instant on the same client? Two causes, neither a server spawn-timer:
- **(most likely) the Magical Looter confound.** Our live boxes read `Is Magic Hand = true`, `MagicOpen = true` — the looter drives `BI_TryToLootBox` **immediately** (no walk-up, no animation wait). The official capture player was looting **manually**, so the client reveal applies: proximity ≤300 uu + the `BI_GetBoxTime` throttle + the chest-lid animation, which is exactly the **box-open→OpenLootContainer ~1050 ms** we measured. That ~1 s *is* the "beat". Same client, different behaviour because one session auto-loots and the other walks up.
- **`OpenTime` is a client reveal clock, not a server stamp.** The DropBox spawn bunch is ~25 bytes (position + `OwnerID` + a few small fields; `replaced:["OwnerID"]`) — no 8-byte double, and `DropBox_C` is absent from the class-net-field-tables dump, i.e. `OpenTime`/`FareOver`/`BoxLife` are **not replicated**; the BP sets `OpenTime = GetRealTimeSeconds()+3` locally on a manual open. So the "server sends a future OpenTime" idea is **not supported** by the bunch.

**To close it apples-to-apples (open):** (a) a **non-auto-looted** box read on OUR server (turn the Magical Looter OFF, kill one mob, leave the box) — compare its reveal timing to official manual loot; needs a user action (queued with B-section). (b) a field-by-field decode of the official `DropBox` spawn bunch vs our `crates/ro-game` loot-box open, if an exact replicated-field diff is still wanted (I'd need the ro-pcap DropBox bunch layout). **Corrects my earlier "client cosmetic — final"**: the server is not adding a delay, but the clean cause (Magical-Looter-on vs manual) is an environment difference, confirmed only once (a) is read.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

### F2 correction (peer): the killing blow itself was NOT captured
F2's op8 HP tail ended at **76, not 0** — so the record that takes HP to 0 (the killing blow) is NOT in the captured window; F2's "DeathNotify −2 ms vs last combat record" is measured against the last *visible* hit, not a proven HP-0 record. Treat F2 as indicative only. **The solid, unchanged result is the 23 `DeathNotify`→`DropBox` pairs at 15–36 ms (median 31 ms).** Also: if the user wore the Magical Looter on the official server too, the looter cannot explain the difference — hence the apples-to-apples non-auto-looted read and the bunch diff below remain the deciders.
