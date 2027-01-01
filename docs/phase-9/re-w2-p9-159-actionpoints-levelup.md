# RE: W2-RE4 / P9-159 — action points from kills (CORRECTED) + level-up uses ChangePlayerLvlClinet

> **Correction (2026-12-29).** The first version of this note used `scripts/pcap-rpc-tally.js`, whose UDP-call
> names do **not** follow the 17.0.x build layers, so it miscounted and misnamed records on these recordings
> (e.g. its "SendSkillPoint ×44" on 2026-12-26 are actually `UpdateInventoryNativeRobItemClinet`, 67 bits,
> field 177; `ChangeExpClinet` read as 1 where the real count is 23). The counts and the headline "a kill
> never sends `SendClientActionPointsChange`" were wrong for bosses and player kills. The facts below are the
> **catalog-indexed decode** (opcode tables + the recorded client's build layer) from sweep D —
> `docs/phase-11/p11-d-recordings-sweep.md` (branch `phase-11/sweep-d`, 55ba8fd61), via
> `tools/capture-inventory/capture_tally.py`. Own-character values only; no capture bytes/keys/names/other-player ids.

## W2-RE4 (G-P3-103): does a kill grant Action Points? — YES for bosses and player kills, NO for ordinary monsters

| Kill | Recording | `SendClientActionPointsChange`? |
|---|---|---|
| ordinary monsters | 2026-12-22 (325 `ChangeExpClinet`), 2026-12-26 (23 `ChangeExpClinet`) | **never** |
| Land of Despair boss, Easy (solo dungeon) | 2026-12-26 | **yes** — `NewiActionPoints` **10**, right after the boss's `DeathNotify`, `UpdateExpClinet` and `ChangeExpClinet` (+1,050,880), before `GiftWidget` (room type 4) |
| 15 players killed in event zone 18501 | 2026-12-25 | **yes, each** — values 8, 16, 24 … 120 = the **running total** (+8 per kill); each paired with `SendClinetLoyaltyChange` (+75/+76 loyalty, monthly +70). The 20 own-death loyalty changes of −30 carry no action points |

So the record **is** emitted on a boss/player kill and carries the new AP **total** (our `show_points`); ordinary
monster kills send none. Confirms K324/K327: ordinary monster = 0, solo-dungeon boss Easy = +10, player kill =
+8. `docs/phase-3/guessed-values.md` "Action points of kills" rows → observed.

A kill otherwise grants **Exp** (`ChangeExpClinet`) and **Gold** (`ChangeGoldClinetSend`). It does **not** send
`SendSkillPoint` — the old "kills grant skill points" claim was the misnamed `UpdateInventoryNativeRobItemClinet`
(loot pickups); `SendSkillPoint` occurs in **no** recording (sweep D, P11-042/059).

Client side (unchanged, static RE): `0x1457B1740` writes the parameter into `m_iActionPoints` (+0x1230). The
record thus sets the client's AP total directly — emitted by the AP-wallet path **and** by boss/player-kill
rewards (not shop/admin only, as the first version wrongly inferred from the zero count).

## P9-159: is `ClinetSendPlayerLevel` sent at a level-up? — No (unchanged)

A level-up is carried by **`ChangePlayerLvlClinet`** (owner: level, awake level, `newPoints`,
`newSkillPointFree`, the post-level counter, the next maximum), then **`ChangeExpClinet`**, then
**`ChangePlayerLevelMulticast`** (nearby observers). `MMOPlayerState_C.ClinetSendPlayerLevel(ID, NewPlayerLvel,
NewPlayerAwakeLvel)` appears in **no** recording, so it stays unsent; the server's level-up path sends
`ChangePlayerLvlClinet`/`ChangePlayerLevelMulticast`. (Sweep D P11-042 confirms the `ChangePlayerLvlClinet`
record shape.)

## Side notes from the catalog-indexed decode (sweep D)
- 2026-12-26 death in zone 3000: `ChangeExpClinet(−44,263,194)` (own counter 3,914,619,487 → 3,870,356,293).
- The dungeon ROW-Assistant stop (Land of Despair): s2c **0x83 sub 0** (`StopMode`) carrying a **message**
  (~98 bytes, 13 bytes longer than a plain stop). **Its text is masked** in the recordings (R-SEC-1/K125), so
  the wording is not recoverable from captures — only the framing (0x83 sub 0, message present). Any client
  text for it is our own `guessed` string (see P11-050 in sweep D: "stop the assistant in dungeons?").

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
