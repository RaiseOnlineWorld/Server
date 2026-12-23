# POI cross-check: world map POIs against official-server spawns (Task 14f extra step, spec 0.9b)

Status: report. Unmatched entries go to the gap list (Task 21); they do not fail a test.

## 1. Inputs

| Side | Source | What was used |
|---|---|---|
| Wire (observed) | `C:\riseonlinepoc\logs\decoded\proxy-zone-198.51.100.173-22000-s2c.jsonl` (Lunaskar Kingdom, zone 2000) and `...-198.51.100.198-26000-s2c.jsonl` (Death Valley, zone 6000) | TCP 0x03/0x05 and 0x03/0x06 spawn lists (also inside 0x04 zlib frames), decoded with the prototype field codec (`server/components/tcp-field-codec.js`, layouts from tcp-field-matrix); the first 0x02/0x02 SmoothSync position, or 0x05/0x03 init transform, of the same actor id |
| Target (client data) | `content.map_poi` (= `data/worldmap/worldmap-pois.jsonl`), layers Mob, Boss and Npc | maps LunaskarKingdom (zone 2000); DeathValleyClassic, IsleOfConquest_Revize and 65LVLMap (all three carry zone 6000) |
| Spawner slots | level spawner slots (prototype export of the client levels, 1893 slots, including BigMapHide slots); `content.npc_ai_setting` | comparison A; spawner `Radius`; idle `MaxRandLocationDistance` |

Method: nearest neighbour in 3D (Euclidean), once against all POIs of the map and once against POIs with the same template name (`npc_template.name` of the POI identifier = the name in the spawn record; the TCP spawn record carries a name, no template id). Player characters and pets (unit type 0 and 3) are left out; no player data is reproduced here.

## 2. Coordinate system, axes, units

- Both sides use the **UE world frame of the level**: X forward, Y right, Z up (left-handed, Unreal convention), unit = **UE units = centimetres**.
- POI positions: `WorldMapPoiEntry.WorldLocation`, an FVector of doubles in world space.
- Wire positions: 0x02 SmoothSync `positionX/Y/Z` are f32 world coordinates in cm (tcp-field-matrix); 0x05/0x03 sends f64.
- No transformation is needed: both are world coordinates of the same level. The world-map tile/pixel projection is not involved.

## 3. Tolerance

- Quantisation of the 0x02 position: f32. At |coordinate| < 262,144 cm the step is 2^-6 = 0.0156 cm; at the largest POI coordinate (868,908 cm) it is 0.0625 cm. Negligible.
- Spawn radius uncertainty: a monster spawns within the spawner slot `Radius` and then wanders within the idle `MaxRandLocationDistance` of its template.
  - Beast (40021): slot `Beast3_13`, Radius 1500 cm, MaxRandLocationDistance 1500 cm, so the tolerance is 3000 cm.
  - Chicken (55006): slots `Chicken*`, Radius 1000 cm, MaxRandLocationDistance 1500 cm, so the tolerance is 2500 cm.
- **Tolerance per monster = 0.0625 + slot Radius + MaxRandLocationDistance.** Both terms are Rise data, so no value is arbitrary. Slot radii over all levels range from 200 to 17,374 cm (median 1000).

## 4. Result

Two comparisons:
- **A:** against the spawner slots of the level (the source the POIs are baked from, section 5).
- **B:** against `content.map_poi`.

| Zone | Monsters with a position | A: match a spawner slot of the same id within tolerance | B: match a POI within tolerance | No position on TCP |
|---|---|---|---|---|
| 2000 Lunaskar Kingdom | 11 (10 Chicken, 1 Beast) | **11 / 11** | 1 / 11 (Beast) | 0 |
| 6000 Death Valley | 0 | — | — | 26 Tower |

Details:

- **Beast (actor 543):** first position (178088.6, -44950.7, 2082.3). Nearest slot `Beast3_13` (id 40021) at 1408 cm; the Beast POI lies on that slot, so it is also at 1408 cm. Both are inside 3000 cm.
- **10 Chickens:** nearest slots `Chicken7`, `Chicken8`, `Chicken11`, `Chicken14` (id 55006, Radius 1000), at 622 to 1545 cm, all inside 2500 cm. These slots carry `BigMapHide = true`, so they have no POI. This is why comparison B finds no Chicken POI; it is not a data error.
- **26 Towers, Death Valley:** spawn records without any 0x02 or 0x05 position on TCP. Their positions are on UDP, which has not been walked. "Tower" is not a MonsterInfoDb name; the towers are server-only event actors (14h: AIA/BteamEventKule_C), see `content.npc_server_template`.
- **Death Valley monsters:** the capture has no other monster spawn with a position.

**Verification status of the POI table (K28):** the POI table is live-verified against the client (1764/1764, authoritative-source-map 9a). Its verification **against the official server** still rests on **1 POI** (the Beast). The 10 Chickens confirm the spawner slots, not POIs.

## 5. What the POIs are (finding that supports the result)

Comparing all Mob and Boss POIs with the spawner slots of the client levels (prototype export): **1339 of 1415** POIs (1314 Mob, 25 Boss) lie within 1 cm of a spawner slot whose monster list contains the POI identifier. A further 73 are farther away but the identifier still matches; 3 do not match. The world map POIs are therefore a baked copy of the level spawner slots. The live server spawns monsters at those slots within the slot radius. This explains why the single comparable monster lies 1408 cm from its POI.

## 6. Unmatched list (for the gap list)

| Zone | Actor name | Count | Reason |
|---|---|---|---|
| 6000 | Tower (server-only event actor) | 26 | no position on TCP; UDP not walked |

No monster with a position is unmatched. The 10 Chickens are matched by their spawner slots; they have no POI because the slots hide them from the world map (BigMapHide).

## 7. Limits

- Only two official captures with monster spawns exist. They yield 11 comparable monsters (1 against a POI), so this report confirms the method, the coordinate frame and the spawner slots, not the whole POI table. The POI table itself is live-verified against the client (1764/1764, authoritative-source-map 9a).
- A larger check needs a capture in a field zone with many monsters, plus the UDP actor positions.
- Reproduce: throwaway scripts `tmp/act3.js` (wire extraction) and `tmp/poix.py` (matching) in the 14f worktree.
