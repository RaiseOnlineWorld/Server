# Phase-9 — the last 4 rows: offline routes exhausted, need a live read or the dev17 exe (2026-12-24)

These four were worked through every offline route available with the game closed and only the 2026-11-24
Ghidra image. Each is recorded with the exact route that settles it (a short live read, or the dev17 build
exe loaded in Ghidra). No player data.

## P9-019 (GM rounding) + P9-106 (iRewardType category map) — need the GM-panel WBP
Routes tried: filelist name search (`GameMaster`/`GmPanel`/`Admin`/`GM*`), widget-folder search
(`Developer`/`Debug`/`Test`/`Operator`/`Panel`), and a content grep of `zendecoded/` for `GmGiveRewardEx` /
`iRewardType`. None located the GM panel: it is not named with GM/GameMaster/Admin, not under an obvious
folder, and the reward-RPC name is not a plaintext string in the (stale, pre-17) decoded assets. The GM
reward RPCs themselves are decoded (`Server_GmGiveRewardEx(FString, u8 iRewardType, i64)` → vtable+0x998,
live batch 3; `Server_GmGiveRewardItem` sibling), but the **panel widget that fills `iRewardType` and the
form pages (rounding)** is the missing piece.
**Settle:** open the GM panel in-world (GM char, Alt+J) and `read_find_live_instance` its widget class to get
the WBP package name, then kismet it — or a fresh (build-17) decoded-pak content grep for the
`GmGiveRewardEx` referrer. Both need the running client or a re-decode of the current pak.

## P9-083 (type-4 buff-apply writers of +0x14D4 / +0x14D8 / +0x14E4)
The damage path only *reads* these pawn offsets (the +0x14D4 refusal flags, +0x14D8 absorb counter); the
**writers** are the type-4 buff-apply / damage-taken body, which is not identified. A whole-program
instruction xref for `[reg+0x14dc]`/`+0x14d4` **times out** in Ghidra (420k functions), and a function-scoped
xref needs the buff-apply function's address first — which I could not derive offline (the receive/apply body
is not the attacker-side `GetMagicDamage`/`GetACDamage` I have).
**Settle:** identify the type-4 buff-apply / damage-taken function (a live trace of taking a buffed hit, i.e.
`read_function_code` on the buff-apply RPC while in-world, or the dev17 exe with full analysis), then a
**function-scoped** write-xref on +0x14D4/+0x14D8/+0x14E4 inside it.

## P9-084 (reset item 810410600 usable-flag test)
The reset is UI-button → BP `ResetStatPointsCallback` (live batch earlier); the native **item-use usable-flag
test** is the server item-use handler (`ServerUseItem`-class). Its address was not harvested before the game
closed, and the 2026-11-24 image's equivalent is not name-resolvable (stripped).
**Settle:** `read_function_code` on the item-use/ServerUseItem UFunction while in-world (then decompile the
usable-flag check for item 810410600), or the dev17 exe.

## 0x27/0x31 party-frame receiver registry (batch-17 follow-up)
The native send is fully decoded (`FUN_1456dbf20` writes `[0x27][0x31][i32 target_id]` verbatim, batch 17);
the **receiver-side registry** (does the party frame resolve the echoed i32 via AIRep or PlayerRep) is in the
s2c 0x31 receive handler. The dev17 catalog address for it (`0x1456432C0`) does **not** map to the 2026-11-24
image (unrelated function there), and the game is closed.
**Settle:** decompile the s2c 0x31 receiver in a dev17-matched image, or a live read; the reasoning stands
(the i32 is the selected pawn's IRep-low32, resolved through the actor registry — AIRep for a monster target,
the common party-boss case).

## Summary
All four need **the running client (a short live read) or the dev17 build exe in Ghidra** — the offline
routes (name/folder/content search; 11-24 Ghidra; whole-program xref) were tried and are exhausted. They are
not blocked for lack of a method; they are blocked because the game was closed (user's choice to free RAM)
and the only Ghidra image is the older 2026-11-24 build. Reopening for a ~2-minute harvest of these four
UFunction addresses + the GM-panel widget class would clear all of them.

---
Rows: P9-019, P9-106, P9-083, P9-084, 0x31-receiver — each with the exact live/dev17 settle. Evidence: the
offline attempts above + the already-decoded halves (GmGiveRewardEx shape, native 0x31 send, damage bodies).
No player data, no network addresses, no keys.
