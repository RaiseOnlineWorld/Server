# Phase 2 E2E-B: zones, gates, town return, channels, GM and persistence (Task 31)

> **Accepted by the user on 2026-12-11 (K135):** E2E-B counts as completed. The user tested most steps in the E2E-A rounds and in their own play and accepts the open steps below without a separate session; the connection-loss tests stay deferred to the final phase.

Status: **partial**. Rounds 3 and 4 of E2E-A (`docs/phase-2/e2e-a.md`) already ran several E2E-B
checkpoints on the real client. The rest is one short final session (checklist at the end). The user
deferred the connection-related checks to the final phase.

Method and evidence rules are those of `docs/phase-2/e2e-a.md`: the user reports what each screen
shows; the server log and the wire log give counts, record names and ids only (K120, K125). Test
characters: DenemeRogue (character 3, nation 1, GM) and DeneWarrior (character 4, nation 2, GM).
Both are full GMs (authority 0), which matters for the chat results (client gate, round 4) and for
the non-GM refusal check below.

Brief: Task 31 (spec section 17, Phase 2 criteria 2–4). Setup: `docs/phase-2/two-pc-setup.md`. Gold
is set while the characters are offline (an online final save overwrites it). The travel window
(controller addition T31-3) is Phase 6 (K121 U-6) and is not part of this session.

## Covered by E2E-A rounds 3 and 4

| E2E-B step | Checkpoint | Evidence |
|---|---|---|
| 2 Gates | Gate Dorion → Lunaskar | Round 3b (build e1ee1991, level 80, 100 M gold): the transfer works on the real client. Round 3 first showed the silent refusal at level 1 (minimum 25), the cause of defect A7 |
| 2 Gates | A gate refused by level range | Round 4 (build b5f0c959): the refusal text (s2c 0x27/0x15, "… Min=%d / Max=%d") shows. Fix c36f362b |
| 2 Town return | Town return in Dorion | Round 3 items 6 and 7: the return works and the second request within 3.0 s is refused with the message (s2c 0x38 reason 2, window from the official session) |
| 3 Channels | Channel change ch1 → ch2 | Round 3 items 8–10: the channel changed, the client was not locked, and a change after the 30 s cooldown worked (Task 28, cooldown across reconnect) |
| 4 GM | Summon a player | Round 3 item 12 |
| 4 GM | Go to a player | Round 3 item 13 |
| 4 GM | Notice | Round 4: shown to everyone as the clan-socket banner |
| 4 GM | A GM is never pulled back by the speed check | Round 4 (K131) |
| 5 Persistence | Relog after a gate change | Round 3b: the relog returns to the same place in Lunaskar (destination persistence) |

## Open: one final user session

Everything below needs the user on the real client. Evidence is by counts as in E2E-A.

1. **Gates.** From Dorion take the gate to Protean Kingdom and to Death Valley, and from each zone
   back; PC B watches the departure and the arrival. Also Lunaskar → Dorion.
2. **Gate edge cases.** A click from too far (`click_distance` 2500 cm, guessed); the gate cost line
   in the log while the gold does not change (Phase 2 `AlwaysSucceed`, enforcement is Phase 3 per
   K129).
3. **Town return in each zone** (Lunaskar, Protean, Death Valley), as already shown in Dorion.
4. **Channels, rest of Step 3.** With 2 seats per Dorion channel: two characters fill channel 1, a
   third account goes to channel 2 (fill-first, needs a third account); channel 2 → channel 1; players
   in different channels do not see each other; the channel list and the zone name show the channel.
5. **GM, rest of Step 4.** Move to a position; disconnect the other player; a summon or go-to across
   two channels of one zone (strict transfer, no cooldown, seat needed). A non-GM account's GM attempt
   is refused (log): this needs one account at authority 1 for the session, restored to 0 after.
   Admin API `teleport` and `notice` against the running server.
6. **Persistence.** After a channel change, log out and in: the same zone, channel and position.
   Restart the server (admin `shutdown`), log in: the same.
7. **Optional chat re-test** with one non-GM viewer in the other nation (round 4 closed the chat item
   as client behaviour for a GM viewer; this would confirm it).

## Result

Not yet complete. The final session fills this section; failures go to fix rounds as in E2E-A.
