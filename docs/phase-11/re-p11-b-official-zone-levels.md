# P11 sweep B: zone levels, room zone numbers and 0x35 values from the official recordings (2026-12-29)

Rows: P11-054 (levels of 15000 and 15500), P11-039 / P11-063 (G-P8-19: zones beyond the four, the live level per zone,
the 0x35 values), P11-031 (event zone numbers). Static reading of the official recordings already on disk; no new
recording, no live client. Rules: `docs/rules/code-and-architecture-rules.md`; decisions K220 (2), K316, K349, K399 (1).

## 1. Method

- **Level of a zone:** the LevelName of the s2c `NMT_Welcome` at the start of each zone UDP session (the
  control-channel reader of `tools/drop-tables/zone_udp.py`, which already keeps it as `Session.map`; read with the
  full package path). One zone server is one UDP endpoint, so each session names the server's port (= zone number)
  and the level the server loads.
- **0x35 values:** the s2c `0x35/0x01 zone_info` of each zone TCP stream, read field by field with the catalog layout
  (`catalog/tcp/opcodes/login.toml`, id 0x35) from the zone streams the P9-143 pass had already deciphered
  (`docs/phase-9/re-p9-143-snowwar-deathmatch-0x35.md`). Each record reads to its last byte with
  `anim_break_min_montage_percent` = 30.0 and the trailing 0 / 1 words, so the layout holds on 17.0.1.
- Every recording was read through `.superpowers/scripts/capture-lock.sh`. Only game values are written here: no
  address, name, id or byte of a recording.

## 2. The level each official zone server loads

| Zone (port) | Level (NMT_Welcome) | Recordings (client) |
|---|---|---|
| 7000, 7001, 7003 Dorion | `/Game/Maps/Dorion/L_Dorion` | every session 2026-12-06 to 2026-12-26 |
| 2000 Lunaskar | `/Game/Maps/LunaskarKingdom/L_LunaskarKingdom` until 2026-12-12; `/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew` on 2026-12-25 and 2026-12-26 | 17.0.1 for the renewed level |
| 3000 Haddar | `/Game/Maps/HaddarLighlands/L_HaddarLighlands` on 2026-12-12; `/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew` on 2026-12-26 | 17.0.1 for the renewed level |
| 1000, 1002 Protean | `/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew` | 2026-12-22 (17.0.0), 2026-12-25 (17.0.1) |
| 6000 Death Valley | `/Game/Maps/DeathValley/L_IsleOfConquest_Revize` | 2026-12-06, 2026-12-25 |
| **15000 Land of Despair** | **`/Game/Maps/L_SoloDungeon`** | 2026-12-26 02:17, a 620 s session (17.0.1) |
| **18501 SnowWar** | **`/Game/Maps/Deathmatch/MAP/L_SnowBall`** | 2026-12-25 19:04, a 941 s session (17.0.1) |

No recording holds a zone server of 15500, 18000, 5000 (castle war), 4000, 5500, 10000 to 13000 or of any
provisional number.

**P11-054:** the official server runs Land of Despair on `L_SoloDungeon`, the level K316 had guessed (content 0550).
Content 0940 sets that `content.zone_map` row to `observed`, and `ro_game::event::dungeon::desk` moves 15000 from
`ON_A_GUESSED_LEVEL` to `ON_THEIR_OWN_LEVEL`. Dragon's Lair (15500) stays on its guessed `L_ClanDungeon`.

## 3. The 0x35 records against the content

Fields not named are equal to the content row. Values of 17.0.1 (recordings of 2026-12-25 and 2026-12-26).

