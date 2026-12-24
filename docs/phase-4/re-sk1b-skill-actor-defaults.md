# SK-1b — skill-actor BP class defaults (fresh build-17 re-decode, 2026-12-23)

Re-decoded the **current build-17** PAK (`cue4parse-export export`, AES + Ingame_17.usmap,
not the stale 2026-12-06 zendecoded) for the placed-skill-actor Blueprints. The CDO + collision
component give the radius/tick; `MAGIC_TYPE18.lifreTime` gives the lifetime; DT_SkillActorInfo
links skill id → BP (re-sk1-skill-actors.md).

## Per-actor defaults  [verified from build-17 CDO + components]
| BP | collision (radius / box extent) | tick | note |
|---|---|---|---|
| FireTrap | Box 44.7 × 685.7 × 62.8 | — | long thin trap line |
| MageIceTrap | Box 44.3 × 688.4 × 62.8 | — | trap line (ice) |
| Mantar | Sphere 132.5 (inner) + 228.9 (outer) | — | two-ring mushroom trap |
| AuraHP | Sphere 320 | ticks (bCanEverTick) | Healing Circle aura |
| HealShield | Sphere 640 | — | **HealSconds = 1.0** (heals every 1 s) |
| AlanDispel | Sphere 600 | **client-only tick** | area dispel |
| AlanICE | Sphere 850 | **client-only tick** | area ice/slow |
| DonerekVurma | Sphere 160 | ticks | spin/knockback |
| GateSkill / ProteanGate | Box 115.4 × 100 × 246.6 (+ a thinner 48.3 box) | — | gate volume |
| Shield_FX_BP | (no collision — visual FX only) | — | priest shield visual |

Units are UE cm (BoxExtent is the half-size; SphereRadius is the radius). So e.g. AlanICE
affects a 850-cm-radius circle, AuraHP a 320-cm heal circle, HealShield heals in a 640 radius
every 1 s.

## Does the client spawn the BP itself, or expect a server actor record?  [verified + inferred]
**The client spawns the BP locally for visuals/overlap; the authoritative effect is server-side.**
Evidence: `AlanDispel`/`AlanICE` set `PrimaryComponentTick.bAllowTickOnDedicatedServer = false`
— the actor's tick runs on the **client**, not the dedicated server. Combined with the
skill-engine finding (the client ExecType apply helper is a stub → server authority), the model
is: on the placed-skill s2c, the client maps the skill id → BP via DT_SkillActorInfo and spawns
the BP for its visual + its own overlap/tick (slow/heal feel), while the server owns the actual
effect application (damage/buff) and the actor's authoritative lifetime (`MAGIC_TYPE18.lifreTime`).
So our server does NOT need to stream a per-actor record for the client to render it — it needs
to (a) send the placed-skill message with the skill id so the client spawns the right BP, and
(b) apply the effect server-side to units in the radius above. (The exact s2c opcode the client
spawns on — 0x19 vs a dedicated placed-skill record — is the wire question; the BP-spawn-from-id
path is confirmed by DT_SkillActorInfo + these client-tick actors.)

## For the server (the 18/29 placed skills built on guesses)
Use the radius/tick table above as the real per-actor numbers; HealShield ticks every 1 s
(HealSconds); AuraHP/AlanDispel/AlanICE are client-ticked aura/area circles of the radii above;
FireTrap/MageIceTrap are long box trap lines; gates are box volumes. Lifetime per
MAGIC_TYPE18.lifreTime, link per DT_SkillActorInfo.

Evidence: `cue4parse-export` of the current build-17 PAK (skillactors17.jsonl) — CDO +
BoxComponent/SphereComponent extents. Shapes/radii are game data; no network addresses / player
data / keys.
