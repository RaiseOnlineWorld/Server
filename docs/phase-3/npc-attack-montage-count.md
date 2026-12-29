# NPC attack-montage variant count (V) — for the s2c 0x26 index rule

Companion to [`task-g-p3-70-montage.md`](task-g-p3-70-montage.md). Answers: **can `V` (the number of basic-attack montage variants per NPC type, which bounds the s2c 0x26 `index`) be read statically from client assets?** — **Yes, for every one of the 1104 monster types.**

Data file: [`npc-attack-montage-count.jsonl`](npc-attack-montage-count.jsonl) (one row per NPC type).

## Source & method (reproducible)
The decoded monster table `monster-info.jsonl` (MonsterInfoDb / NpcTable, extracted from the PAK snapshot) carries each monster's melee attack-montage array directly:

```
ai.AttackSetting.Melee.AttackMeleeBehaviorConfig.Animations   // array of AnimMontage refs
```

**`V_melee = len(Animations)`**, and the s2c 0x26 `index` selects into that array (`0 .. V−1`). The *selection mode* is the sibling flags in the same config: `RandomAnim` and `AscendingOrderAnim`.

Extraction script (POC repo, reads `data/database/monster-info.jsonl`, read-only, no PAK key):
`scripts/extract_npc_attack_montage_count.py` → writes this jsonl. The importer can reproduce it from its own decoded MonsterInfoDb by reading the field path above; no raw PAK/asset parsing is needed (the montage list is already a resolved array of `ObjectName`/`ObjectPath` refs in the table).

Each data row: `id`, `rowKey`, `name`, `npcRank`, `class`, `V_melee`, `melee_mode`, `RandomAnim`, `AscendingOrderAnim`, `V_ranged`, `melee_montages` (the montage asset names, e.g. `HARPY_attack1_Montage`).

## Results (all 1104 monster types)

Build 2026-12-23 (P9-460) adds one row to the `.jsonl`: Hexcaller 70037, two melee montages, random (read from the snapshot's `monster-info.jsonl` the same way).
**V_melee distribution:** `0→230, 1→94, 2→512, 3→214, 4→43, 5→7, 10→4`.

**Selection mode:** `random → 780` (every V≥2 monster), `single → 94` (V=1), `none → 230` (V=0).
- **Every multi-variant monster (V≥2) has `RandomAnim = true`; none use `AscendingOrderAnim`.** So the index is a **uniform random pick over the monster's own `Animations` array** — exactly the mechanism the capture showed. There is no ascending/round-robin monster in the data.
- `V=0` (230) = town NPCs (merchants, quest givers — `name` starts with `[…]`) and a few ranged-only mobs: **no melee montage, so no melee 0x26/type-5 is sent for them.**

Representative combat monsters by V (from `melee_montages`):
| V | count | examples |
|---|---|---|
| 1 | 94  | Chupabat, Wraith, Mushoon (single attack anim → always index 0) |
| 2 | 512 | Spider, Zombie Axeman, Awful Beast, Angry Crab, Beholder |
| 3 | 214 | Harpy (`attack1/catchPrey/attack3`), Manki, Bloody Zombie, Hunter Orc |
| 4 | 43  | Gorgon, Lizard Dragon, Gor'Khan, Macebearer |
| 5 | 7   | Overlord, Trickster Pumpkin |
| 10| 4   | Scavenging Harpy, Ravenous Harpy (elite/boss) |

## Agreement with the 2026-12-12 capture ✔
- The capture's uniformly-spread beast cluster used exactly indices `{0,1,2}` → **V=3 monsters**. V=3 is a populated class (214 types; Harpy/Manki/etc.), all `RandomAnim=true` → uniform 1/3, matching the pooled 66/55/64 (χ²=1.11).
- The capture's 12 types seen **only at index 0** → **V=1 monsters** (94 types; Chupabat/Wraith/Mushoon class). A V=1 monster can only ever send index 0.
- The capture's maximum index was **2** across all 352 frames — consistent with the player fighting low-level Dorion mobs (V≤3); the data's higher-V monsters (bosses) simply weren't in that fight.
- (Exact capture-instance → type-id mapping needs the spawn records and is not required: the structural agreement — V=3 uniform, V=1 single, RandomAnim universal — is unambiguous.)

## Server rule (final)
For a monster basic (melee) attack, send `index = uniform rand(0 .. V_melee−1)` where `V_melee` is this table's value for that NPC type (join on the `npc`/MonsterInfoDb row `id`). `V=1` → always `0`; `V=0` → that type has no melee montage (do not send a melee 0x26/type-5). Do **not** send a melee montage index `≥ V` for a type — the client would index past its `Animations` array.

## Caveats
- Non-basic `montage_type` codes (ranged, skill, death) were not observed as 0x26 in the capture; `V_ranged` is recorded here for when the ranged montage_type is identified, but the ranged 0x26 wire form is not yet confirmed.
- `duplicateRow` rows exist (same monster at multiple `rowKey`s); join on `id` and they carry identical V.
