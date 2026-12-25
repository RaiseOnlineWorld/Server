# `content.gathering_point_seen` — random gathering points the recordings showed in use

Mapping: [`../mapping/gathering_point_seen.toml`](../mapping/gathering_point_seen.toml). Points: [`map_gathering_point`](map_gathering_point.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 5 (K285) |
| Table status | observed |
| Approval | approved 2026-12-23 (K288; `_approvals.md`); migration content 0182 |
| Extractor | none: written by the generated migrations of `tools/gathering-stats` |
| Rows | 173 (the recordings of 2026-12-22, Dorion and the renewed Protean) |

The official server moves a gathering node to a random point of the node's own spawn type at every spawn ([`map_gathering_node`](map_gathering_node.md), `docs/phase-5/re-gathering.md` section 3). The recordings of client 17.0.0 confirm it for every appearance seen: all 432 lie within the 10 m sphere of a point of their own type. This table names the points that were seen in use, how often and on which days. The server does not read it; it is the evidence of the points.

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official recordings | the zone UDP sessions (node opens with their spawn place) | which point a node stood at | observed |
| Client levels | `content.map_gathering_point`, the level's `ObjetRandomPoint_C` actors | the points, their spawn type | verified |

## 2. Columns

| Column | Type | Null | Meaning |
|---|---|---|---|
| `level_path` | text | no | the level of the point (`map_gathering_point.level_path`) |
| `actor_name` | text | no | the point's actor |
| `times_seen` | integer | no | node appearances of the point's spawn type within its sphere |
| `first_seen_on`, `last_seen_on` | date | no | the first and last day of the recordings that showed it |
| `client_build` | text | no | the client build of those recordings |
| `row_basis` | text | no | which recordings |

## 3. Constraints

Primary key (`level_path`, `actor_name`); `times_seen` at least 1; `first_seen_on` not after `last_seen_on`; `row_basis` not empty. No foreign key to `map_gathering_point`, which every import rewrites (K109): the generator refuses a point the snapshot does not have.

## 4. How it is filled

`tools/gathering-stats/generate.py` reads the tracked summary of the recordings (`data/official-values/gathering/recorded-nodes.json`), matches every node appearance to the nearest point of its spawn type within the point's sphere (1000 cm, `tools/ro-import` `POINT_SPHERE_RADIUS`) and writes `data/official-values/gathering/points-seen.csv` and a generated migration with the difference. `--check` says whether they are in step.
