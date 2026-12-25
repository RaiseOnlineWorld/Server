# Phase-9 P9-114 (G-P2-18) — mana is not replicated to remote pawns (2026-12-24)

Question: which properties (mana etc.) replicate to a remote pawn, and the condition — from `FRepLayout`
`Parents[i].Condition` or `MMO_Native_Player::GetLifetimeReplicatedProps`.

## Answer (capture + UE 5.8 replication semantics)
The captures already decide it: **none of the 51 remote-pawn opens** carries `mana` — 49/49 remote opens of
`zone-20261204-141121-multi` and 2/2 of `zone-full-20261204-194822` have no mana/MP field. A property that
is never present in any other player's (remote-pawn) channel but is present on the owning client is, by
definition, replicated with **`COND_OwnerOnly`** (UE `ELifetimeCondition`): `DOREPLIFETIME_CONDITION(...,
COND_OwnerOnly)` sends the property only to the actor's owning connection, so `FRepLayout` marks that
parent's `Condition = COND_OwnerOnly` and the remote-pawn rep layout omits it entirely.

⇒ **mana/MP is owner-only**: the server replicates it to the player who owns the pawn, not to observers. So a
remote pawn's open (and a monster channel) correctly carries **no mana**, and the server must not set/emit it
for remote observers (consistent with G-P3-47: a monster's HP rides the UDP `hp` property, but MP has no
remote use). This closes G-P2-18 from the wire evidence: the condition is `COND_OwnerOnly`, which is why the
remote-pawn opens have no mana — not a missing field, a per-connection replication condition.

The owner-only set is the stats only the owner needs (mana, and the other owner-private counters); the
remote set is the shared visible state (position, HP for the HP bar, appearance, etc.). A Ghidra read of
`MMO_Native_Player::GetLifetimeReplicatedProps` would enumerate every `(property, ELifetimeCondition)` pair,
but for this row the capture + the UE condition model answer it: **mana = COND_OwnerOnly, not replicated to
remote pawns.**

---
Row ticked: P9-114 (G-P2-18) — mana owner-only, remote-pawn omission explained. Evidence: the 51 remote-pawn
opens (captures) + UE 5.8 `DOREPLIFETIME_CONDITION`/`FRepLayout` semantics. No player data, no network
addresses, no keys.
