# P9-011 Q2/Q3 — GiftVerCpp is a client stub; the gift selection is server-side (live, 2026-12-25)

Follow-up to the P9-011 correction (b2ec4aa72). Decompiled the client's `GiftVerCpp` to settle whether the
gear-score gift is additive (Q2) and when the gear score is read (Q3). Answer: those are **server-side** — the
client's GiftVerCpp is a thin stub. Live reflection + Ghidra. No player data.

## The client's GiftVerCpp does no selection
`MMOEventRoom.GiftVerCpp` (live UFunction, native code `0x14558D110`) only **marshals its Blueprint
parameters** (reads the team number / score / strings via the BP-param readers `FUN_1416ce2e0/310`, builds a
few `TArray`/`FString` locals with `FUN_1412dd400`), then calls `FUN_14566fce0(…)` — which is a **cleanup/
destructor** (it just frees those `TArray`/`FString` args via `FUN_14551b950` / `FUN_1413559c0` and returns).
There is **no GiftsData read, no `GearScoreBasedGift`/`LevelBasedGift` indexing, and no gear-score comparison**
in the client's GiftVerCpp. ⇒ the client half is a stub; the reward is **selected on the server** (the server's
MMOEventRoom reads `GiftsData.LevelBasedGift[difficulty]` / `GearScoreBasedGift[bracket]`, picks by outcome ×
difficulty × the player's `SavedGearScore`, and sends the reward item). The client only receives the chosen
reward.

## Consequence for Q2 / Q3
- **Q2 (gear gift on top of the difficulty gift, or instead?)** — not decidable from the client; it is the
  **server's** gift-selection logic over `GiftsData`. The DATA (b2ec4aa72) shows both `LevelBasedGift` and
  `GearScoreBasedGift` exist as sibling arrays, which is consistent with additive ("extra"), but the
  **definitive additive-vs-instead is the server's GiftVerCpp selection**, which our server implements — it is
  not in the client exe.
- **Q3 (gear score read at entry or end?)** — `SavedGearScore` is read **server-side** when the server runs
  the gift selection; the client's GiftVerCpp never reads it. The entry-vs-end timing is a property of the
  **server's** selection (when it snapshots `SavedGearScore`), not the client. The "Saved" naming still
  suggests a snapshot (likely at entry), but the authority is the server.

⇒ **P9-011 Q2/Q3 are server-side** (the client's GiftVerCpp is a stub that does no gift selection). They are
settled by **our server's** gift implementation or an official capture, not by the client exe. The client data
(the per-room gift arrays + gear brackets, b2ec4aa72) is complete; the selection *logic* (additive, gear-read
timing) is server-held. This closes the "is it client-decidable" question: it is not.

---
Row: P9-011 Q2/Q3 — client `GiftVerCpp` (0x14558D110) is a BP-param marshaller + cleanup (FUN_14566fce0), no
GiftsData/gear read; the gift SELECTION (additive + gear-read timing) is server-side (our server's MMOEventRoom
/ a capture). Data already in b2ec4aa72. Evidence: live GiftVerCpp + Ghidra decompile. Game data
only; no player data, no network addresses, no keys.
