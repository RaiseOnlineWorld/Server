# Phase 3 E2E-A: shop, inventory, equipment on the real client (Task 38)

The method is the one of `docs/phase-2/e2e-a.md`. The user runs the client on our local development
server and reports what each screen shows; the evidence comes from the server log and the
development wire log, given as counts, record names, record ids and times only. No credentials, no
payload lines, no player or account names are quoted (K120).

The players are **the test Rogue** (character 3) and **the test Warrior** (character 4), both level
80 with 100,000,000 gold. All times are server local time.

This document covers the Phase 3 E2E-A checkpoints of Task 38 (spec §17 Phase 3 criteria 1–3) and
the two fix rounds that followed: the E2E-A fix round (merged `0f7d3f40`, 33rd merge) and the
E2E-A2 fixes (merged `827af403`, 42nd merge).

## Round 1 (2026-12-14–15)

Setup: release build at `731e5821`; the development database prepared by `ro-import import` and
`level-spawner` (`docs/phase-3/...` ledger); `items.permissive_equip` true in the development
config at the first look; characters 3 and 4 level 80 with 100,000,000 gold; `test_shop_open`
true; wire log `logs/wire.log.2026-12-14`.

### Checkpoint (user)

| Check | Result |
|---|---|
| Buy potions and arrows from the Dorion merchants (lists 253 and 255), a weapon and an armour piece | OK: "satın almalar ok" |
| Equip and unequip, character window and weight | **FAIL at first**: another class's items and items above the stat requirements could be equipped. Cause: `items.permissive_equip` true in the development config (K102 dev fallback, Task 22's rules already existed). Switched off in the development config and in the fix round; the re-run shows the Dex refusals correct |
| Two daggers and a bow: arrows and the displaced hand | **FAIL**: with two daggers and a bow the bow stayed in one hand and a dagger in the other; the official client empties a hand automatically. Fixed: arrows go to `ArrowSlot` 108, a bow is two-handed, the server sends the take-off records (`0x29/0x03` + `0x29/0x02` item 0); a weapon never goes into a craft slot (peer: `0x29/0x01` is the only sub that writes `EquipmentArray`) |
| Split/merge in the inventory | **FAIL**: the server accepted inventory split and merge; Rise has neither (split and merge happen only at the bank on deposit/withdraw, K132 Q2). Refused with `MoveItemFailed`; the bank path is Phase 4 |
| Destroy an item | Server behaviour OK but the official client asks for confirmation; the confirmation is client-side (peer RE), the server's immediate destroy is correct. The client dialog itself was not re-tested |
| Craft/gathering tools | **FAIL**: "It is not suitable for you"; no request reached the server. Peer: the client gate `NativeItemEquipAvailable` refuses client-side; the gathering tools take the craft path (`IsCraftingEquipment`) into `CRAFTITEM_*` 24..=30. Our server accepted them in the fix round after a live read (the client sends `ServerEquipItem` with a `CRAFTITEM_*` slot for tools) |
| Test shop in Dorion | **FAIL**: not found. The client never sent `Server_GetFreeShop`. Peer: the opening path is a `Left_Top_Menu` sub-function or an NPC with shop list 1000; a list-1000 NPC opens the ordinary merchant window, not `ShopItem` (K175); K175 was withdrawn by the user ("kalsın") |
| Use a potion from the bag and the skill bar | Potions were refused at full HP/MP (the full-HP refusal was a misreading of the captures; removed in the fix round, K164/K168); the shared potion lock, the rejuvenation lock and the heal-over-time rule were rebuilt in fix rounds 1–5 |
| Sell the weapon back | OK ("satışta para geri geld item satta sorun yok") |
| Buy far from the merchant | Refused as expected |
| Log out and in | OK |
| Restart the server (admin shutdown), log in again, values kept | OK |
| Another player sees the equipment change (second PC) | Not run in this round |
| Monsters exist and attack | **FAIL**: no monsters at all; the dev DB's spawn tables were empty (`spawn_point` 0). `ro-import import` + `level-spawner` filled 2494 spawn points; Task 35's `npc_stat` migration added the monster rows |

### Fix rounds 1–5 (merged `0f7d3f40`)

Each finding became a fix round with a test first. Topics: potions at full HP/MP and the shared
potion family lock (K164, K166, K168, K170), two-hand take-off records, 113..=119 and craft slots
24..=30, inventory split/merge refused, arrows to `ArrowSlot` 108, the development
`permissive_equip` switch off, the inventory merge refusal answered with `MoveItemFailed`. Each
round was reviewed; the round notes are in the ledger
(`.superpowers/sdd/2026-12-11-phase-3-combat/progress.md`) and the scoped reviews in
`.superpowers/sdd/2026-12-11-phase-3-combat/e2e-a-fixes-*.md`.

### Wire log (`logs/wire.log.2026-12-14`)

249 lines, 4 client sessions in the window. Product records in the top of the tally:
`rpc:MMOPlayerController_C.E106F975E` handled 59 (a phase 8 call, not served), `HelmetHidingEquip_Server`
and `ServerHideHelmet` not served 28 each (phase 4), `tcp:0x82:client_clean_status_report` received 18
(stub), `ChangeCapeSkinBonusType` not served 16, the login-time stubs 4 each
(`ClientReciveCraftInfo`, `ClientReciveAnimalsInfo`, `ClinetRecvSkillOpen`,
`ClientExternalBonusInfo`, `ClinetSendNft`, `Client_SetAutoLootingOptionsResult`), `GetServerQuest`
handled 4. No `Server_GetFreeShop` and no `ServerEquipItem` refusal lines in the tally.

