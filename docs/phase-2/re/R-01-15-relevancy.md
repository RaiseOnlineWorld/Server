# R-01 + R-15 — Relevancy (cull distance, update freq, always-relevant) + remote PlayerState

Evidence: live CDO reads (UE5CEDumper, build pe_hash CF4180501397F000) +
poc emulator RE (`docs/live-kick-investigation.md`, `field-taxonomy-matrix.md`,
`handle-matrix.md`, `opcode-fields-ghidra-summary.md`). pcap = poc
`tests/pcap-golden`. No session keys / no other-player data.

## R-01 — relevancy CDO values (VERIFIED, live CDO read)
Class-default (CDO) values, all on AActor fields:

| field (offset) | ModularPlayerCharacter_C | MMOPlayerState_C | NPC_C | AActor base |
|---|---|---|---|---|
| `NetCullDistanceSquared` (388) | **64000000** | 64000000 | 64000000 | 225000000 |
| → cull radius | **√ = 8000 cm = 80 m** | 80 m | 80 m | 150 m |
| `NetUpdateFrequency` (392) | **5 Hz** | 2 Hz | 5 Hz | (100) |
| `MinNetUpdateFrequency` (396) | 2 | 2 | 2 | 2 |
| `NetPriority` (400) | 3 | 3 | 3 | 1 |
| `NetDormancy` (361) | DORM_Awake | DORM_Awake | DORM_Awake | — |
| `bAlwaysRelevant` | **false** | **false** | **false** | false |
| `bOnlyRelevantToOwner` | **false** | **TRUE** | **false** | false |
| `bNetUseOwnerRelevancy` | false | false | false | false |

NPC_C bools confirmed by a live CDO read (false/false) — NPCs open by AOI (80 m),
same as pawns; no static NPC is always-relevant at the NPC_C level.

**So the engine relevancy rule is distance-based with an 80 m radius** (8000 cm;
NetCullDistanceSquared 64e6) for pawns, NPCs and PlayerStates — the game
overrides the 150 m engine default down to 80 m. Pawns and NPCs are relevant to
other connections within 80 m (`bOnlyRelevantToOwner=false`). Use 80 m as the AOI
enter radius; add hysteresis for the exit radius (spec:276-278). Update budget:
pawns/NPC 5 Hz, PlayerState 2 Hz, priority 3. status: **verified** (CDO), except
NPC bools and merchant/level-actor values (below).

Open (quick live): NPC_C `bOnlyRelevantToOwner`/`bAlwaysRelevant`; merchant NPC and
the level/map actors' `NetCullDistanceSquared` + whether any static level actor is
`bAlwaysRelevant=true` (R-01 asks for them). The crowded-capture open/close
distance check is secondary — the CDO 80 m IS the engine rule.

## R-15 — remote PlayerState / name tag (VERIFIED + cross-confirmed)
- **`MMOPlayerState_C.bOnlyRelevantToOwner = TRUE` and `bAlwaysRelevant = false`.**
  So a player's MMOPlayerState_C is replicated ONLY to its own owner — **other
  players never receive it.** This is the opposite of the UE `APlayerState`
  default (always relevant). status: **verified** (CDO) and **cross-confirmed by
  the poc's own channel RE**: `live-kick-investigation.md:99` — "ch=4..27 are
  other players (RemoteRole=SimulatedProxy) … PlayerState of actors never opened
  to us"; only the own PlayerState opens (ch=20, `PlayerNamePrivate`).
- **Therefore the other player's name tag / nation / clan does NOT come from a
  replicated PlayerState.** It comes over the zone **TCP**: s2c **0x03/0x06**
  `actor_spawn_compact_remote` (handler `MMOClient_Handle_0x03_ActorSpawn`
  @0x1456410F0 — "contains charname FString"; poc `build0x03RemoteSpawn`,
  field-taxonomy-matrix 0x03/0x06 = "other-player spawn", pcap frame 3419). The
  name FString is in that payload. status: **verified** (name carrier);
  **open**: exact byte fields in 0x03/06 that carry nation/clan vs just the name
  (name is confirmed; nation/clan fields need the 0x03/06 layout decode — see
  R-02 file).
- The OWN player's identity (for the local HUD) is `PlayerNamePrivate` (handle 26,
  FString) on the own MMOPlayerState_C (ch=20, owner-relevant), plus 0x31
  PlayerInfoDb. status: **verified**.

### Implication for the Rust server
- Do NOT replicate other players' `MMOPlayerState_C` (owner-only). Open only the
  remote `ModularPlayerCharacter_C` pawn (SimulatedProxy) within the 80 m AOI,
  and deliver remote identity (name/nation/clan) via the TCP **0x03/0x06** spawn,
  not via GameState/PlayerState replication.
- AOI: uniform grid, enter 80 m / exit 80 m + hysteresis, per-player cap, distance
  priority; pawns & NPCs are the relevant set, PlayerStates are not.

## Live reads still worth doing (client is up)
1. NPC_C `bOnlyRelevantToOwner` / `bAlwaysRelevant` (one read of Default__NPC_C).
2. Merchant NPC + level/map actor CDO `NetCullDistanceSquared` + `bAlwaysRelevant`
   (are static level actors always-relevant, i.e. opened at join not by AOI?).
3. The remote pawn's replicated nation/clan fields (to split R-15 name vs nation/clan source).

## UPDATE 2026-12-10 (live CDO) — merchant + static level actors (R-01 closed)
- **Merchant NPC = NPC_C** (the Dorion merchant `AdrianWeaponMerchant` is class
  NPC_C). So merchants carry the NPC relevancy: NetCullDistanceSquared 64e6 = 80 m,
  bAlwaysRelevant=false, bOnlyRelevantToOwner=false, NetUpdateFrequency 5 — they
  open by AOI, not always-relevant.
- **Static "level actors": none found always-relevant in Dorion.** Teleport gates
  are NOT walk-through replicated world actors — the gate chain is DataTable-driven
  (`DT_TeleportGateInfoDB`) and triggered by a UI click (+ c2s 0x05/0x03 gate GUID,
  R-05), so there is no "gate actor" with its own relevancy. The replicated level
  actors the client opens in the join burst are NPC_C (and its kin), all
  AOI-eligible (bAlwaysRelevant=false).
- **Conclusion:** nothing in Dorion is `bAlwaysRelevant=true` at the game-actor
  level, so the Phase-1 "open all level actors at join" can safely move to the
  80 m AOI (the actors support distance culling). If another zone later shows a
  genuinely always-relevant object, flag it then; none in Dorion. status:
  **verified** (merchant = NPC_C live; no always-relevant class surfaced).
