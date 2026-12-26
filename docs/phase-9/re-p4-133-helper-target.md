# G-P4-133 — ROWA helper target (client half; TCP 0x08/0x07 wire = needs recording) (2026-12-25)

The "helper" is the **ROW Assistant (ROWA)** auto-play, driven by `CharacterHelperSystem`
(an ActorComponent). Live ue5cedumper read (build 3794) of its target API:

## Client-side helper-target functions (confirmed live)
- **`CharacterHelperSystem.SetParytTargetServer(Rowtaget:MMO_Native_Player)`** — c2s RPC
  (flags 0x4220000 = net/server); the helper tells the **server** its current target. This is the
  client origin of the "helper target" packet.
- `MMOClinetObjectMng.SendPartyTargetId(TargetId:int32)` — sends the party target id (int).
- Local target management (no net): `SetTarget(NewTarget)`, `SetTargetParty(PartyTarget)`,
  `GetCurremtTarget() -> MMO_Native_Player`, `ResetTarget()`; skill gating `IsTargetSkill(SkillId)`,
  `CheckTargetSkill(SkillId, InOwner, InTarget, out IsInDistance)`.
- Helper-active flag on the wire: `is_player_helper` = `MMO_Native_Player.IsPlayerHelper` (bool),
  carried in the 0x08 actor stat-refresh (catalog `tcp/opcodes/actor.toml`), set while the ROWA helper runs.

## TCP 0x08 / 0x07 wire layout — NEEDS RECORDING (not resolved here)
Mapping `SetParytTargetServer` / `SendPartyTargetId` to the exact zone-TCP **0x08/0x07** byte layout
requires a **capture** (per the "capture wins" rule: world-gameplay wire claims must be verified
against a pcap/live decode, not inferred from the client RPC alone). I hold no direct Ghidra address
for the 0x07/0x08 helper-target send/handler, and a whole-program search is out of scope. So the wire
field layout is **marked needs-recording** — decode the helper-target 0x08/0x07 frames with the
zone-TCP decoder (decode-official-session.js) against a capture where ROWA targets a mob, and confirm
they carry the `TargetId` / target NetGUID from the client functions above.

## Status
Client half: RESOLVED (helper target → server via `SetParytTargetServer` / `SendPartyTargetId`).
Wire 0x08/0x07 byte layout: **needs recording** (capture-dependent; skipped per the loop rules).
