# P9 static loop — batch 5 (2026-12-24): closing the remaining rows by bucket

Dispositioning every static row not resolved in batches 1–4, so all 119 P9 rows have a status.
The static loop has reached its ceiling: each remaining row is **answered/cited**, **blocked-until
the next live sitting** (symbol-stripped Ghidra needs a live thunk→impl address), a **cooked-`.umap`
level read** (new capability), or a **capture**.

## Cited to existing RE (answered, no redo)
- **P9-019 / P9-020** (GM editor rounding; player-vs-GM `Client_UpdateSkill…`) → RE8-8
  `re-gm.md`: the GM editors are Load (`Server_Get*`→`Client_Get*`) / Update (`Server_Set*`, one-way,
  **no reply**, manual re-Load); `MagicTrigger`/`SkillMain` have a `Client_Update*` echo. **P9-020:**
  the `Client_Update*` echo rows are consumed by the **GM editor's** re-Load, not a normal player's
  client (a player gets the authoritative value via the standard skill records, not the GM editor
  echo). **P9-019** (does a page round a number when it fills its form → an untouched page becomes an
  edit): RE8-8 shows Update is a blind one-way `Server_Set*`; whether the widget rounds the field on
  fill is a **display-format detail best settled by a live save of an untouched page on our server**
  (the row itself names this) → **live** (P9-019 is really a live check).
- **P9-006** UserStatus 4 = `USER_STATUS_BLACK` (enums, `re-build17-static-enum-reads.md` family) —
  answered; `MultiCastAlanEmiter`/`MultiCastAlanNiagra` params/callers = NPC native multicasts
  → **native (live-addr)**.
- **P9-023** Server_ScanRuneRates → RE8-20; **P9-067** K278 → re-p8q3; **P9-070** type-6 → Q13-4;
  **P9-074** pre-login secret → RE8-4; **P9-079/080/081** → RE8-1/F15/RE8-26(d); **P9-085/086/088**
  → B9·L6 / F17 / R7 (all already committed; ledger has the map).

## Blocked until the next live sitting (symbol-stripped Ghidra → need a live thunk→impl addr)
`FUN_xxxx`-only binary; these native bodies are reachable only via the RPC exec-thunk, whose
impl address comes from `read_function_code` on the running client:
**P9-001** (chat command split path), **P9-002** (CreateNftCharter field-fill — the Export-Char-Scroll
right-click leads to a native CreateNftCharter; no BP widget carries `WalletAddress`/`ProtectionPassword`),
**P9-004** (item ReqLevel / FlySkillConsume), **P9-007** (skill-point copy/gates/reset codes),
**P9-008** (SkillTransfer / GetOppositeQuestedSkillBySkillNum bodies), **P9-018** (ServerSendWebShop
HASH length), **P9-022/024** (GM damage-override / target-rate-defence bodies), **P9-028** (AuctionHouse_Remove
body), **P9-031/032** (locked-flag / RemainingRentalTime), **P9-048** (MonsterDefBonusPercent in the
damage body), **P9-069** (ServerSetSpectatorLocation reply), **P9-071** (nation-transfer appearance),
**P9-083/084** (buff-held damage input writers; reset-item usable-flag test). *What settles all of
these:* one in-world sitting to resolve each thunk→impl code_addr, then Ghidra decompiles it (exactly
as CanAttack / the combat formulas were done).

## Cooked-`.umap` level-actor read (a capability not yet built here)
**P9-012–016** (sevenfold/castle/kaleb/2ndBoss/dragon placed actors), **P9-052** (team-room
doors/crystals/monuments/turrets), **P9-053** (mount-race finish box), **P9-060** (solo-cave/swamp
objects). *What settles them:* a read-only cooked-level actor export (CUE4Parse can open the `.umap`;
extracting placed-actor transforms + class-default health/triggers is a dedicated pass). The
mount-race **top speed** part of P9-053 is already answered (`DT_MountInfoDB.Speed`).

## Capture (official/our-server recording)
**P9-011** (CFW/Inferno bracket per-team-or-player), **P9-026** (login/frame end bytes), **P9-037**
(Watcher scroll 548 item number — not in ITEMBASE by name), **P9-044** (clan refund reply fields),
**P9-058** (event frame-kind bytes), the K93 socket-reply payloads across the clan/event rows.

## P8 native/engine rows
**P9-062–066** (login answers / ClientID after restart / largest clan-auction events / nav filters /
boss `bReplicateMovement`) + **P9-068** (actor_self_setup_complete, no reply) — engine/native; the
class-default ones (P9-066 boss `bReplicateMovement` + multicasts) are a **class-default read**
(doable via the SDK/`export` mode next), the rest are native-live or measurement.

## Status
All 119 rows dispositioned (ledger + batches 1–5). **Static ceiling reached.** The single biggest
remaining unblock is **one live sitting on our server** (resolves ~20 native rows + the ~22 live
rows). Next buildable static capability = the **cooked-`.umap` level-actor exporter** (unblocks the
~8 placed-actor rows). The rest are captures.

No network addresses / player data / keys.
