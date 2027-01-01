# P11-027 (was P9-264): the gathering tooltip reads GATHERING_TOOLS, never GATHERING_TOOLBONUS

**Question.** The gathering window shows 0 % tool bonus while the server applies a
real bonus (K401). Which table does the tooltip read — `GATHERING_TOOLS` or
`GATHERING_TOOLBONUS`?

**Answer: `GATHERING_TOOLS` (the base table). The client never reads
`GATHERING_TOOLBONUS`.** Proven by a whole-object reference scan on build 3794.

## The two native getters (class `MMOUtility`-side)

- `getGatheringToolData` (exec `0x1455CE450`) — reads **GATHERING_TOOLS**: hashes the
  tool id and copies the 13-field `GatheringTools` row out of the in-memory table
  (hash root `_DAT_14c0d4650`, stride 0x40). This is the base speed/xp row.
- `getGatheringToolBonusInfo` (exec `0x1455CE120`) — reads **GATHERING_TOOLBONUS**.
- `GetSpesificGatheringToolDescription` (exec `0x14558B510`) / `...ByNum` (`0x14558B6B0`)
  — the tooltip-text builders; both are **table-agnostic**: they format a description
  from a string + an int passed in by the caller (no table read inside).

## The decisive evidence: who calls each getter

A reference scan across all 264,960 objects (live dumper `read_find_refs`):

| Getter | Table | BP callers |
|---|---|---|
| `getGatheringToolData` | GATHERING_TOOLS | **`ExecuteUbergraph_KarakterMenuText`** (the item-tooltip text widget) |
| `getGatheringToolBonusInfo` | GATHERING_TOOLBONUS | **none** (only the native `Next`-sibling link from `getGatheringToolData`) |

So the gathering-tool tooltip in `KarakterMenuText` builds its speed/xp line from
`getGatheringToolData` → **GATHERING_TOOLS**, and nothing in the client ever calls
`getGatheringToolBonusInfo`.

## Why the window shows 0 %

`GATHERING_TOOLS` holds the **base** speed/xp for a tool; for an enhanced
(quality-2 / "+N") tool the base speed/xp bonus is 0/0, while the real enhancement
bonus lives in `GATHERING_TOOLBONUS` (5/5 … 20/20). Because the tooltip reads only
the base `GATHERING_TOOLS` row, an enhanced tool shows **0 %** even though the
server applies the `GATHERING_TOOLBONUS` value at gather time. This is a client
display gap, not a server rule: K401 (1) — the server bonus — stands unchanged, and
no server/catalog change is needed. (Fixing the display would mean the client
reading `GATHERING_TOOLBONUS`, which it does not do; out of our scope.)

Source: live ue5cedumper (`read_search_objects`, `read_find_refs`, `read_function_code`)
+ Ghidra decompile of the two getters and the two description builders; table
contents from the decrypted `GATHERING_TOOLS` / `GATHERING_TOOLBONUS` (data/database).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
