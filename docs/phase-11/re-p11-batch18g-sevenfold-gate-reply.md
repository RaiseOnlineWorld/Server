# BATCH18-G — Sevenfold gate get_info reply envelope/types + gate obje placement + proximity

**Build:** 2026-12-23. **Method:** BP kismet of `WBP_SevenFoldGate` + level-actors + filelist. No client.
Extends BATCH18-E (15cb255dc).

## Q1 — the get_info reply: event, envelope, field types/formats
- **Event / envelope:** the reply arrives on the **same `event-action`** Socket.IO event (the only socket
  event literal in the window is `event-action`; `sevenfold`/`get_info`/`travel_request` are the
  `event_name`/`action` values inside the envelope). The client's `event-action` handler receives it and
  routes by `event_name:"sevenfold"` — there is **no separate reply event name**. Payload fields read:
  `clanname, factioncolortag, factionname, firstinterval, secondinterval, thirdinterval`.
- **Types/format (all String; the window formats them via `Conv_StringToText` + `Text.Format`, with NO
  numeric `Conv_StringToInt/Float`):**
  - `firstinterval` / `secondinterval` / `thirdinterval` = **String, displayed verbatim** — the client
    does NOT parse them to seconds or a timestamp (no numeric conversion); it renders whatever text the
    server sends. So the server chooses the display form (a human time-range string is fine); it is not
    a seconds count or an epoch the client computes.
  - `factioncolortag` = **String colour TAG** used inside `Text.Format` (rich-text markup tag, e.g.
    "<Red>…"/a style key) — **not** a hex colour and **not** fed to a HexToColor node (none present).
  - `factionname` = **String display name** (shown directly; no code→name lookup in the BP).
  - `clanname` = String display name.

## Q2 — BP_SevenFoldGateObje placement + proximity
- The gate actor BP is **`BP_SevenFoldGate`** (`Content/MMO/Blueprints/GateActor/BP_SevenFoldGate`, the
  GateActor family — same as the other gates, BATCH18-D). `BP_SevenFoldGateObje` is **not placed in any
  shipped level-actors export with a transform**, so its exact level/actor/transform is **not available
  offline** — it needs a live read where the gate stands (the kingdom/entrance) or the umap.
  - Bonus: the **Sevenfold monument** `BP_SevenfoldMonument_C` IS placed in **`L_IsleOfConquest_Revize`**
    (the Death Valley map), carrying components `Sphere`, `Orta_Crystal_FX`, `Box`, and the capturable
    props **`SpawnSSid`** + **`SpawnNation`** (the per-nation capture monument). Its transform isn't in
    the export (loc=None).
- **Proximity: NO.** `SevenFoldTravelRequest` emits `event-action {event_name:"sevenfold",
  action:"travel_request"}` with **no distance / overlap / IsNear / InRange check** — the client does
  **not** require being near the gate obje to send it. (The travel window is opened by interacting with
  the gate, but the emit itself is not distance-gated; the branch present in the function is not a
  proximity test.) So the server must enforce any "must be at the gate" rule itself.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
