# P11-057 — fishing rod / fishing exchange, from the official capture (2026-12-25, build 2026-12-23)

Decoded the fishing exchange in the official capture `official-20261225-180854` (zone-UDP = plain UE5
bit-stream, no cipher) with the project's bunch/RPC decoder. The possess exchange + its reply format are now
**confirmed from a live capture**; the actual fish-bite was **not** reached in this session, so that half
stays recording-gated.

**Method:** `extract_zone_udp_datagrams.js` over each zone-UDP flow of the capture, then
`decode_udp_rpcs_bidir.js`. Three zone flows carried fishing: Dorion (port 7000) and the DeathValley fishing
area (port 6000); the third zone (2000) had none. Server/client network addresses are deliberately omitted.

## What the capture shows (7 fishing attempts, all at the possess stage)
- **c2s `SocialSystemComponent_C.Server_PossesObject#135(PossesObject: object)`** — the client asks to
  possess a fishing area. `PossesObject` is the `MMOFishingArea` actor named by its full level path:
  `/Game/Maps/Dorion/L_Dorion/_Generated_...` (Dorion) and `/Game/Maps/DeathValley/L_IsleOfConquest...`
  (DeathValley). First use sends the full path; repeats send the resolved `netGuid` (e.g. 1819). Reliable,
  on the controller/social channel (ch 3). **Wire-name note:** the net-field-table index **#135** resolves to
  **`Server_PossesObject`** in build 2026-12-23 — this is the possess RPC the fishing client actually sends
  (the catalog's `Server_PossesFishSlot` is the *later* fish-slot request, which did not fire here — see
  below). Preceded by `MMOPlayerController_C.ServerCheckClientPossessionReliable#73`.
- **s2c `SocialSystemComponent_C.Client_PossesFishMessage#46(MessageFish)`** — the reply, inline (same ch 3,
  within a few frames of each request). `MessageFish` is an **FText** (not a plain FString): the payload
  begins `00 0f 00 00 00 "MM…"` — the `MMOFishingArea` namespace — confirming the 17.0.1 FText net format
  (namespace `MMOFishingArea`, key `PossesPlayer_Log<NN>`; see `re-1701-ftext-rpc-net-serialization.md`).
  **All 7 replies carried the identical FText payload**, i.e. the same canned log message every time — the
  attempts were uniformly refused/logged; no slot was granted.
- **s2c `ModularPlayerCharacter_C.SendClinetUpdateCollectionRacePlusFish#132`** carries
  `UpdateCounter { KillId, CatchCount, EscapeCount }` (the player's fishing *collection* counter, a lifetime
  stat — observed `CatchCount 41`; the `EscapeCount` value decoded as garbage, a struct-read artifact, not
  relied on). This is the collection tally, not a per-cast result.

## What is NOT in the capture (still recording-gated)
Because every possess returned the same log-FText and no slot was granted, the session never reached the
bite stage, so these are absent:
- **`Server_PossesFishSlot`** (the fish-slot request after a successful possess) — 0 occurrences.
- **`Client_WacthFish(FishState: MMOFishingState {0 bit,1 escaped,2 pulled}, FishWacth: MMOFishInfo)`** — 0
  occurrences in any zone flow. So the **fish shown at the bite** (`FishWacth` asset) and the `FishState`
  value sequence are still **unobserved on the wire**; their shapes remain the catalog's verified model.
- The rod's **equip slot** (slot 6 `WeaponRight`, blocks slot 8) and the **stance** are client/static matters,
  not in these RPCs (slot settled statically in the earlier C1 doc; the stance is a local montage).

## Verdict — **partly**
Settled from this capture: the fishing **possess request/reply** (`Server_PossesObject#135` →
`Client_PossesFishMessage#46`), its transport (reliable, ch 3, area named by level path), and that the reply
is a `MMOFishingArea` **FText** in build 2026-12-23 — and the wire-name correction (#135 = `Server_PossesObject`).
Still **needs a successful-fishing recording** for the bite half: `Server_PossesFishSlot` + `Client_WacthFish`
(FishState/FishWacth values) — this capture's attempts were all refused at the possess stage.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
