# R6 / P9-173 + P9-174 — s2c skill-actor spawn & Mark the Weakling's mark record (2026-12-25)

Two bundled combat rows. Catalog (`tcp/opcodes/actor.toml`) + decrypted MAGIC data; no
live, no export. No player data.

## P9-174 — Mark the Weakling's mark record (fully recovered)

`MAGIC` has two entries (the two class/nation variants):

- `iNum 30161359` (`Skill 1088`) and `iNum 30326639` (`Skill 2088`), both `EnName =
  "Mark the Weakling"`, `MagicIcon 108816`, `SkillLevel 15`, `Msp 150`, `Moral 1`,
  `TargetAction 1`, `FlyingEffect 1`, `TargetEffect 41039`, `ItemGroup 9`.
- Description: **"Detects the player with the lowest physical defense in 20m radius and
  marks the player. Party members can see the marked player."**

So the mark is a targeted debuff: the skill auto-selects the lowest-`PhysicalDefense` player
within 20 m, and applies a **mark** whose visibility is **party-scoped** — only the caster's
party sees the marked player (the "mark record" is a per-target status the party-member
clients read to render the mark; the on-target visual is `TargetEffect 41039`). It is not a
self/area buff; `TargetAction 1` = it plays on the chosen target.

## P9-173 — the s2c spawn of a skill actor

The s2c `0x03` channel is the **actor-spawn** channel (`actor_spawn_*`: `self_compact`
0x01, `self_full` 0x01, `full_list` 0x05, `compact_remote_list` 0x06 — see
`re-p9-068-CORRECTION.md`). A **skill-spawned world actor** (a totem/trap/placed effect such
as the Poisonous Mushroom) is an ordinary `AActor`, so it reaches observers through this
same `0x03` actor-spawn path (FullCharStruct / CompactSpawn record) when it becomes relevant
— there is **no separate "skill actor" sub-opcode**; it spawns like any other actor and the
client reads it with `MMOClient_Read0x03FullCharStruct` / `…CompactSpawn`.

The distinct "skill happens **at a location**" packet is **opcode `0x26` `ai_play_montage`**
(handler `0x14563B7B0`), not a 0x03 spawn: when its `has_skill_location == 1`, a `skill_id`
(a MAGIC table number) plus a UE5 double `Location (X/Y/Z)` follow (offsets 16..43), and the
actor named by `actor_id` fires the skill's BP event at that location (`skill_id > 0`
→ ProcessEvent; otherwise it plays `montage_list[montage_index]` directly, `montage_type` 5/6
selecting the list). So a skill cast **at a point** is `0x26` with skill_id+location; a
skill that **leaves a persistent actor** in the world is delivered as that actor's `0x03`
spawn.

### Residual

Whether a particular skill-spawned actor carries an extra skill-id field inside its 0x03
spawn record (vs. being a plain actor) is not separable from the generic spawn in the
catalog field matrix alone; if Phase 8 has a capture of a totem/trap spawn, that pins it.
The montage-at-location path (`0x26`) and the Mark-the-Weakling record above are solid.

**Method:** decrypted `MAGIC.jsonl` (Mark the Weakling) + catalog `tcp/opcodes/actor.toml`
(0x03 spawn subs, 0x26 ai_play_montage fields). No player data, no addresses (image-relative
only), no keys.
