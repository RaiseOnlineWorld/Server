# K355 / K245 — monster family + rank catalog (static, client data) (2026-12-26)

The user asked to settle the monster **family** (and level) statically from the SDK + client data, the
live game being closed. Family/rank/name are recovered here; level is not in client data.

## Source + method
`data/raw/dt-runtime-json/MonsterInfoDb.json` (the client `MonsterInfoDb` DataTable, row struct
`MonsterStructe`, 1104 rows). Extracted by the idempotent `scripts/extract_monster_family_catalog.py`
→ `monster-family-catalog.csv` (committed next to this doc). Monster/NPC names are game data (committable).

Per row: **npc_id = the DataTable ROW KEY** (= the replicated NPC_C `SpawnSSid`, the K355 join key),
**Name**, **FamilyType** (int), **NpcRank** (int), **NpcTitle**. The row's `SSID` *field* is NOT the key —
it holds copied defaults in ~909/1104 rows (peer K355 estimator, 2026-12-26; e.g. 8916), so the catalog is
keyed by the row key and `SSID` is kept only as a `ssid_field_defaulted` cross-check column. Now 1104
distinct npc_ids (e.g. 20007 Wyvern boss, 70001 Tyrant, 70002 Mountain Harpie).

## Settled (static)
- **FamilyType is populated and meaningful** — distribution across the 1104 rows: 0 ×317 (town NPCs /
  unfamilied), 19 ×185, 13 ×107, 31 ×81, 24 ×55, 9 ×42, 32 ×38, 12 ×33, 28 ×31, 25 ×26, 26 ×22, 29 ×19, …
  (~32 distinct families, matching the SDK `MonstersFamilyGroup` / `m_byFamilyType` field).
- **NpcRank**: 0 ×971 (normal), **255 ×133 (bosses)** — e.g. Phoenix (SSID 5002) = family 9, rank 255.
- So every measured monster can be joined SSID→{name, family_type, npc_rank} from this catalog.

## The one gap: level + base stats are NOT in client data
`MonsterInfoDb` holds the visual/AI/family config (meshes, capsule, AISetting, FamilyType, NpcRank,
skill delays, title) but **no level, HP, attack or defence** — those are the server `NpcTable`
(server-only, confirmed: the decrypted game DB has only `RATE_INFO_MONSTER` drop rates, no MonsterInfo
stats). So for K245's per-level HP-formula comparison, the **level must come from the server NpcTable or
the modelling side**; the client/pcap give family (this catalog) + measured MaxHp (pcap).

## Feeds K355
This catalog is the template side of the K355 per-monster table: join the pcap's `NPC_C` SpawnSSid→here
for name/family/rank, pair with the measured MaxHp and the per-hit damage. (The pcap join itself is
pending the SpawnSSid-printing ro-pcap build — commit 6919589f1, being built in the queue.)

## Status
Family + rank + name: RESOLVED statically for all 1104 monsters (catalog CSV). Level/base-stats: not in
client data (server NpcTable). K355 pcap join (MaxHp + damage per SSID): pending the SpawnSSid ro-pcap.
