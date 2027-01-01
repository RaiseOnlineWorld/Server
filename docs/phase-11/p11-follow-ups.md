# Phase 11 follow-ups of the sweeps (2026-12-29)

Branch `phase-11/follow-ups`. The code and catalog follow-ups that sweeps A to D left for a batch that can build, and
the user's answers K409 (3) and (11). Rules: `docs/rules/code-and-architecture-rules.md`; decisions K363, K398 (1),
K409. Nothing here was built or run with cargo; the batch runs `ro-codegen generate` (catalog changed).

## 1. A room's zone name (K409 (11))

The official room servers name themselves `<name>-<zone>` in the 0x35 `zone_name` and in `SetZoneName`:
"LandOfDespair-15000" (recording of 2026-12-26) and "SnowWar-18501" (recording of 2026-12-25;
`docs/phase-11/re-p11-b-official-zone-levels.md` section 4). Ours sent "Land of Despair 1" and "SnowWar 1".

- The room marker is the player's room seat (`Player::room`): only a member of a room is admitted to a room's
  instance, so the burst context needs no new field.
- `world::room_name`: the zone name in one word (each word begun with a capital, the blanks dropped), "-", the zone
  number. It gives both observed names from our content names ("Land of Despair", "SnowWar"). That the official
  name part is the `EGameLevelNameGroup` spelling is an inference from two samples; the one-word rule is
  `guessed` for the other rooms (e.g. "Kaleb'sDungeon" against the enum's `KalebDungeon`), registered.
- `Player::wire_zone_name` feeds 0x35, `SetZoneName` and the zone-entry line (the line follows `SetZoneName`, as on
  a channel; `guessed` for a room).

## 2. The ROW Assistant in a dungeon (K409 (3), P11-050)

Land of Despair, 2026-12-26 (`docs/phase-11/p11-d-recordings-sweep.md`): a start was answered by s2c 0x83 start
true and `ChangePlayerHelper(true)`, then at once by 0x83 `StopMode` with a message and `ChangePlayerHelper(false)`.
Ours now does the same for every zone whose `room_type` is `Dungeon` (`helper::rules::stops_at_once`); the text
"ROWA cannot be used in dungeons." is ours. The server's stop holds no later start back.

## 3. A chest request for an item that is no chest (P11-053)

The official server answered `Server_ExchangeItemRun` on an equipment piece with `ResultCode` 4 (2026-12-25). New
catalog fact `udp.exchange_item.result.not_a_chest` (4, observed); `TxnError::NotAChest` and
`ChestResult::NotAChest` carry it. A slot that holds another item than the one named stays 3.

## 4. `ServerSetSpectatorLocation` reopened (K398 (1))

`compare_catalog.py` section F over the tallies of the six 17.0.x sessions lists it once each at a zone join on
2026-12-25 18:12:31 and 19:04:32 and 2026-12-26 02:17:36, never answered; no other row is in section F.
`compare_catalog.py --reopen` took the K363 refusal off (phase 10). The session now reads and checks the call and
takes it with nothing to do: no answer, no change, no refusal count, no violation (a body that does not decode is a
`malformed_packet` violation). `docs/phase-8/refusals.md` notes the reopening.

## 5. Catalog texts

- `tcp:0x29:equip_item_visual_multicast` and `rpc:ModularPlayerCharacter_C.ChangeCapeSkinBonusType`: the cape-slot
  record answers the call (sweep C, `docs/phase-11/p11-037-cape-slot-answer.md`).
- `ServerPlayerRocoItem.ItemNum`: the coin's item number, observed 2026-12-19 (own client; P11-062).
- `SendMyInfo`, `SendSkillPoint`: not sent after a single point nor at a level-up; presets and resets still send them
  (K409 (1)).
- 0x35 `zone_name`, `SetZoneName.ZoneName`, the zone-entry line: the room form.

## 6. The market (sweep A, P11-029 and P11-055)

**`GameShopTax` of a room.** Sweep A saw 3.0 in Land of Despair. Read again here with sweep A's reader of the
`SocialGameState_C` property tapes over two recordings (through `capture-lock.sh`):

| Recording | Zone session | `GameShopTax` | `GameAHTax` |
|---|---|---|---|
| 2026-12-26 02:10 | Dorion (02:15) | 2.0 | ten numbers, 3.0 but the sixth 0.0 |
| 2026-12-26 02:10 | Land of Despair 15000 (02:17) | **3.0** | unchanged |
| 2026-12-26 02:10 | the next zone (02:27) | 2.0 | unchanged |
| 2026-12-25 18:51 | Dorion (19:01) | 2.0 | the same ten |
| 2026-12-25 18:51 | Snowball War 18501 (19:04) | **3.0** | unchanged |

So both recorded room servers replicate 3.0, every other zone server 2.0. New mechanic setting
`MarketRoomMerchantTaxPercent` 3 (observed, content 0990); `ZoneSetup::room_market_taxes`, called by the room
spawner. The tax a sale at a hired merchant pays stays `MarketMerchantTaxPercent` (a room has no hired merchant).

**The seller's time on the auction socket.** The official seller entry's `UnixTime` moved to the second of a
purchase (recording of 2026-12-10); ours carried the oldest order. `Merchant::since` of the marketplace orders is now
the later of the newest order and the last deal (`Shelf::last_sold_at`, `last_filled_at`, in memory). The newest
order without a sale, the buy orders and the time after the market reads a character again are `guessed`,
registered.

## 7. Left

- The official source of a room's name part (RE: does the server take the `EGameLevelNameGroup` name?).
- The official text of the dungeon stop of the assistant (masked in the recording), and whether observers get
  `ChangePlayerHelper`.
- A seller entry before any sale, and after a new order, to settle the fallback of `UnixTime`.
