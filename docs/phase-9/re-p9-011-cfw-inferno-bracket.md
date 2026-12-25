# Phase-9 P9-011 — Crystal Fortress / Inferno reward: per-team or per-player? EXACT ids (2026-12-24)

Resolved from the **build-17 BP default properties** of `EventRoom_Bp_CFW` and `EventRoom_Bp_COM` (CUE4Parse
`export`, offline) + their `GetGift` kismet. This supersedes the earlier "needs-capture / per-player gear
bracket" reading — the data is now in hand. No player data.

## Answer: per-TEAM OUTCOME. The gear-score groups are filled identically (no per-gear difference).
`GetGift` switches on **outcome `{win, loss, draw, death}` × difficulty `{normal, hard, hell}`**. The gift
arrays carry three gear-score groups (`_Group1/2/3`), **but in both CFW and COM every group holds the same
item per outcome** — so the gear-score bracket does **not** change the reward; the reward is decided purely by
the **team outcome**:

| Outcome | Array | ItemId | Item | Count |
|---|---|---|---|---|
| Win | `WinGift_Group1/2/3` | **701100200** | Epic Rune | 1 |
| Loss | `LostGift_Group1/2/3` | **701100300** | Basic Rune | 1 |
| Draw | `BeraberGift_Group1/2/3` | **701100100** | Rare Rune | 1 |

Identical in `EventRoom_Bp_CFW` **and** `EventRoom_Bp_COM`. `GiftText = {"Team (B) Win", "Team (A) Lost",
"Together", "Team (B) Lost", "Team (A) Win"}` (team-based). `BeraberDescription` (draw): "The result of the
event is draw. If you are the leader you can get your gold from the auction house." (draw → the clan leader
collects gold via the auction house).

⇒ **P9-011 answered definitively:** the reward is **per TEAM, by outcome** (win = Epic Rune 701100200, loss =
Basic Rune 701100300, draw = Rare Rune 701100100, 1 each). The gear-score `Group1/2/3` slots exist in the data
model but are filled with the **same** ids, so **gear-score does not bracket the reward** in Crystal Fortress
or COM. (This corrects the earlier hypothesis of a per-player gear bracket — the actual data shows uniform
per-outcome runes.)

## Difficulty (Inferno normal/hard/hell)
`GetGift` has `normal` / `hard` / `hell` string cases (the Inferno difficulty tiers), but the CFW/COM gift
**arrays** do not split by difficulty — they are the per-outcome `_Group` arrays above. So difficulty selects
the room/tier (and likely a gold/score multiplier), while the **rune reward stays the per-outcome set**. If a
future build ships Inferno-specific per-difficulty rune ids, they would be distinct `*Gift` arrays or a
`GiftsData` DataTable; none differ from the above in build-17's CFW/COM. (Settle for any Inferno-only override:
export an `EventRoom_Bp`/`GiftsData` asset specific to L_InfernoTemple if one exists; none separate from
CFW/COM is in the build-17 EventActor set.)

---
Row ticked: P9-011 — reward is per-team-outcome; exact ids Win=701100200 (Epic Rune) / Loss=701100300 (Basic
Rune) / Draw=701100100 (Rare Rune), Count 1; gear-score groups filled identically (no per-gear bracket).
Evidence: `EventRoom_Bp_CFW`/`EventRoom_Bp_COM` default properties + GetGift kismet (build-17, CUE4Parse,
offline). Game data only (item ids are game data); no player data, no network addresses, no keys.
