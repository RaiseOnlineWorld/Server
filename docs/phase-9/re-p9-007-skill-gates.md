# Phase-9 P9-007 skill-point gates / reset (client ceiling), 2026-12-24

Kismet of `WBP_MasterHLM_C` (the character window that hosts the skill/stat panel; `cue4parse-export kismet
"MasterHLM"`, build-17). Completes the UI half of P9-007; the wire half was DONE in live batch 3. No PII.

## Findings
- The reset controls are `btnResetSkillPoints` / `btnResetStatPoints` on `WBP_MasterHLM_C`; their
  `OnButtonClicked` BndEvt handlers are **thin forwarders** (no inline logic) — they call the reset path
  whose **result arrives as `ResetStatPointsCallback`** (a client result event). So the **reset callback
  codes are server-side** (the server validates the payment and replies with the result); the client only
  shows the outcome. The reset **cost/payment** is server-side too — it consumes the Reset Scroll (item
  810410600) or gold (P9-084), not a client-computed cost.
- The **"+" (add skill point) gate** is the points-available check: the client enables the add only when the
  cached skill-point balance is > 0 (`KarakterMenusuUIGetCacheSkillPoint` / `KarekterInfoBarGetSkillGelenServerSc`
  read the server-sent balance), and the server re-validates on `SendSkillPoint`. So the gate is
  "points-available", not a client rule beyond that.
- **Preset absolute-vs-additive**: the skill-bar presets are the `ProfileSaveSkill*` set
  (`ProfileSaveSkillInitInfo`, `ProfileSaveSkillSaveLoadMenu`, `ProfileSaveSkillIsLoadInfoSkillBar`,
  `ProfileSaveSkillDeleteSkillBar`, `ProfileSaveSkillIsSkillSlotNumberLoad`) — i.e. the client saves/loads
  **skill-bar slot layouts** (a load replaces the bar = absolute), not a skill-point redistribution preset.
  The skill-point allocation itself is the per-point `SendSkillPoint` submit (live batch 3), not a preset
  blob.

## Net for P9-007
- **DONE (wire, live batch 3):** `AllSkillPointChangeClinet(u8,u8)`, `SkillPointChangeClinet(bool,u8,u8,u8)`,
  `SendSkillPoint(Class:byte, SkillPoint:array)`.
- **DONE (gates, here):** the "+" gate = points-available (server balance); the preset = `ProfileSaveSkill`
  skill-bar load/save (absolute replace).
- **Server-side (settle = capture/server):** the reset **result codes** (`ResetStatPointsCallback`) and the
  **redistribution cost** — these are server-decided; a reset capture on our server, or the server body,
  lists the codes and the cost. Not client-readable.

---
Rows ticked: P9-007 (UI gates/preset done; reset codes+cost = server-side, settle named). Evidence: kismet of
`WBP_MasterHLM_C` (build-17) + live batch 3. Game data only; no player/character data, no network addresses,
no keys.
