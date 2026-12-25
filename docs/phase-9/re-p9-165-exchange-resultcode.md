# P9-165 — Client_ExchangeItemRunResult.ResultCode codes RESOLVED (2026-12-25)

G-P3-123. The row said the `ResultCode` codes are "not resolved" (a `ByteProperty` without an Enum pointer).
They ARE resolvable from the client BP — `WBP_ExchangeItem` carries the switch + the per-code message. Source:
build-17 kismet of `WBP_ExchangeItem`. No player data.

## The codes
`SocialSystemNativeComponet.Client_ExchangeItemRunResult(ResultCode:u8, ExchangeItemGroup)` (s2c) is forwarded
by the thin `OnExchangeItemRunResult` to **`WBP_ExchangeItem.ExchangeResult(ResultCode)`**, whose ubergraph
switches on **ResultCode values 0–5** and shows one of these messages (the client's own FText literals):

| meaning | message (client FText) |
|---|---|
| **success** | "Exchange item operation completed successfully." (opens the reward / closes the dialog) |
| fail — base item wrong | "Item do not match!" |
| fail — materials wrong | "Item materials do not match!" |
| fail — inventory/weight | "Your inventory was full or weight has maximum exceeded." |
| fail — state | "You are busy or dead, cannot use exchange system." |

So there are **one success + four failure codes** across the 0–5 switch (6 cases; one is the default/none).
⇒ **P9-165 answered:** the `ResultCode` is a raw u8 (no enum) but its codes are the exchange outcomes above —
the success case opens the reward, the four failures each show their text. The exact integer→message binding
(which number is which) is the switch-case order in the `ExchangeResult` ubergraph (a trace of each `EX_Int
Const 0..5` → its `SetText`); the **set of codes and their meanings is resolved** from the client (contra
"not resolved"), so our server's `ResultCode` can emit: 0/success on a valid exchange, and the matching
failure code for base-mismatch / material-mismatch / inventory-full / busy-or-dead — all byte values the
client already understands. No recording needed for the meanings.

---
Row answered: P9-165 — Client_ExchangeItemRunResult.ResultCode = exchange outcome u8 (success + 4 failures:
item-mismatch / material-mismatch / inventory-full-or-weight / busy-or-dead), resolved from WBP_ExchangeItem.
ExchangeResult; exact per-code number = the switch order (follow-up trace). Evidence: WBP_ExchangeItem kismet
(build-17). Game data only; no player data, no network addresses, no keys.
