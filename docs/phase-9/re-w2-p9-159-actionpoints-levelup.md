# RE: W2-RE4 / P9-159 — kills do NOT send SendClientActionPointsChange; level-up uses ChangePlayerLvlClinet

Offline UDP-RPC tally (scripts/pcap-rpc-tally.js) of the three official captures 2026-12-22,
-25, -26. Derived RPC counts only — no capture bytes/keys.

## W2-RE4 (G-P3-103): does a boss/monster kill grant Action Points?

**No.** `SendClientActionPointsChange` (s2c, MMO_Native_Player, NetReliable|NetClient) is
**absent (0 occurrences) in all three captures**, even though kills clearly occur:

| capture | ChangeExpClinet | ClinetDeatNotice | ChangePlayerLvlClinet | SendClientActionPointsChange |
|---|---|---|---|---|
| 2026-12-22 (drop farming) | 158 | 3 | 6 | **0** |
| 2026-12-25 | 2 | 4 | 1 | **0** |
| 2026-12-26 | 1 | 5 | 0 | **0** |

A kill grants **Exp** (`ChangeExpClinet`), **Gold** (`ChangeGoldClinetSend`) and **Skill Points**
(`SendSkillPoint`) — never **Action Points**. This matches the known client body (0x1457B1740
writes the parameter into `m_iActionPoints` +0x1230; "sent after a web shop purchase paid with
Action Points"): `SendClientActionPointsChange` is an **AP-wallet** change (shop/admin), not a
kill reward. G-P3-103 ("a kill that gives action points") is settled: **not observed; kills do not
send it.** Server: do NOT emit `SendClientActionPointsChange` on a kill.

## P9-159 (original form): is ClinetSendPlayerLevel sent at a level-up?

**No.** Level-ups did occur (`ChangePlayerLvlClinet` ×6 on 2026-12-22, ×1 on -25, plus
`ChangePlayerLevelMulticast` ×2), but `MMOPlayerState_C.ClinetSendPlayerLevel(ID, NewPlayerLvel,
NewPlayerAwakeLvel)` is **absent in every capture**. So a level-up is carried by
**`ChangePlayerLvlClinet`** (owner, the level change) + **`ChangePlayerLevelMulticast`** (nearby
observers), **not** `ClinetSendPlayerLevel`. The server's level-up path should send
`ChangePlayerLvlClinet`/`ChangePlayerLevelMulticast`; `ClinetSendPlayerLevel` stays unsent (no
capture shows it at level-up).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
