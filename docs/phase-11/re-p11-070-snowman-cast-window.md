# P11-070 — Snowman cast window 10–90% HP (Snowball Explosion 29951060 / Charcoal Throw 29951061)

**Row (was P9-576):** The Snowman's Snowball Explosion (29951060) and Charcoal Throw
(29951061) cast only between 10 and 90 % of its health, while the official recording shows 4 of
62 casts outside (twice at 95 % with the first damage, twice at 5 %). Confirm the columns
(`HpPercent` / `MinHpPercent` of MonsterInfoDb); the official 4/62 outside-casts is server
behaviour → the outlier "needs recording", the window read "settled".

**Build:** 2026-12-23. **Method:** static — `data/database/monster-info.jsonl` (MonsterInfoDb),
prior RE (`re-monster-skills.md` K224 correction). Game data only.

## Static read of the Snowman row (id 62002)

Both skill ids appear in exactly one MonsterInfoDb row — **Snowman (62002)** — under
`agreeHpTurns[0].AgreeModeList`. The two casts:

| AgreeMode | ModeSkillId | Mode | Info | `HpPercent` | `MinHpPercent` | window |
|---|---|---|---|---|---|---|
| [0] Snowball Explosion | 29951060 | `CenterRegionSkill` | `HPTringer` | **0.9** | **0.1** | 10 %–90 % |
| [1] Charcoal Throw | 29951061 | `FlaySkill` | `HPTringer` | **0.9** | **0.1** | 10 %–90 % |

Both are HP-triggered (`Info = HPTringer`) with **`HpPercent = 0.9` (upper bound 90 %)** and
**`MinHpPercent = 0.1` (lower bound 10 %)** — so the cast is gated to the HP share **0.1 ≤ hp/
maxhp ≤ 0.9**, both ends included, with **no margin column** (no tolerance/hysteresis field on
the struct). `MaxTringerCount = 100` (effectively unlimited repeats); timing columns:
`HpTringerMinWaitSeconds 10 / MaxWaitSeconds 20 / WaitSeconds 30` (cast pace, P9-258). Trigger
anims `snowman_Attack2_Montage` (explosion) / `snowman_Attack1_Montage` (charcoal).

This confirms the reading: **`HpPercent`/`MinHpPercent` are the right columns**, read as an
inclusive 10–90 % window directly off MonsterInfoDb, matching what our content/AI build does
(`HealthWindow::holds`, `turns.rs`). There is no other client field that would widen or soften
the bound.

## The 4-of-62 outside-casts

The official recording's casts at **95 %** (twice, on the first damage) and **5 %** (twice) sit
**outside** the 10–90 % window the client data defines. Nothing in the client explains them —
no margin, no edge-trigger column, no "first hit" exception in the row. So those outliers are
**server runtime behaviour**: e.g. the server evaluating the HP share a tick late (the hit that
drops HP to 95 % firing the "entered window" check before the share is recomputed), an
"on-first-damage" server kick, or a low-HP desperation cast. That is the server's own logic,
not readable from the client data.

## Verdict

**settled (window read)** / **needs recording (the 4/62 outliers).** The cast window is
confirmed from MonsterInfoDb: Snowman (62002) casts 29951060 and 29951061 only while HP ∈
**[10 %, 90 %]** (`MinHpPercent 0.1`, `HpPercent 0.9`, both inclusive, no margin). The official
recording's 4-of-62 casts at 95 %/5 % are **server behaviour** (the server's own window
evaluation / first-hit edge), not in the client — **needs recording** to pin the server rule
that produces them.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
