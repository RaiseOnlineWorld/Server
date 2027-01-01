# A10 — Fortune Teller wheel does NOT list/open box 385163000 (no exchange row)

**Build:** 2026-12-23. **Method:** offline decrypted DB-pak tables. No client.

## Question
Does the Fortune Teller wheel (17.0.x) list or open box **385163000**, which has no RATE_INFO_EXCHANGE row?

## Finding
The Fortune Teller wheel's catalog is the exchange tables:
- `RATE_INFO_EXCHANGE` (1695 rows) — schema `{id, ExchangeID, ItemID, Amount, Duration, ExpirationTime, ServerID}`: each row maps an **ExchangeID** (the box/source item) to a reward **ItemID**.
- `RATE_INFO_EXCHANGE_POOL` (936 rows) — `{id, PoolID, ItemID, Amount, ...}`: weighted reward pools.

Box **385163000** = `ITEMBASE` "Elite Chest" / `ITEMEXT_22` "Christmas present box", **Kind 95** (chest),
Ext 22, Countable, Duration 1, ReqLevelMax 100. It appears **0 times** in RATE_INFO_EXCHANGE, **0
times** in RATE_INFO_EXCHANGE_POOL (neither as `ExchangeID`/`PoolID` source nor as a reward `ItemID`),
and is not in `EVENTGIFT_MANAGER`.

## Answer
**No** — the Fortune Teller wheel does not list or open box 385163000. With no `RATE_INFO_EXCHANGE`
(or `_POOL`) row, the wheel has no exchange entry for it, so it cannot appear in the wheel nor be
opened through it. It is a standalone event chest (Kind 95, the Christmas present box) opened by its
own item-use handler / a different event flow, not the Fortune Teller exchange. If it is ever meant
to go through the wheel, the server must add a `RATE_INFO_EXCHANGE` row (ExchangeID 385163000 → reward
ItemIDs) or a `_POOL` entry.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
