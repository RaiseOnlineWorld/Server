# RE queue — open reverse-engineering requests for the RE peer

The RE peer session "rise" is offline. This file collects every open RE question so the peer can
pick them up when it is back; nothing here blocks the Phase 3 controller work unless a row says so.
When an item is answered, move its evidence into the named document, tick the box with the commit,
and take the matching gap row's resolution path.

Rules that apply to every request here: static reads are preferred; a live read (UE5CEDumper) is
allowed only on the local E2E client connected to our server, never on an official session, and it
is read-only. Never put a player id, a real name or captured values in a committed file (K125,
R-SEC-1).

Sources of the items: the Phase 3 gap rows owned by the peer (`docs/phase-1/gap-list.md`), the
open points of `docs/phase-3/blockers.md`, and the E2E-A re-run of 2026-12-16.

## Open requests

| Id | Question | Why it matters / what it unblocks | Where the evidence goes | Mode |
|---|---|---|---|---|
| RE-1 | **Craft-tool equip gate, residual:** confirm `getCraftingLevelByAllAssetDB(CraftingType, PlayerCraftArray)` reads the s2c `ClientReciveCraftInfo` rows (we now send the official initial 19 rows), and name the role of `player+0x1298/0x1299` for a craft tool. A live read of `player+0x1298,0x1299,0x12CC..0x12D0,0x1296,0xFFA,0x1051` with a Common tool in the bag would pin it exactly. | The client validator was disassembled statically (`Equip Item Check Gathering Validator`, 0x1e952). Our m-3 fix sends the craft list; the pair stays unverified. | `docs/phase-3/task-e2e-a-shop-inventory-equip.md` m-3, `guessed-values.md` | static or live |
| RE-2 | **Free/test-shop trigger:** the `Left_Top_Menu` sub-function (not the ubergraph) that sends `Server_GetFreeShop`; whether a client GM/authority check guards it; whether an unsolicited `Client_GetFreeShop(isAvailable = true)` shows the window at once. | K174/K175: the test shop stays an open item; the widget opens only through `OnGetFreeShop`. | `docs/phase-3/task-e2e-a-shop-inventory-equip.md` Q2/K175 section | live (`read_function_props` with the game open) |
| RE-3 | **Equip slot residue (G-P3-66):** which tool kind (150..157) takes which of `CRAFTITEM_*` 24..=30; `getCraftingEquipmentReqCharacterLevel`; code 17 (bags share it with consumables); codes 121..=125 per code; the `GetCospre*Info` mapper. | Those codes stay refused with a violation; a live read of `EquipmentArray[14..=39]` after equipping one item of each kind settles it. | `guessed-values.md` rows; `docs/phase-1/gap-list.md` G-P3-66 | live |
| RE-4 | **Area skill-block region (G-P3-34):** bounds of `BP_SpecialSkillArea_C` / `FishAreaSplineBox` (cooked asset); how "inside the area" is decided for `map_region_skill_rule`. | `SkillArea` cannot decide membership; affects Castle Defence War skills. | `docs/phase-3/blockers.md` G-P3-34 | static asset read |
| RE-5 | **`FText` wire form (G-P3-35, G-X-01):** net form of `OpenLootContainer.Name` and `LootError.Failed`. | Neither RPC has a generated codec; `LootError` is not sent. | `docs/protocol/coverage.md`; gap list | static |
| RE-6 | **`DropBox_C` relevancy defaults (G-P3-37):** cull distance, update rate, priority from the CDO. | Captured boxes close with `Relevancy`; ours may differ. | gap list G-P3-37 | live CDO read |
| RE-7 | **Bag index mapping (G-P3-41):** the `Inventoryv2_C.GetTabBagIndex` kismet cross-check (base 25 vs 0, which worn bag opens which tab, `InvToBag`/`BagtoToInv` target, `Amount` split, `BagItemInit`, `BagItemRemove`, `RobBagExpansionSlots`). | The three bag rows are Phase 4 pending evidence; nothing can serve until the base is settled. | `docs/phase-3/blockers.md` "Bag tab → inventory index"; gap list G-P3-41 | static BP |
| RE-8 | **Item-use carrier (G-P3-42):** `ServerUseItem` send path — which TCP opcode, if any. | Bag use currently has no carrier; skill-bar use is via 0x19. | gap list G-P3-42 | static |
| RE-9 | **Monster channel properties (G-P3-45):** what sets `RemoteViewPitch16`, `IsNpcSleep`, the `RemoteRole`/`Role` and `ReplicatedMovementMode` updates (AI controller aim and sleep rule in Blueprint bytecode). | The server never sets them; the 50 captured opens match bit for bit. | `docs/phase-3/official-session-mining.md` §14; gap list | static BP |
| RE-10 | **Shop check writers (G-P3-55):** writers of `+0xF41` and the controller's `+0x13B2` (both bodies read unnamed fields, stay neutral). | `player_busy_flag` and `owner_controller_blocked` are unwired. | gap list G-P3-55 | static |
| RE-11 | **Test-shop count (G-P3-59):** `ShopItem`'s call of `Server_TestShopGiveRewardItem` (the count for a single non-stacking item). | Rows of list 1000 with a single item and `sell_price` > 1 cannot be given correctly. | gap list G-P3-59 | static BP |
| RE-12 | **`ComputeMaxHP`/`ComputeMaxMP` residual (G-P3-67):** float width and operation order; the HP cap keyed by `m_bAuthority` ("16000 or a setting"). | The port keeps Phase 1 arithmetic; the cap is not applied. | `docs/phase-3/blockers.md` group 2; gap list | instruction-level read |
| RE-13 | **Same-victim kill-limit text (G-P3-93):** the body's send. | The attacker gets no message on the limit. | gap list G-P3-93 | static |
| RE-14 | **Type-4 buff types 10, 11, 16 (G-P3-112):** the apply's Blueprint or session A `#a8` per type. | Magic attack, exp and gold gains stay unwired. | gap list G-P3-112 | BP / observation |
| RE-15 | **Speed buff + slow together (G-P3-113):** arithmetic of buffs 6 and 40 and `Meditate`'s 210 `Speed`. | Last assignment wins (guessed); fold lives where it is not read. | gap list G-P3-113 | BP / observation |
| RE-16 | **Stand-up record (G-P3-129):** the client record on standing up (the official sitting ended in a town return); the `MyCharacter` ubergraph at offset 4577. | Not sent by us. | gap list G-P3-129 | static BP |
| RE-17 | **Revive (G-P3-134):** live trace of `RecoveryIsInitItemRecovery` for the scroll carrier (K164 trigger); observers' 0x03/0x09 on an in-place revive; whether both `FlySkillConsume` stone and dead player's `NeedStone` are taken. | Self revive of the Resurrection Scroll stays refused at gate 0. | `docs/phase-3/task-31-skill-revive.md`; gap list | live trace / official session |
| RE-18 | **Monster summon (G-P3-136):** the monster list of "Sigil of Monster Summon" (type-18 action 10, `action_id` 1); `Mark the Weakling` (255). | Both refused before charge. | `docs/data/tables/magic_type_18.md`; gap list | static |
| RE-19 | **Ranged montage (G-P3-145):** which `montage_type` and index a ranged monster swing sends (`OnAIPerformRangedAttack` is a separate native). | The 25 ranged types send the melee form or nothing. | `docs/phase-3/npc-attack-montage-count.md` | observation or static |
| RE-20 | **`MagicSendType` per skill (G-P3-146):** the per-skill column is not imported, so the server accepts any finite 0x19 mode-1 Location vector and cannot flag a BosYolla skill that sends non-zero; import the column or map it. | The new E2E-A2 handler accepts any finite vector (low violation not logged). | gap list G-P3-146; `catalog/tcp/opcodes/combat.toml` 0x19 | static / data import |
| RE-21 | **Attack buff entry (G-P3-111):** the store the buff's percent enters (`m_bAttackAmount` vs our recalc percent); a buffed damage sample. | Our choice is `guessed`; the displayed attack matches, the official hits fit a lower effective attack. | `docs/phase-3/task-28-buffs.md`; gap list | static / sample |
| RE-22 | **Stealth carrier (G-P3-132):** s2c 0x84 sub 5 `actor_invisibility_update` (never captured; values open) or the `OnInitializeStealth` relay. | Other players see a normal player while stealth is server-side only. | gap list G-P3-132 | static / observation |
| RE-23 | **Actor value 0x16 (G-P3-87):** the 11 captured s2c 0x16 frames tabulated with `ro-pcap walk-tcp` and the Blueprint event's meaning of the pair. | The record decodes but has no meaning and no sender. | `docs/phase-3/pending-rows.md` row 1; gap list | capture + BP |
| RE-24 | **0x30 refused-move reply (blockers R3-01 b):** is the failure reply `MoveItemFailed` or another 0x30 sub / distinct opcode? | Not capture-confirmed. | `docs/phase-3/blockers.md` R3-01 (b) | capture walk |

## Answered and closed (kept for the trail)

| Id | Answer | Commit |
|---|---|---|
| m-2 | 0x19 mode-1 trailing 24 bytes are the `Location` FVector, filled by the skill's `MagicSendType` (BosYolla zero, TargetLocation the aimed point). | `8c3247d6` (peer), `b728212` (our fix) |
| m-3 | The client's gathering-equip validator derives the profession level from `PlayerCraftArray`; we sent the craft list empty. | `8c3247d6` (peer reading), `960576ca` (initial craft list) |

| RE-25 | **`InitNpcClinet.BoxDropType` Enum pointer (G-P3-19):** live `read_function_props` of `PlayerControllerNative:InitNpcClinet` (expected null) before any non-zero `BoxDropType` is written. | Phase 1 sends only town NPCs with 0; the 8-bit width is statically verified only. | `docs/phase-3/blockers.md` "Needs a live read"; phase-0 G-P3-19 | live |
