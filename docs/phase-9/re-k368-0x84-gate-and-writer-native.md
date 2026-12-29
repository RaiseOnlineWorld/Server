# K368 (4) — the 0x84 writer, its gate byte, and the sub-table (native, 2026-12-26)

Traced via the live→12-23 bridge (live build == 12-23). The peer's 12-04 anchors (writer FUN_1457B2B00,
gate 0x14C48F1EA) are a different build; the live(=12-23) addresses below apply.

## The 0x84 writer and its gate
`ChangePlayerHelper_Implementation` (pawn vtable+0xDF0 = 0x14581C660) sets the helper flag at
`pawn+0x1060` (= `param_1[0x20c]`) and calls the **0x84 writer `FUN_145856ce0(player, sub)`** with sub=7.
The writer is the one that emits every `0x84` actor record (subs 0-9).

Its **gate** is the first instruction:
```
if (*(byte*)0x14C67E03A == 0) return;    // the 0x84 writer is OFF unless this global byte is set
```
So **0x14C67E03A is the global "0x84 enabled" flag** (the live=12-23 equivalent of the 12-04
0x14C48F1EA). When it is 0 the writer returns immediately and HP/MP/state reach observers only by the UDP
`hp` property + 0x08/0x15 — which is exactly why no 0x84 was ever captured. (Live-verified 2026-12-26: the
byte at 0x14C67E03A reads 0x00 in the running client's session, so the writer is gated off here, matching
0x84's absence from every capture.) Additional per-call gates after
it: `pawn+0x5D & 2` (skip flag), the actor net-relevancy/flags mask `0x10200000`, a count check
(`pawn+0x142 - pawn+0xA3C >= 1`), and **the actor's `Role` must be `ROLE_Authority`** (`*(char*)(pawn+0x168)
== 3`; offset 0x168 = 360 = AActor::`Role`, the UE engine ENetRole — NOT a custom
`MMORelplicationComponet.RepType`; the mgate catalog's "replication_type == 3" gate is this engine field).

## The 0x84 record + the sub-table (field offsets)
All field names/offsets below are verified against the live `MMO_Native_Player` class layout (`param_1` is
an 8-byte-stride pointer in the decompile, so `[0x20d]` = `+0x1068`, etc.). After the gates it serializes
`[0x84][u8 sub]`, then the actor id (`pawn[0x209]` = `pawn+0x1048`, 8 bytes), then a **1-byte bool =
`(pawn+0xF10 != 0)`** — offset 0xF10 = 3856 = **`m_unitType`** (UnitType enum), i.e. "is a non-player unit",
**NOT `replication_type`** (the catalog mislabels this byte; the RepType-ish value is only the `Role` gate
above). Then the per-sub body — resolving every P9-456 record's source field:
- **sub 0 / 1 (hp):** int `pawn+0x1068` = **MaxHp** (written FIRST) + int `pawn+0x1064` = **hp** (second) →
  **max_hp before hp — catalog order CONFIRMED.**
- **sub 2 (res_hp_type):** byte `pawn+0xF00` = **m_bResHpType** (PlayerResHpType enum).
- **sub 3 / 4 (mp):** int `pawn+0x1074` = **MaxMana** (written FIRST) + int `pawn+0x1070` = **mana** (second)
  → **max before current — catalog order CONFIRMED.**
- **sub 5 (invisibility):** byte `pawn+0xEEC` = **m_bInvisibilityType**.
- **sub 6:** byte `pawn+0x1D80` (`[0x3b0]`, beyond the dumped window — unnamed).
- **sub 7 (player-helper):** byte `pawn+0x1060` = **IsPlayerHelper** — the one ChangePlayerHelper writes.
- **sub 8:** byte `pawn+0x1050` = **TeamID**.
- **sub 9:** byte `pawn+0x1051` = **AIHpTurn**.

So the P9-456 `0x84` variants are all emitted by this one writer, gated by `0x14C67E03A`, with the named
fields above. Record shape: `[0x84][u8 sub][u64 actor_id][u8 (m_unitType!=0)][body]`.

## RESOLVED — the gate is the console variable `p.SocketReplication` (default 0)
With the 12-23 auto-analysis COMPLETE (2026-12-26 fast pass; xref/instruction tables now populated),
`get_xrefs_to 0x14C67E03A` yields 3 references and settles what the gate is and what sets it:

- **`FUN_14122c540` [DATA]** — the static CVar registration:
  `RegisterConsoleVariable(&DAT_14c67e1b0 /*FAutoConsoleVariableRef*/, 0, L"p.SocketReplication",
  &DAT_14c67e03a /*backing byte*/, L"SocketReplication\n0 default")`. So **`0x14C67E03A` is the backing
  store of the console variable `p.SocketReplication`, default `0`.** It is **NOT** a login/account-settings
  field (my earlier hypothesis was wrong) — it is a developer CVar, set from console/config/`.ini`.
- **`FUN_145856ce0` [READ]** — the 0x84 writer (above); gate polarity `if (==0) return;` → the 0x84 socket
  path is **OFF while `p.SocketReplication == 0`**.
- **`FUN_14582ce80` [READ]** — a **UE property-replication snapshot** function; gate polarity is the
  opposite, `if (!=0) return;` (after one always-sent field `iRep`). It replicates the per-unit field table
  via `FUN_1433fd5f0`/`FUN_1433eafe0` keyed by field index (0x1a–0x2b): MaxHP/HP, m_bResHpType,
  m_bInvisibilityType, m_bMerchantState, TeamId, Mana/MaxMana, IsPlayerHelper, ArenaIs, m_TotalGearScore,
  AIHpTurn, m_BoxDropType, SpawnerPlayerID/PartyID/ClanID, plus a FiveClanCrystalVisability conditional —
  branching on `*(char*)(pawn+0xEE4)`.

**So `p.SocketReplication` is an A/B switch for how HP/MP/state propagate:**
- **`0` (default):** the UE **property-replication** path (`FUN_14582ce80`'s field table) is used; the 0x84
  socket writer is gated off. **This is exactly why no `0x84` was ever captured** — the default build
  propagates these fields as replicated properties, not as `0x84` packets. (Matches the live-verified read
  of `0x00` above.)
- **`≠0`:** `FUN_14582ce80` short-circuits after `iRep`, and `FUN_145856ce0` emits the `0x84` actor records
  instead. To observe `0x84` live, set `p.SocketReplication 1` in the console (dev builds) or config.

Row CLOSED: the gate, its writer, its sub-table, its live value, and now its definition + setter (a CVar,
not a login field) and the A/B semantics are all settled.
