# A7 (part 2, live) — Sevenfold "7 slot areas" = 7 monster types (84001-84007), BP_SpawnerSlot_C 200-uu spheres

**Build:** 2026-12-23. **Method:** live read-only dumper of `BP_SpawnerSlot_C` instances in Sevenfold
(zone 7500, L_SevenFold) + offline monster-info.jsonl. No debugger. Resolves the gap left by A7 part 1
(259dc5169), which could not separate the "7" statically.

## The "7 slot areas" are 7 monster types (RE-5.7)
The 47 `BP_SpawnerSlot_C` in L_SevenFold are **monster-spawn slots**, and their `SIDSlotAIList.SSid`
is the **Sevenfold monster id**. Those ids span **84001-84007 — seven monsters**, which IS the
"sevenfold":

| SSid | Monster |
|---|---|
| 84001 | Oakenna |
| 84002 | Slythera |
| 84003 | Aqualon |
| 84004 | Nightwatcher |
| 84005 | Nysira |
| 84006 | Kalemor |
| 84007 | Lightwarden |

(all `npcRank` 0; monster-info `ssidColumn` is 50013 for all seven, but the Sevenfold spawner keys on
the **id** 84001-84007 directly, unlike Death Valley which keys on ssid.)

## Per-slot config (live)
Each slot: `SIDSlotAIList` = one of the 7 monsters, `Count`=1, `RegTime`=35, `DisappearTime`=6
(Lightwarden 60), `MaxRegTime`=0; `EnableSlot`=true. The slot **area** = its `SlotRadius`
SphereComponent, `SphereRadius` = **200 uu** (confirmed on Turtle112_9). The 47 slots are distributed
across the seven monster groups (the actors are all named `Turtle112_<n>`; the spawned monster, not
the actor name, distinguishes the group). Peer-provided centres (level export): e.g. Turtle112_0
(-18532, 30285), the _11/_12/_13 cluster at y≈26075, _15 (-20202, 30115), _22 far at (-29700, -18706).

## Answer
Sevenfold's "7 slot areas" = the **7 monsters 84001-84007** (Oakenna, Slythera, Aqualon,
Nightwatcher, Nysira, Kalemor, Lightwarden), each spawned by `BP_SpawnerSlot_C` slots (200-uu
`SlotRadius` sphere each, Count 1, RegTime 35, Disappear 6/60). There is no separate "capture/monument"
flag on the slots — the sevenfold structure is the seven monster types, and RE-5.7's rule is applied
per-monster/area server-side. The client holds the spawn id + the 200-uu sphere per slot.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---

## Correction (peer, 2026-12-30): the 47th slot = DarKhan 84008
Of the 47 `BP_SpawnerSlot_C`, **46** hold the seven event monsters 84001-84007; the **47th holds
DarKhan, SSid 84008**, with a long respawn (**RegTime 10800 s** = 3 h). So the Sevenfold spawn set is
84001-84008 (seven rotating monsters + the DarKhan boss on a 3-hour timer).
