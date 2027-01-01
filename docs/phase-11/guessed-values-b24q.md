# Guessed values of Phase 11 BATCH24-Q (a game master's dungeon visit, Titan's Arena's refused skills)

Branch `phase-11/b24-gaps` (2026-12-31). Rows P11-109 and P11-101 of `open-list.md`; what the sources leave to us is
listed here (R-PROTO-10).

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| A full game master (account authority 0, held by its instance at the question) who enters a dungeon alone through the dungeon window is let into a dungeon that takes a group (`minimum_players` above 1, Dragon's Lair's 8, PN 4.0.0) as into a cave whose key is unknown: alone, free, counting no entry | `ro_game::event::dungeon::desk::door` (`judge`, the visit) | GM tooling, not a player rule: the live read of Dragon's Lair's gate and elevator (P11-109, RE 134783bb1) needs a way into zone 15500 on our server, which the group of 8 closed to the one test character; a game master in a group is one of the group | nothing official: an operator decision (the visit could become a setting) |
| A refused Titan's Arena skill (Bloodlust, the Stealth Potion) gets the area rule's refusal | `ro_game::magic::gates::titan_arena_rule` | official forum thread 20957 and PN 10.0.6 name the limits, not the answer; the castle war's refusal is the same (`docs/phase-8/guessed-values.md`) | an official recording of such a cast in the arena |
| The limit holds on the whole arena while the fight runs (its zone, `FiveClanView::is_running`), not only in or near the bases | `ro_game::event::titan_combat`, `Instance::five_clan_refuses` | the sources name the event, not a place | the same recording |