| Zone (record) | Agrees | Differs from the content |
|---|---|---|
| 7000 "Dorion 1" | every field | none |
| 2000 "Lunaskar Kingdom 1" | every field | none |
| 6000 "Death Valley 1" | every field | none |
| 3000 "Haddar Lighlands 1" | every field (content 0110) | none |
| 1002 "Protean Kingdom 3" (channel 3 of 1000) | chat ids follow the channel, loyalty 50 / -50, monthly loyalty, own nation trade, merchants, blink | `max_level` 85 (content 83), `attack_other_nation` 0 (content 1), `pk_zone` 0 (content 1) |
| 15000 "LandOfDespair-15000" | levels from 1, chat ids 0, loyalty 0, every other flag | `max_level` 85 (content 83), `trade_same_nation` 0 (content 1), `trade_player_merchant` 0 (content 1), `talk_same_nation` 1 (content 0), `war_zone` 1 (content 0), `pk_zone` 1 (content 0) |
| 18501 "SnowWar-18501" | P9-143: snow war 1, preset 3, death match 0, class restriction 0 | the rest is not decoded: the s2c stream of that server was not kept by the P9-143 pass, and `ro-pcap walk-tcp` withholds the record (the catalog marks it as naming a player) |

The Protean row came from the zone info of the old level `L_ProteanKingdom`; the Land of Despair row from the class
default of `ChatArea_Base_C` (no level was found then). A channel's 0x35 is its zone's but for the number and the name
(Dorion 7001, official session 2), so channel 3 speaks for zone 1000. Content 0940 writes the nine differing values
and marks both rows `observed`.

## 4. A room's zone name on the wire (code finding, not built)

The official room servers name themselves `<name>-<zone>`: 0x35 `zone_name` and `SetZoneName` carry
"LandOfDespair-15000" and "SnowWar-18501" (two rooms, two recordings). The name part matches the
`EGameLevelNameGroup` spelling (`LandOfDespair` 47, `SnowWar` 65), not the display name; that it comes from that enum
is an inference (two samples), to confirm by RE before it is coded.

Our server runs every room instance as channel 1 (`ro-server` `rooms.rs` `ROOM_CHANNEL`), so 0x35 already carries
the zone's own number and its chat ids (0 for 15000), as the official one does. The name differs: 0x35 says
"<zone_name> 1" (`world::channel_name`) and the room's `ChannelEntry` (which `SetZoneName` takes) carries the bare
`zone_name`. The change needs a room marker in the burst context (`InstanceDef` has none: 35 literal sites) and the
zone name of 15000 as `LandOfDespair`, so it is left to a batch that can build: rule "a room zone's 0x35 `zone_name`
and `SetZoneName` name are `<name>-<zone number>`", observed 2026-12-25 and 2026-12-26.

## 5. The death match zone (P11-031)

No death match room is in any recording: no zone server on 18000 (UDP) or 38000 (TCP) in the five official
recordings of 2026-12-25 and 2026-12-26 (P9-143) nor in the older ones (section 2). The `Update_DM_LeaderBoard`
traffic of 2026-12-25 (471 calls, 19:05 to 19:19) runs inside the SnowWar session (19:04:19 to 19:19:59): the
Snowball War uses the death match leaderboard (preset 3). So the open-list note "death match recorded 2026-12-25" was
the Snowball War room. The death match zone stays 18000, the `MapPort` of the client's `DeathMatch` row, `guessed`
until a recording of a death match entry.

## 6. Still open, with the steps

- **15500 Dragon's Lair:** enter it on the official server with the two recorders running (recording workflow);
  read the NMT_Welcome of the UDP 15500 session as in section 1.
- **18000 death match, 5000 castle war, 10000 to 13000, 5500, 4000, -1 to -5:** an official entry into each; the
  same two reads (level, 0x35). Add them to `NEXT-RECORDING.md`.
- **18501's full 0x35:** decipher the TCP 38501 stream of `official-drops-20261225-185119` (stream 291, frame 92331)
  with the P9-143 decoder, or let `ro-pcap walk-tcp` print the record without its name field; then compare as in
  section 3 (its content row is a copy of 18000's, guessed).
- **The room name of section 4:** a code change for a building batch.
