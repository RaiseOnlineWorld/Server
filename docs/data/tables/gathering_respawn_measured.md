# `content.gathering_respawn_measured` — the respawn of a node class, as the recordings measured it

Mapping: [`../mapping/gathering_respawn_measured.toml`](../mapping/gathering_respawn_measured.toml). Nodes: [`map_gathering_node`](map_gathering_node.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 5 (K285) |
| Table status | guessed (no sample yet; the rows are lower bounds) |
| Approval | approved 2026-12-23 (K288; `_approvals.md`); migration content 0182 |
| Extractor | none: written by the generated migrations of `tools/gathering-stats` |
| Rows | 4 (lower bounds of the recordings of 2026-12-22: 10.8 to 365 s) |

A node that is gathered empty breaks (`ObjeStatus` 2 `WaitCrack`), hides (1 `WaitSpawn`) and comes back after its respawn at another point (0 `WaitPosses`). A sample is the time from the breaking to the next appearance of the same node. **The server takes `median_seconds` where a sample exists, else the level's `SpawnTime`** (`map_gathering_node.spawn_time`; `ro-content` `read_nodes`).

The recordings of 2026-12-22 hold no sample: no broken node was seen coming back, because the character walked away first. What they give is a lower bound: the longest time a broken node was still seen away. It is kept as `lower_bound_seconds`, `guessed`, and the server does not use it.

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official recordings | the node property tapes (`ObjeStatus`, `TurnItemCurrentCount`; handles of `catalog/builds/2026-12-17`) | breaking, hiding and coming back, with their times | observed |

## 2. Columns

| Column | Type | Null | Meaning |
|---|---|---|---|
| `node_class` | text | no | the node class (`map_gathering_node.node_class`) |
| `samples` | integer | no | breakings followed by the node's next appearance |
| `minimum_seconds`, `median_seconds`, `maximum_seconds` | real | yes | of the samples; all three NULL exactly when there is none |
| `lower_bound_seconds` | real | yes | the longest time a broken node was seen still away |
| `measured_on` | date | yes | the last day of the recordings |
| `value_status` | text | no | `observed` with samples, `guessed` without |
| `value_basis` | text | no | how many breakings and recordings |

## 3. Constraints

Primary key `node_class`; `samples` not negative; minimum, median and maximum NULL exactly when `samples` is 0, otherwise ordered and above 0; a row has a sample or a lower bound; `value_status` `observed` or `guessed`; `value_basis` not empty.

## 4. How it is filled

As [`gathering_point_seen`](gathering_point_seen.md) section 4: `data/official-values/gathering/respawn.csv` and a generated migration.
