# Fortune Teller / item-exchange wheel (live, 2026-12-23)

The Dorion Fortune Teller "break the chest" lottery wheel (chest item 385152000). Live
read_class on trial-17 + the decrypted DB. **Root cause of the infinite spin + the fix are at
the top.**

## Why the wheel spins forever, and the fix  [verified]
The client sends `Server_ExchangeItemRun` and then **waits for `Client_ExchangeItemRunResult`
with no timeout**. Our server refused (bag full) and sent nothing back → the wheel never gets a
result → spins forever. **Fix: the server must ALWAYS send `Client_ExchangeItemRunResult`,
including on bag-full** (a failure ResultCode + an EXCHANGE_ITEM_GROUP). On any non-success
ResultCode the widget stops the wheel and shows the error.

## (3) c2s to start the wheel  [verified]
`Server_ExchangeItemRun(pTargetNpc: MMO_Native_Player*, RequiredItemID: int32, RequiredSlot:
uint8)` — RequiredItemID = the chest item (385152000), RequiredSlot = the bag slot of the chest.
The client does **not** check free bag slots itself (no bag-check in the params) — bag-full is
decided server-side and returned via ResultCode.

## (2) Client_ExchangeItemRunResult + the ResultCode→text map  [bytecode-decoded 2026-12-24]
`Client_ExchangeItemRunResult(ResultCode: uint8, ExchangeItemGroup: EXCHANGE_ITEM_GROUP)`.
`ResultCode` is a **plain byte with no enum attached**. Decompiled the `WBP_ExchangeItem`
Blueprint Kismet bytecode (fresh build-17 PAK via `cue4parse-export kismet`) — the handler is the
widget custom-event **`ExchangeResult(ResultCode, ExchangeInfo)`**, which jumps into
`ExecuteUbergraph_WBP_ExchangeItem` where a **`K2Node_SwitchInteger` on ResultCode** dispatches.
Each `JumpIfNot((RC != caseN))` jumps to the case body when `RC == caseN` (forward jump); the
bodies are byte-offset-ordered in the statement list, so each case value → its CodeOffset → its
EX_TextConst body is resolved exactly:

| ResultCode | →offset | UI text shown | meaning |
|---:|---|---|---|
| **0** | 5716 | "Exchange item operation completed successfully." | **SUCCESS** — reward shown |
| **1** | 5309 | "You are busy or dead, cannot use exchange system." | caster busy/dead |
| **2** | 4896 | "Your inventory was full or weight has maximum exceeded." | **bag / weight full** |
| **3, 4, 5** | 4510 | "Item materials do not match!" | wrong/insufficient materials |
| default (>5) | fall-through | (no text) | unknown — no-op |

So **success = ResultCode 0; bag/weight-full = ResultCode 2** (and busy/dead = 1, material
mismatch = 3/4/5). This matches the independent RE8-14 read in `docs/phase-8/re-combat-records.md`.
(An earlier draft of this table had the pairing shifted by one — the fix was realising the
`JumpIfNot(RC != N)` jumps *to* the case body, so the lowest target offset 4510 is the body that
appears first after the default fall-through, i.e. the 3/4/5 "materials" case, and the highest
target 5716 is the last body = success. Verified by the literal at each body, incl. the success
string at offset 5716.) The widget stops the wheel and shows the message on 1/2/3/4/5, and on 0
reveals the won `ExchangeItemGroup`. (A separate pre-check text "Item do not match!" is shown
client-side before the request, in `CanExchangeItem`.)

## (1) Reward list + shown rates  [verified]
Pool table: **`RATE_INFO_EXCHANGE`** (in the 87-table export:
`data/database/sqlite-tables-game/RATE_INFO_EXCHANGE.jsonl`), keyed by `ExchangeID` = the chest
item id. For 385152000 there are **28 rows**, each a `(ItemID, Amount)` outcome; the rate is
**weight-by-row** (each row = one equal-weight outcome, per-item rate = rowcount / 28):
| ItemID | rows | ~rate |
|---|---:|---:|
| 810410800 (gold/coin) | 10 | 35.7% |
| 810410700 (gold/coin) | 10 | 35.7% |
| 800017000 | 3 | 10.7% |
| 800016000 | 3 | 10.7% |
| 800450300 (mount) | 1 | 3.6% |
| 508149320 (pet) | 1 | 3.6% |
(810410700/800 appear at several Amount values 200/225/250/300/325 — each a distinct row.)
`RATE_INFO_EXCHANGE` has **no Droprate column**, but the client struct **`EXCHANGE_ITEM_GROUP`
has `Droprate: int32` (@+56)** — the server fills it (compute from the row weight, e.g.
per-10000 = round(10000 * count / total), or send the raw weight). EXCHANGE_ITEM_GROUP fields:
ID, RequiredID, GroupDescription, ZoneID, Nation, LevelMin, LevelMax, ItemId, ItemDuration,
ItemCount, RuinType, ItemFlag, ItemExpiration, **Droprate**, Status. So: use RATE_INFO_EXCHANGE
rows as the weighted pool and fill EXCHANGE_ITEM_GROUP.Droprate from the weight — that replaces
the guessed rates in exchange_reward.md.

Evidence: live read_class (Server_ExchangeItemRun, Client_ExchangeItemRunResult,
EXCHANGE_ITEM_GROUP on trial-17 pid 13552) + decrypted DB RATE_INFO_EXCHANGE. Item ids/rates
are game data; no network addresses / player data / keys.
