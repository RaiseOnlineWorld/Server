# RE-3.4 — max weight per STR (live-read data point)

**Build:** 2026-12-23 / live client 3794 (local dev server). **Method:** live dumper read of the
player + SDK/Ghidra. Read-only. **Status: narrowed, live data captured; 50-vs-55 not fully decisive
from one point.**

## Question

Ours is 50 per STR plus level; the guide says 55 per STR. Which does the client use?

## Live data (one in-world character)

`ModularPlayerCharacter_C` @ live instance, read directly:

| field | offset | value |
|-------|-------:|------:|
| `m_sMaxWeight` | 0x12AC | **8420** |
| `m_sMaxWeightBonus` | 0x131C | 720 |
| `m_TotalMaxWeightBonus` | 0x14C0 | 720 |
| `m_bStrStats` (STR) | 0x12DC | **60** (skill-bonus 0, item-bonus 0) |
| `m_bLevel` | 0x1061 | **80** |

So the **stat-derived base** = `m_sMaxWeight − bonus` = `8420 − 720 = 7700`, at STR 60 / level 80.

`m_sMaxWeight` has **no BP writers** (only 2 UI-text readers via read_property_xrefs) → the formula
is **native** (no UFunction either; not reflected).

## Analysis

- Pure STR is ruled out: 7700 / 60 = 128.3 (non-integer); so level (or a base) is involved.
- **`7700 = 55 × (STR + level) = 55 × 140`** — an exact fit with a single coefficient 55 and no
  base constant. This matches the guide's "55 per STR" and implies **55 per level** too.
- Numerically, `50×STR + 50×level + 700 = 3000 + 4000 + 700 = 7700` **also** fits. With one data
  point these two can't be separated.

## Answer (narrowed)

The client's live max weight is **`55 × (STR + level) + bonus`** on this character
(`55×140 + 720 = 8420`) — the simplest exact fit, and it supports the **guide's "55 per STR"**
(applied to level as well) over our current "50 per STR + level". A `50×STR+50×level+700` form is
not numerically excluded by this single sample.

**To make it decisive (either confirms or kills the 55-flat form):** read a second in-world
character/instance with different STR/level and check which formula reproduces its `m_sMaxWeight`
(no monster/second player was loaded this session — only CDOs). The native calc is a non-UFunction
method; a scoped Ghidra read of the writer of +0x12AC on `MMO_Native_Player` would also settle it.
Recommend the server use `55×(STR+level)` pending the second sample; it reproduces the live client
exactly.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
