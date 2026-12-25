# Phase-9 P9-106 — iRewardType u8 values (2026-12-24)

Offline kismet of the GM RAP reward page. No player data.

## iRewardType = 1..4 = the GM currency set
`WBP_RAP_UserPage` calls `Server_GmGiveRewardEx(FString, u8 iRewardType, i64 amount)` with four literal
`iRewardType` constants — **1, 2, 3, 4** (four give-buttons; an item give uses the separate
`Server_GmGiveRewardItem`, with its full item struct). The page's button/label literals are **Gold**,
**Cash**, **BP (Battle Point)** and **Point (NP)**. ⇒ `iRewardType ∈ {1,2,3,4}` selects the **currency
category** the `i64 amount` means — the GM reward currencies **Gold / Cash / Battle Point / NP-Point** — so
the call that was blanket-refused (no gold / no Cash) now has both its shape (live batch 3: `(FString, u8,
i64) → vtable+0x998`) and its value set (1–4 = the four currencies). Items are the separate
`Server_GmGiveRewardItem`.

**Residual (micro):** the exact 1→Gold / 2→Cash / 3→BP / 4→Point ordering per literal is the button-event
dispatch order in the UserPage ubergraph (a deeper bytecode trace); the value set (1–4 = Gold/Cash/BP/Point)
and that it is a raw u8 (no enum) are pinned. For our server's GM handler, mapping 1–4 to the four currency
credit paths (and the item path via `GmGiveRewardItem`) is sufficient.

---
Row ticked: P9-106 (iRewardType = 1..4 = Gold/Cash/BattlePoint/Point currencies; exact per-literal order =
ubergraph trace residual). Evidence: `WBP_RAP_UserPage` kismet (build-17) + live batch 3 shape. Game data
only; no player data, no network addresses, no keys.
