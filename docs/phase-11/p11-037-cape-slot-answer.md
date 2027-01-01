# P11-037 (G-P2-29): the cape-slot s2c 0x29/0x02 is the answer to `ChangeCapeSkinBonusType`

Sweep C, 2026-12-29. Source: the official recording of 2026-12-26 (`official-session-20261226-021003`, build 2026-12-23,
six zone entries: Dorion twice, the easy Land of Despair, Dorion, Lunaskar, Haddar) and the official recording of 2026-12-25
(`official-20261225-180854`, four zone entries), read with the readers of `tools/monster-stats` and `tools/drop-tables`
through `.superpowers/scripts/capture-lock.sh`. Only times, counts, slot numbers and item numbers of the client's item
table are kept; no name, id or address of a player.

## The question

G-P2-29 saw the official server send an s2c 0x29/0x02 (`equip_item_visual_multicast`) for equipment slot 22 (0x16, the
cape slot, the only slot whose `cape_skin_id` the client reads) to an arriving player and to its observers a few seconds
after the arrival, with no equip request. The trigger was open: a push at the arrival, or the answer to a client UDP
appearance call (K113 Q12). RE R1 (`docs/phase-9/re-r1-p9-138-equip-visual-multicast.md`) found no TCP request that it
could answer, and the record stayed unwritten at the arrival (R-PROTO-1).

## What the recordings show

**The own player.** In each of the six zone entries of 2026-12-26 the client calls the pawn's server RPC
`ModularPlayerCharacter_C.ChangeCapeSkinBonusType` (UDP, reliable) four times: once, then three times together about one
second later (eight seconds later in the fourth entry). Each call is followed by exactly one s2c 0x29/0x02 for slot 22 on
the zone TCP link:

| Entry | Calls (s after the TCP login) | 0x29/0x02 slot 22 (s) | Delay |
|---|---|---|---|
| 1 Dorion | 17.900; 19.066 x3 | 17.935; 19.085, 19.155, 19.155 | 0.02 to 0.09 s |
| 2 Dorion | 11.524; 12.529 x3 | 11.632; 12.610, 12.674, 12.674 | 0.08 to 0.15 s |
| 3 Land of Despair (easy) | 8.714; 9.753 x3 | 8.743; 9.786, 9.860, 9.860 | 0.03 to 0.11 s |
| 4 Dorion | 17.433; 26.020 x3 | 17.548; 26.093 x3 | 0.07 to 0.12 s |
| 5 Lunaskar | 14.875; 15.896 x3 | 14.917; 15.957 x3 | 0.04 to 0.06 s |
| 6 Haddar | 21.239; 22.324 x3 | 21.274; 22.354, 22.440, 22.440 | 0.03 to 0.12 s |

24 calls, 24 answers, none without a call and no call without one. The answers name the own actor, item 0, durability 0
(the character wore no cape). The calls come in the client's appearance burst at the end of its entry, together with
`ServerHideHelmet`, `HelmetHidingEquip_Server` and `ServerhideWing`, whose mirrors (`MultiCastHideHelmet`, ...) follow on
UDP in the same way; the first call comes 0.3 to 0.4 s after the client's first c2s 0x03/0x05 and 6.7 to 15.2 s after the UDP join,
which is why it looked like a delayed arrival push.

**Observers.** Another player's answers reach every client that sees it. In the recording of 2026-12-25, 69 other players
brought slot-22 records (three on 2026-12-26), 58 of them the same group of four (one, then three about one second
later), for most of them 2.6 to 6.0 s after the observer received the player's 0x03/0x05 entry: the timing of a player
whose client just entered the zone in view and sent its entry burst. They carry the cape the player wears (item 0, or
items 810431000 to 810960000, all "Pelerin" capes of the client's `ITEMBASE`, durability 1). Most players that came into
view brought none, and a few groups came much later (13 to 182 s after the entry: another call of that client). The
record answers a client's own calls; it is not a periodic or arrival push of the server.

## Result

The cape-slot 0x29/0x02 is the server's answer to `ChangeCapeSkinBonusType`: the worn cape of slot 22, its durability
and the clan cape skin, to the caller and to every player that sees it, once per call. The record and its fields were
already implemented (the equip multicast); what was missing is this trigger. Built test-first on branch
`phase-11/sweep-c`:

- `ro_game::appearance::CAPE_SLOT` (`EquipmentType::CospTattoo`, 22) and `Mirrors::want_cape` / `cape_due`.
- `Instance::on_appearance_rpc`: an accepted `ChangeCapeSkinBonusType` asks for the answer; `show_appearances` sends it as
  `Effect::EquipmentChanged { slot: CAPE_SLOT }` (owner and observers, `Player::equipment_visual`).
- Test `ro-game` `equipment::appearance::the_capes_bonus_source_is_answered_with_the_cape_slot`.

Guessed (registered in `docs/phase-3/guessed-values.md`): the answer goes out at the pace of a mirror kind, one per
second, requests that wait answered by one (the official server answers each call at once; ours sends two or three of
the four of an entry); a request refused by P9-601 (the king's bonus of a player who is not the king, the skin's without
a clan cape skin) is answered with nothing (the recording holds only accepted values of a clanless player).

Still open, catalog only: the `source` text of `tcp:0x29:equip_item_visual_multicast` and of
`rpc:ModularPlayerCharacter_C.ChangeCapeSkinBonusType` should name this trigger; both texts are copied into the
generated code, so the change waits for a batch that runs `ro-codegen generate`.
