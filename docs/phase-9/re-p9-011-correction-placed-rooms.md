# P9-011 CORRECTION — Crystal Fortress / Inferno use PLACED-room gift overrides (2026-12-25)

**Corrects `abb389f9a`**, which read the **class defaults** (CDO) of `EventRoom_Bp_CFW/COM` and wrongly
concluded "gear-score does not bracket the reward." The CDO's identical `701100xxx` runes are only the
**solo-dungeon fallback** (Abandoners Cave / Lava / Swamp, which set no list of their own). The **placed**
Crystal Fortress and Inferno rooms **override** those arrays per-instance, and they **do** differ by gear
score. Source: `data/builds/2026-12-17/data/levels/level-actors.jsonl` (the placed actors). No player data.

## Q1 — does GetGift read the placed instance arrays, picked by gear score?  ✅ YES
The placed room actors carry the gift arrays as **instance overrides** — the export's `origins` map marks
`GiftsData`, `WinGift_Group1/2/3`, `BeraberGift_Group1/2/3`, `LostGift_Group*`, `MatchCompleteGiftsArray` as
**`['instance']`** (a placed override of the CDO). So the gift-selection reads the **placed** values (standard
UE override), not the class default. The gear bracket is a real per-gear-score choice:

**Crystal Fortress — `EventRoom_Bp_CFW_C` (placed in L_CrystalFortress.umap), by gear Group:**
| Group | Win | Loss | Draw (Beraber) |
|---|---|---|---|
| Group1 (low) | 385051000 Wooden Chest | — | 800051000 Exp-Increase Scroll |
| Group2 (mid) | 385055000 Elite Chest | — | (per group) |
| Group3 (high) | 385053000 Gold Chest | — | (per group) |
(all plus 900001000 EXP + 900004000 Action Point; Loss = EXP + Action Point only.)

**Inferno — `EventRoom_Bp_COM_C` (placed in L_InfernoTemple.umap), `GiftsData.GearScoreBasedGift` with
explicit gear ranges:**
| Gear score (inclusive) | Win | Loss / Draw |
|---|---|---|
| 5000–6000 | 385063000 Red Crystal ×1 | 385061000 Green Crystal ×1 |
| 6001–7000 | 385064000 Onyx ×1 | 385061000 Green Crystal ×1 |
| 7001+ | 385064000 Onyx ×2 | 385061000 Green Crystal ×2 |
Each `GearScoreBasedGift[i]` is `{ GearScore: {LowerBound Inclusive, UpperBound Inclusive}, WinGift[],
LossGift[], BeraberGift[] }`, so the entry is selected by the range that contains the player's gear score.
⇒ **gear score DOES bracket the reward** in the placed CFW and Inferno rooms (contra abb389f9a).

## Q2 — Inferno gear-score gift: on top of the difficulty gift, or instead?  ◑ data + guide → ON TOP (native confirms)
Inferno's `GiftsData` holds **both** sibling arrays: **`LevelBasedGift`** (3 entries = difficulty normal/hard/
hell: Win 385062000/385063000/385064000, Loss 385061000, Beraber 385061000/385062000/385063000) **and**
`GearScoreBasedGift` (the gear table above). Two separate named lists on the same struct, plus the guide's
wording ("extra"), indicate the **gear-score gift is granted ON TOP of** the difficulty gift, not instead of
it (a "instead" design would carry one list). ⇒ data-supported: additive. **Definitive confirmation** = the
native selector `MMOEventRoom::GiftVerCpp` (phase-7: native), which reads `GiftsData` — pending the Ghidra
pass (image analyzing). There is also `MatchCompleteGiftsArray` (385054000/385058000/385064000/385162000/
389020000) given to every participant regardless.

## Q3 — when is the gear score read: at entry or at end?  ◑ native (K252(4)) — naming → snapshot at entry
The gear score is `SavedPlayer.SavedGearScore`, which **has no reflected property** (it is read/stored
natively in `MMOEventRoom`). The name **"Saved"** indicates a **snapshot** kept for the reward, which points
to a read **at entry/join** (so gear swapped mid-match does not move the bracket) rather than at the end —
but this is an inference from naming/structure. ⇒ **fully-researched answer (K252(4)) requires the native
`MMOEventRoom` gear-read site** (where `SavedGearScore` is written vs where `GiftVerCpp`/the reward reads it);
that is a native residual pending the build-3794 Ghidra analysis (I will close it with the buff-apply-style
byte approach once analysis defines the MMOEventRoom functions).

---
Rows: P9-011 CORRECTED — placed CFW/Inferno rooms override the CDO; gear score DOES bracket the reward (CFW
Wooden/Elite/Gold Chest by Group; Inferno Red Crystal/Onyx/Onyx×2 by gear range, Green Crystal on loss/draw).
Q2 additive (data+guide; native GiftVerCpp confirms). Q3 at entry by inference (SavedGearScore snapshot); the
definitive entry-vs-end + additive are native MMOEventRoom, pending analysis. Evidence: level-actors.jsonl
placed overrides (2026-12-17) + the EventRoom_Bp_CFW/COM class chain. Game data (item ids) only; no player
data, no network addresses, no keys.
