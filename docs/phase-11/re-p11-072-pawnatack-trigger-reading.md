# P11-072 — `PawnAtack` trigger (K205): the 64 rows (our reading)

**Row (was P9-182, G-P4-80):** The `PawnAtack` trigger is our reading (K205): the 64 rows
(Cyclops, Skeleton, Zombie, Treant, Lizardman, Barbarian Orc, Giant Spider …; scan Tag,
10000 cm, all NOGroup) take only a player who attacks the monster itself or a member of its
`idle_group_type` group from inside the trigger's distance. The match predicate is evaluated
server-side (the client exposes the enums + data + hostility resolver but has no confirmed
client-side `PawnAtack` evaluator), so the official rule is the server's. Confirm from the
data table/BP; note it's our reading.

**Build:** 2026-12-23/17.0.1. **Method:** static — MonsterInfoDb (`monster-info.jsonl`) trigger
tags + prior RE (`re-monster-aggro.md` §0/§4/§10). Image-relative addresses only. Game data.

## Confirmation — the 64 rows (static)

MonsterInfoDb has **1105 monster rows**; exactly **64** carry a trigger whose `actor_tag`
(aka `target_tag`) = **`PawnAtack`** — confirmed by a direct count. Sample names: Zombie
Axeman, Zombie Hammerman, Bloody Zombie, Awful Beast, Angry Crab, Beholder, Barbarian,
Barbarian Orc, Void Golem, Bladesmen, Frost Soldier, Elder Skeleton, Elite Guardfish, Treant,
Fiery Skeleton, Hunter Orc, Burning Treant, Gorgon, Oracle, Cyclops, Sting, Chupabat, Dread
Cyclops, Cerberus, Lizardman, … — matching the row's "Cyclops, Skeleton, Zombie, Treant,
Lizardman, Barbarian Orc, Giant Spider …". So **64 is the right count**.

The trigger shape (from `npc_ai_behavior`/`npc_ai_trigger`, i.e. MonsterInfoDb `ai.AttackSetting`
+ the trigger lists): `actor_tag = "PawnAtack"`, `scan_type = Tag(0)`, `distance = 10000 cm
(100 m)`. The group scope (`idle_group_type` = `TagTrigerGroup`): **`idle_group_family` = 0 in
all 1104 rows** and `idle_group_type = Family` in only 10 rows, so the 64 `PawnAtack` rows are
overwhelmingly **`NOGroup`** — there is no Family/OtherFamily/AisID group behind the tag.

## Why the official rule is the server's (not client-readable)

The client holds the **enums + the data + the hostility resolver** (`isHostileTo` `0x1457cbb90`)
but there is **no confirmed client-side `PawnAtack` predicate** that decides what the tag matches:
`BT_GenericAI` is interpreted server-side and a `PawnAtack` evaluation never appears in the client
flow. (An earlier draft cited a specific stubbed native scan at fixed addresses; those addresses
were **misattributed** — `0x145507DB0` is actually the `EMagicTriggerExecutionTypes` enum registrar
and `0x1457745A0` is mid-function — so that specific claim is **retracted**. The conclusion does not
rest on it: the predicate is server-side because the match rule lives in the server's AI
interpretation, not because of any one stub.)

What `PawnAtack` means is therefore **our reading**: the tag names "a pawn that is **attacking**
(in combat)", scoped by the config's group. Under `NOGroup` the two coherent readings are
**(i)** any pawn attacking anything within 100 m (→ the pile-up: every Cyclops aggros the
instant any fight starts nearby), or **(ii)** a pawn attacking *this monster* / a group member
(a tame retaliate/assist-kin radius). Our recommended server rule is **(ii)/group-scoped**:
fire only when the attacked target is the monster itself or a member of its `idle_group_type`
scope, and for `NOGroup` do **not** aggro on any nearby fight (reading (i) is the likely
current over-trigger). The client cannot arbitrate this.

## Verdict

**partly.** **Settled (static):** the **64 `PawnAtack` rows are confirmed** in MonsterInfoDb
(scan Tag, 10000 cm, overwhelmingly NOGroup); the data/enums/hostility resolver are
client-readable but the **match predicate is server-authoritative** (no confirmed client-side
evaluator; the rule lives in the server's AI interpretation). The "attacks the monster
itself or a group member within range" reading is **our inference** (K205) from the tag name +
Tag/group semantics; it is not read from the client. **needs recording / server rule:** an
official session beside a `PawnAtack` monster (Skeleton 97005 in Svaland, Giant Spider 12037 in
Kaleb) — a fight nearby, a passer-by, a 90 m strike — to tell reading (i) from (ii), i.e. to
pin the server's actual `PawnAtack` predicate.

Native note (for whoever has Ghidra): locating the real client AI-scan entry (the earlier
`0x145507DB0` / `0x1457745A0` attribution was **wrong** — see above) and confirming it carries no
per-tag `PawnAtack` branch would close the "client can't arbitrate" claim definitively; until then
the recording is the authority.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
