# G7 — monster/combat RPCs (2026-12-27)

From the bulk bp-dump + earlier DataTable work.

## Resolved
- **`ModularPlayerCharacter_C.MultiCastWeponDisable`** (`FUNC_NetMulticast | NetReliable`, s2c multicast):
  param **`IsDisable` : bool**. The server multicasts this to all clients to toggle the pawn's weapon-disabled
  state on/off (IsDisable true = weapon disabled). Trigger is server-side (disarm/stun/command-mode/cutscene
  gating) — it is a pure multicast of the resulting flag, no cause carried.
- **P9-464 `Server_UpdateSkillType6`** = the MAGIC_TYPE6 transform table (size=model-scale%, duration=seconds,
  skill_success_rate=percent) — committed separately ([[re-p9-464-server-updateskilltype6-transform-table]]).

## Routed (native/recording — not in the BP dumps or SDK)
- `ClinetMonsterLocation` (both params), `Client_UpdateSkillCooldownReduceOrAdd` (what sends it; `Amount`
  unit): native UFunctions on the `MMO_Native_Player` base → resolve via **live reflection** (ue5cedumper
  reads the reflected param FProperties when the client is up).
- `Server_ChangeDamageOverrideByClassToClass` (P9-465): **RESOLVED** → c2s `Server_` RPC, client side is
  send-only (marshals `bValue`), damage-override is server-authoritative; row **not offered**. See
  `[[re-p9-465-changedamageoverride-server-rpc]]`. (The earlier "vtable+0x9F8" pointer could not be
  verified in the 12-23 DB — no code xref to the name strings, no MSVC RTTI for the class — and is
  retracted there; the verdict rests on the RPC's c2s-Server nature.)
- `NPC_C.Multi_PlayMontage` / `Multi_PlaySound` (which asset, when): montage/sound multicasts → **recording**.
- `tcp:0x81:magic_trigger_clear` `trigger_clear_type` / `magic_trigger_execute` `trigger_exec_type` (is it
  `EMagicTriggerExecutionTypes`?): TCP 0x81 record enum values — in the catalog's tcp opcode layout / the
  MAGIC_TRIGGER table; resolve from the catalog + the tcp 0x81 handler (Ghidra) — routed.
