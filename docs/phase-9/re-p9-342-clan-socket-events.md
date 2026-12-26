# A5 / P9-342 — clan Socket.IO events (official 2026-12-26) (2026-12-26)

From the clan Socket.IO plaintext jsonl (331 records, captured via the Node record-proxy up to ~02:35,
before the memory reaper stopped it). Keys/shapes only — argument VALUES, names, keys and tokens are
masked (not read). This settles what the clan socket carried this session (A5) and adds to P9-342.

## Events seen (direction, name, count, argument-key shape)
| dir | event | count | arg keys (values masked) |
|---|---|---|---|
| s2c | `lucky-message` | 199 | action, event, lucky_status, notify_type, notify_value, server |
| s2c | `message` | 61 | action, character, clan, event, message, params, results, self, server, sub_type, type |
| c2s | `clan-symbol` | 41 | action, clans |
| s2c | `shout-iteminfo` | 12 | base_zoneid, item_num, player_name, proc_idx, room_type, shout_type, target_name, zone_id, zone_name |
| c2s | `teleport-event` | 7 | action, self |
| c2s | `get-server` | 5 | (no args) |
| s2c | `notice-message` | 4 | event, message, position, type |
| c2s | `buffs` | 2 | (no args) |

## P9-342 (clan events the catalog lacks)
The specific rows P9-342 named (`get-clan {self:dungeon}`, `get-clans {type:ranking}`, `guild-boss`) were
**not sent this session** — the user did not open those clan features. But the capture adds **new c2s clan
events** the catalog should hold: **`clan-symbol` {action, clans}**, **`teleport-event` {action, self}**,
**`get-server` []**, **`buffs`** (both no-arg requests). s2c side: `message` is the clan message/chat bus
(sub_type/type/results/params/self/clan), `lucky-message` (the lucky-draw broadcast), `notice-message`,
and **`shout-iteminfo`** — the item-shout/announce broadcast carrying `item_num`, `shout_type`, `proc_idx`,
`room_type`, zone id/name (this is the channel the item/upgrade announce rides on, matching the earlier
finding that upgrade announces are Socket.IO not zone TCP).

## Settled vs open
- Settled: the clan socket on this build carries the 8 events above with those argument shapes; the
  item-announce channel is `shout-iteminfo` (s2c).
- Open: the catalog's named `get-clan`/`get-clans`/`guild-boss` were not exercised; the argument VALUES
  (masked here); and the actual upgrade-announce payload on `shout-iteminfo` (the user held the upgrade;
  the proxy died before any upgrade — needs a future socket session with RAM headroom). Chat socket (24
  records) decodes the same way; extract on the next pass.
