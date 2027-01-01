# P11-034 (follow-up) — ClanBanka enum values from Ghidra (fills the two gaps)

Completes `re-p11-034-clan-bank-shapes.md`, whose only gap was the two server-side ClanBanka UEnums
(`EClanBankaPortalOp`, `EClanBankaEventType`) not in the catalog/SDK. Recovered from the image by the
UE enumerator-array method (name strings + `{const char* name; int64 value}` arrays).

**Method:** Ghidra on the unpacked build-17 image (2026-12-23). Name strings + enumerator arrays:
`EClanBankaEventType` strings 0x149fc5938‥, array **0x149fc5240**; `EClanBankaPortalOp` strings
0x149fd17b8‥, array **0x149fd1420** (also confirmed PortalResult / CloseReason / LogOpType names in the
same sweep — the catalog's 0‥18 / 0‥6 / 101‥110 for those already match).

## `EClanBankaPortalOp` (portal operation kind; server↔portal, not on the client wire)
| value | name | | value | name |
|------:|------|-|------:|------|
| 0 | Open | | 5 | TakeGold |
| 1 | PutItem | | 6 | RollbackItem |
| 2 | TakeItem | | 7 | RollbackGold |
| 3 | MoveItem | | 8 | Close |
| 4 | PutGold | | | |

## `EClanBankaEventType` (log/event kind; server-side)
| value | name |
|------:|------|
| 0 | PutItem |
| 1 | TakeItem |
| 2 | PutGold |
| 3 | TakeGold |

Both are **server-internal** classifications (the client wire uses `EBankaServer` for requests and
`EClanBankaPortalResult` / `EClanBankaCloseReason` for replies — already in Worker A's doc). These two
complete the server-impl picture; they do not change the client-facing shapes.

## Verdict — P11-034 now **settled** (enum gap closed)
With these, every ClanBanka enum has its value map; the row needs no recording (session length rides
`SessionRemainingSeconds` / the `SessionExpired` close push, already settled).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
