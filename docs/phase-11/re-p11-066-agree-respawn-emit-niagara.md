# P11-066 (C19) — `NPC_C.MulticastAgreeReSpawmEmit` / `...Niagara`

Row: which NPCs fire it and at which `ArenaLocation` (the FX asset is passed at run time).

## Client consumer (static)
Two paired native multicasts on `NPC_C` (owner `BP_NPC_Base_C`), both `NetMulticast`, unreliable,
flags `0xC004040`:
- **`MulticastAgreeReSpawmEmit`** — plays a **Cascade** `ParticleSystem*`.
- **`MulticastAgreeReSpawmNiagara`** — plays a **Niagara** `NiagaraSystem*`.

Each takes the same two params (catalog `udp/rpcs/npc_c.toml`, verified):

| param | type | meaning |
|-------|------|---------|
| `Tringer Notityf Fx` | object (`ParticleSystem*` / `NiagaraSystem*`) | the FX asset the clients play for a respawn agreement (the name is the client's misspelling of "Trigger Notify Fx") |
| `ArenaLocation` | vector (cm, world units) | world position where the clients play the FX |

Both sit in `BP_NPC_Base_C`'s respawn flow (`ReSpawn` / `Respawn Server` / `RespawnTime`) — the "agree
respawn" boss turns (`npc_agree_mode`). The client side just plays the passed FX at `ArenaLocation`.

## The FX asset and the location are run-time params (confirmed statically)
- The FX `UObject` is **passed dynamically in the RPC call**, not hard-wired per NPC. The only Cascade
  asset `BP_NPC_Base` hard-imports is `ParticleSystem P_Lullaby_` (no package path given); the Niagara
  variant has **no** hard import at all. So the client cannot be told which asset a given fire uses from
  static data — it comes from the server's call argument (RE g1, peers `131485408` / `4fbdd0127`;
  `docs/phase-9/re-g1-events-rooms-rpcs.md`).
- `ArenaLocation` is likewise a run-time vector (an arena/spawn-point position), not a constant.

## Which NPCs fire it / at which location
Server-authoritative, and both the FX asset and the position are chosen at call time, so **nothing in the
client decides them**. The catalog marks both `never_sent` (K398 (1), 2026-12-28): they appeared in none
of the six official sessions (2026-12-22→26) nor the 15 before, although their trigger (a scripted boss
respawn turn) occurred in them. So the set of NPCs that fire it and the per-fire `ArenaLocation` cannot be
recovered offline.

## Verdict — **needs recording** (confirmed statically that nothing decides it)
The event shape and consumer (play FX at location) are settled. The two open facts the row asks for — which
NPCs fire it and at which `ArenaLocation`, and which FX asset — are both run-time RPC arguments the server
picks; no static asset binding exists (Niagara has no import; Cascade has only `P_Lullaby_`). A recording
that captures a fire (which reopens the row per `compare_catalog.py --reopen`) is the only way to settle
the NPC set, the FX asset path, and the location.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
