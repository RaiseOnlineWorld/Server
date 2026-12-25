# Phase-9 controller queue — batch 8 (2026-12-24)

From the catalog (build-3794 RE; the Ghidra image loaded is build-3794, its filename "2026-11-24" is stale) +
live reflection + DB. No player data.

## P9-068 — actor_self_setup_complete (0x03/0x0A): does the client expect an answer?  ✅ SOLVED
- **c2s `actor_self_setup_complete` = opcode 0x03 / sub 0x0A**, fields `selector:u8` (actor-registry table,
  0 = zone) + `actor_id:u64` (own actor id). Sent as the **last step of local pawn setup** (call site
  `0x1457C5E40`, after the player controller exists) with the player's own actor id. Handler-side the client
  only logs/checks the id.
- **Does it expect an answer?** No hard requirement — the real client **played without one** (G-P1-31). But in
  every official capture the server's **next** record is **s2c `0x13/0x02 char_state_attr_delta`** (verified in
  6/6 logins of the official session 2026-12-12, e.g. frame 1083→1085). ⇒ the client announces setup-complete
  and continues regardless; our server should answer with `0x13/0x02 char_state_attr_delta` next to match the
  official cadence (not strictly required for the client to proceed).

## P9-066 — bReplicateMovement and the boss multicasts  ✅ SOLVED (handle) / multicast list
- **`bReplicateMovement` = net handle 1** on every replicated actor class (udp/classes.toml, 10+ classes) —
  i.e. movement replication is **on** (handle 1 is the first/standard replicated bool). So bosses and players
  **do** replicate movement over the normal net-movement path.
- The **boss/player action multicasts** are the `MMOServerObjectMng` `Send*MultiCast` family (live-confirmed on
  the native class): `SendPlayerAttackMultiCast`, `SendPlayerBowAttackMultiCast`, `SendPlayerMagicArrowMulti
  Cast`, `SendPlayerChangeIdleMultiCast`, `SendPlayerOwnerMagicFx`, `SenTranformMultiCast` /
  `SenTranformMultiCastPar`, `SendAiPlayMontage`, `SendSocketRemoveSkillLock`. These are the server→all
  multicasts that drive boss/player attack/montage/transform visuals on top of the replicated movement. ⇒
  P9-066: movement = replicated (bReplicateMovement handle 1); boss actions = the MMOServerObjectMng
  Send*MultiCast set (attack/bow/magic/idle/transform/montage).

## P9-078 / P9-087 — FishAreaSplineBox / special skill area bounds  ⚠ MECHANISM SOLVED, exact extent = umap read
- The **fishing area** is an **`MMOFishingArea`** level actor — the client names it **by its level path**
  (social_system_component_c.toml: "the fishing area, an MMOFishingArea of the level the client names by its
  path"; range = `content.map_fishing_area`). Its water volume is the **FishAreaSplineBox** component.
- The **special skill area** is `ESpecialAreaType::SkillArea = 4` (enums/rise/npc_world.toml), with
  `SpecialAreaInfo::SpecialSkillCooldown = 5`.
- **Exact box extents** are **placed-actor properties inside the cooked level `.umap`** (the SplineBox's
  `BoxExtent`/spline points for each fishing map; the SkillArea's bounds per map) — not a single global
  constant. ⇒ **Settle (offline, no capture):** CUE4Parse-`export` the `MMOFishingArea` / special-area actors
  from each relevant `L_*.umap` (same method that resolved P9-011's CFW/COM gift ids) and read the SplineBox
  `BoxExtent`. This is the identical pattern to **P9-053** (mount-race finish-box extent = MountRace level
  actor export) — both are per-map placed-actor box extents, offline-extractable from the umaps.

## Deep-protocol rows — exact settle (need an official capture or function-start Ghidra, not closeable from the catalog alone)
- **P9-026** (4 extra login bytes + end bytes of s2c 0x03/0x06): the 0x03 self-full/compact readers are at
  `0x1456410F0` / `0x1457ACC00` / `0x1457AD8C0` and decode byte-exactly in capture, but the specific **trailer
  bytes** after the documented fields need either the raw frame tail decoded at those readers (Ghidra, once
  the containing functions are defined — the catalog addresses are mid-function code locations, not starts) or
  a fresh login capture. Settle: define the reader functions in the build-3794 image (scan back to each
  prologue) and decode the tail, OR a login pcap.
- **P9-062/063/064** (login answers/connections; ClientID after a restarted handshake; largest clan/auction
  events + handshake→NMT_Login time): these are **timing/sequence facts that only a login+handshake capture
  settles** (the official or our-server login pcap). Not derivable from static catalog fields. Settle: a login
  capture on our server (the controller can run one).
- **P9-065** (nav filters, line-of-sight, jump links): navmesh/AI config — not in the TCP/RPC catalog; lives
  in the `RecastNavMesh` + `NavLinkProxy` placed actors and the AI nav-filter classes. Settle: export the nav
  config from the level/AI assets (offline) or read live `UNavigationSystemV1` — a distinct sub-task.

## Native byte-proof residuals (Ghidra, build-3794 image loaded)
- **0x31 dual-registry byte proof** + **type-4 buff-apply exact address**: the catalog/live addresses are
  **mid-function code locations**; Ghidra's fresh analysis has **no functions defined** there yet (confirmed:
  `get_function_by_address` returns none at 0x14564EFD0/0x1456410F0/0x1456432C0; the bytes are coherent code
  but not prologues). Settle: scan back from each address to its function prologue, `create_function`, then
  decompile — a focused Ghidra pass now that the correct image is open. Semantics are already answered (0x31 =
  AIRep registry resolve, reasoned from 0x07; type-4 buff-apply from phase-3 formulas); these are byte-level
  confirmations.

---
Rows: P9-068 SOLVED (0x03/0x0A, no required answer, server follows with 0x13/0x02). P9-066 SOLVED
(bReplicateMovement handle 1; MMOServerObjectMng Send*MultiCast set). P9-078/087 mechanism solved
(MMOFishingArea SplineBox + SkillArea type 4), exact extent = umap export (like P9-053). P9-026/062/063/064/065
+ native byte-proofs settled with the exact step. Evidence: catalog (build-3794) + live MMOServerObjectMng +
SDK/enums. Game data only; no player data, no network addresses, no keys.
