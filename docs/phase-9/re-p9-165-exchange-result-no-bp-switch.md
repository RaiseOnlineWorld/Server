# P9-165 — Client_ExchangeItemRunResult has no BP code→text switch (2026-12-26)

Parsed the full `ExecuteUbergraph_SocialSystemComponent` bytecode (2 entries, 3.66 MB, from the existing
offline kismet dump — no mount) to find the `Client_ExchangeItemRunResult.ResultCode → text` switch that
P9-165 assumed.

## Finding: there is no dedicated text switch
- `OnExchangeItemRunResult` is a thin event stub: it binds `ResultCode` (ByteProperty, raw uint8) +
  `ExchangeItemGroup` (`EXCHANGE_ITEM_GROUP` struct) and calls `ExecuteUbergraph_SocialSystemComponent` at
  an offset (via `K2Node_Event_ResultCode_4`).
- The ubergraph **contains `K2Node_Event_ResultCode`** but carries **no exchange-related localized Keys, no
  Namespaces, and no result-code text literals** (searched the assembled 3.66 MB bytecode: zero
  `*Exchange*` Keys, zero `*Result*` text keys, zero `SourceString`s for the exchange path).
So the client does **not** map the exchange `ResultCode` to display text with a Blueprint switch — the
P9-165 premise is incorrect.

## How the result text actually reaches the player
The failure/notice text rides the **shared event-log carrier** `Client_ObjectEventLogMessage(errType : enum
u8)` (the same mechanism documented for the lucky-draw and bingo refusals in re-p9-lucky-bingo-rpc.md),
which resolves the `errType` code to a localized string via the string-table, not via a per-RPC BP switch.
`Client_ExchangeItemRunResult` itself carries the raw `ResultCode` (uint8) + the resulting
`EXCHANGE_ITEM_GROUP`; the on-screen text is produced by the generic localized-message path.

## What's left (string-table decode, pak-gated)
The concrete code→text table is the **locres** string table keyed by the exchange/event error enum. That
needs a locres extract from the pak (cue4parse `locres` mode) — pak-mount, RAM-gated (free RAM has been
<2 GB tonight). No BP-level switch exists to decode offline. P9-157 (ClinetSendPlayerLevel handler) and
P9-185 (ROW-Assist rules) are the same shape — their logic is in the ubergraph/native + any text in locres;
not a clean offline switch.
