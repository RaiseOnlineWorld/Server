# P9-129 / P9-185 / P9-194 — BP rows status (2026-12-25)

The last BP rows of the recordings re-triage. A broad kismet export (AutomaticAttack / CharacterHelper /
Snowball / DeathMatch / PlayerHelper, 4206 functions) did not surface the specific logic — each needs a
targeted BP or a live read. Honest status + the exact next step per row. No player data.

## P9-129 — snowball/death-match character window, clothes, level, skill bars  ◑ ANCHOR
The broad export has the generic skill-bar widgets (`SkillBarCount`, `SkillBarWidget`, `SkillBarSlotsWrap`,
`SkillBarMateraily`, `Level`, `LevelUPShowPopupWidget`) but **not** the snowball-mode-specific preset. The
snowball/death-match setup (the fixed clothes, the mode level, the prepared skill bars) lives in the
**mini-game mode's own BP/DataTable** (the SnowBall game-mode or its pawn/preset asset), not surfaced by the
broad regex. ⇒ Settle: kismet/export the specific SnowBall mode asset (`L_*SnowBall*` / the snow-mode pawn +
preset) for the clothes/level/skill-bar defaults — client-decidable from that one asset, or a step-14 (19:00
snowball) live read of the preset.

## P9-185 — ROW Assistant rules (no crafting while running; stops <50% HP on PvP maps)  ◑ ANCHOR
These are the **client's own helper checks** in `AutomaticAttack_C` / the helper component /
`UMMOPerformanceEngineSubsystem` (the anti-cheat/engine subsystem that owns the helper, per anticheat-surface).
The broad export did not expose a `CanCraft`/`<50% HP`/`StopHelper` branch by name. ⇒ Settle: a targeted
decompile of the helper's tick/gate in Ghidra (the `AutomaticAttack_C` native base, class `0x7FE8DDFC4560`
MMO_Native_Player helper funcs) or a live read while the assistant runs — client-decidable, needs the specific
function, not a broad scan.

## P9-194 — `CharacterHelperComponent_C.TownForce` on death with the assistant  ◑ ANCHOR
`TownForce` (c2s, no params) is sent by the client the moment its player dies while the assistant runs. The
trigger is the client's **death handler checking the helper-running flag** (`IsPlayerHelper` @0x1050, P9-104).
The broad export did not surface a `TownForce` BP body — it is likely a **native** send on the component (the
BP event is thin). ⇒ Settle: find `CharacterHelperComponent_C.TownForce`'s native sender + its caller (the
death path that checks IsPlayerHelper) in Ghidra, or a live read on an assisted death — client-decidable, needs
the specific native function.

## Note
These three are genuinely client-side (the logic is in the client) but each needs a **targeted** BP/native/live
read, not the broad kismet that solved the data rows. They are not official-only. P9-125 (quest→NPC for the 126
new quests) remains the costly quest-asset parse. The anchors (SnowBall asset, AutomaticAttack_C helper funcs,
CharacterHelperComponent.TownForce) are recorded for the follow-up.

---
Rows: P9-129/185/194 anchored (client-side, need a targeted SnowBall-asset / helper-func / TownForce-native
read, or a live read — not the broad kismet). Not official-only. Evidence: broad helper/snowball kismet (4206
fns) + the helper anchors. Game data only; no player data, no network addresses, no keys.