## Round 2 re-run (2026-12-16)

Setup: release build at `e2e-release-build` (16:15, from the integration tip of 15 Dec); server
started 16:38 with `config/development.toml` (no local override; `permissive_equip` false), Dorion
1 and 2 running, 325 Dorion spawn points. Wire log `logs/wire.log.2026-12-16`; server log
`logs/ro-server.log.2026-12-16`, console `tmp/e2e-server-console.log`.

### Checkpoint (user)

| Check | Result |
|---|---|
| Equip rules (other class, stat requirements) | OK: Dex refusals correct in the server log (`equip refused; no answer (R3-02) ... refusal=requirement Dexterity is not met`, item 110070041) |
| Buy and sell | OK |
| Drops | OK |
| Monster animations | OK |
| Monsters attack the player | Not conclusive: the L80 character kills low-level monsters in 1–2 hits and gets no experience (gray); no monster attack was exercised. Needs a GM-spawned strong monster |
| Monsters float above or sink into the ground | Open: the server has no ground height; the spawn point and the target give Z. K178 (user): ground height at the start of Phase 4; the full navmesh stays Phase 8 (K18, G-P8-12) |
| Craft tools (Common Sickle/Pickaxe/Fishing Rod, kinds 150–157) | **FAIL**: "It is not suitable for you" still client-side, no equip request reached the server |
| Quick Shot (Rogue arrow skill) | **FAIL**: the client disconnected. Root cause: c2s `0x19` mode 1 trailing 24 bytes are the `Location` FVector, not constant zero; our catalog held them as constant-zero `reserved_16/24/32`, the decoder refused the frame (`SkillCast.reserved_16: not the constant value`), a medium violation closed the connection |
| Test shop | Still not reachable; K175 withdrawn (a list-1000 NPC opens the ordinary merchant window). The test shop stays as it is (K174 remains in development only) |

### E2E-A2 fixes (merged `827af403`)

- **m-2 (`b728212f`, `bed62b39`)**: catalog `reserved_16/24/32` become `target_location_x/y/z` (f64,
  uu, any finite value), regenerated; the handler takes any finite vector and refuses a non-finite
  one; the real Quick Shot frame decodes byte for byte and encodes back; the captured priest zero
  vector still decodes. The per-skill `MagicSendType` is not imported (G-P3-146), so a BosYolla
  skill that sends a non-zero vector is not flagged.
- **m-3 (`960576ca`)**: the peer's first reading (five profession levels in the player) was
  corrected by a static disassembly of the client's `Equip Item Check Gathering Validator`
  (`ModularPlayerCharacter_C`, script at 0x1e952): it calls `getCraftingLevelByAllAssetDB(
  CraftingType, PlayerCraftArray)`, and `PlayerCraftArray` is filled by s2c
  `ClientReciveCraftInfo`, which we had answered empty since Phase 1. The server now sends the
  official initial list: 19 rows, `cType` 0..18, `cXP` 0, `TimeDuration` 0 (phase-1
  `character-values.md` line 142); zero experience maps to profession level 1, so the Common
  tools pass the gate. The server's own equip rules never gated on a profession level.

### Wire log (`logs/wire.log.2026-12-16`)

98 lines, 2 client sessions (16:49 and 16:52). Product records: `E106F975E` handled 16 (phase 8),
`ServerHideHelmet`/`HelmetHidingEquip_Server` not served 10 each, `ChangeCapeSkinBonusType` not
served 8, `tcp:0x82:client_clean_status_report` received 7, `ServerhideWing` not served 4, the
login-time stubs 2 each, one refused `tcp:0x19:skill_cast` (the Quick Shot frame above). The three
refused equip attempts for item 110070041 are in the server log, not the wire log.

## Round 3 status (2026-12-18): not run

The E2E-A2 build was rebuilt (release, 23:06) and the development server restarted with it at 17:12
(boot complete, 325 Dorion spawn points, health ok). The user could not log in: the login server and
the game server are set up for the LAN address (192.168, `docs/phase-2/two-pc-setup.md`) and the user
is not on that network; the re-test waits for the user (network and client access). No checkpoint of
round 3 has been exercised yet.

## Still to verify on the E2E-A2 build (round 3)

- craft tools equip (m-3) on the new binary; Quick Shot no longer disconnects (m-2);
- a strong monster attacks the player (GM spawn; the earlier kills were low-level and gray);
- the destroy confirmation dialog (client-side), the test shop entry (K174/K175), the second-PC
  equipment view.

## Open items carried from E2E-A

| Item | Where |
|---|---|
| Ground height of the maps (monsters at the wrong Z) | K178: Phase 4; K18/G-P8-12: navmesh Phase 8 |
| Test shop trigger and gate | `docs/phase-3/task-e2e-a-shop-inventory-equip.md` Q2/K175; RE-2 in `docs/phase-3/RE.md` |
| Equip slot residue (tool kind -> craft slot, 121..=125, costume mapper) | G-P3-66; RE-3 in `docs/phase-3/RE.md` |
| `MagicSendType` per skill | G-P3-146; RE-20 in `docs/phase-3/RE.md` |
| `player+0x1298/0x1299` requirement pair | RE-1 in `docs/phase-3/RE.md` |
| Second-PC equipment visibility | re-test with the two-PC setup (`docs/phase-2/two-pc-setup.md`) |
