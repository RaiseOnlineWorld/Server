# P9-143 — SnowWar / Deathmatch flags in s2c zone-TCP 0x35 `zone_info` (2026-12-28)

Decoding three fields of the s2c zone-TCP opcode **0x35 `zone_info`** from the official captures:
`is_death_match_mode_active`, `is_snow_war_mode_active`, `death_match_preset_event_id`. Static capture
analysis only (no live client / no Ghidra). Field layout from
`catalog/tcp/opcodes/login.toml` id = 0x35.

## Method
- Decoder: `C:/riseonlinepoc/scripts/decode-official-session.js` (zone-TCP custom-XOR mixer; per-session
  nonce auto-derived from each stream's s2c 0x78 `login_sub_tunnel`). It decrypts every frame and writes
  `logs/decoded/*-s2c.jsonl`.
- Parser (scratchpad): walks the decrypted 0x35 payload field-by-field per the catalog layout.
- **Wire detail:** 0x35 carries a `sub_id = 0x01` byte on the wire (byte[1]) before the field body;
  the catalog lists it as `sub_id` but not as a payload field, so the parser skips `op` + `sub` then
  reads `zone_type, zone_flags, tariff, min_level, max_level, zone_number, general_chat_id,
  trade_chat_id, zone_name(u16+ansi), loyalty_source, loyalty_target,` the 17 bool/byte flags,
  `social/auction/clans socket URLs (u16+ansi each),` then the tail block
  `is_death_match_mode_active(u8), death_match_preset_event_id(i32), is_global_server(u8),
  is_castle_defense_war_active(u8), death_match_class_restriction(i32), npc_family180_hostile(u8),
  anim_break_min_montage_percent(f32), castle_war_owner_alliance_only(u8), is_snow_war_mode_active(u8)`.
- **Alignment proof:** every record decodes `anim_break_min_montage_percent` == **30.0** exactly (the
  catalog's documented tuning constant), `zone_number` matches the zone name, and `zone_type/flags` are
  sane — so the tail block (including the three target fields) is correctly aligned.
- **Build-17 catalog note (minor):** the frame does **not** end after the catalog's 4 `trailing_zeros`.
  Observed tail is **8 bytes** = `00 00 00 00` (the documented zeros) followed by an undocumented
  `i32 = 1` (`01 00 00 00`), identical in every zone sampled. The three target fields sit *before* this
  tail and are unaffected; the catalog's `trailing_zeros` block should be extended / a trailing field
  added for the current build. (Raw bytes withheld per leak rules.)

## Captures used
- `official-20261225-180854_00001_20261225180855.pcapng` (18:08 session) — normal zones only, **no event
  running**.
- `official-drops-20261225-185119_00001_20261225185134.pcapng` (18:51 session) — **contains SnowWar 18501**.
- `official-session-20261226-021003_00001_20261226021008.pcapng` (02:10 session) — adds an idle event zone.

## Observed 0x35 records (OBSERVED values, cited by capture + frame + tcp.stream)

| Zone # | Zone name | Capture (session) | frame / tcp.stream | `is_death_match_mode_active` | `death_match_preset_event_id` | `is_snow_war_mode_active` | `death_match_class_restriction` |
|---|---|---|---|---|---|---|---|
| **18501** | SnowWar-18501 | drops 18:51 | frame 92331 / stream 291 | **0** | **3** | **1** | 0 |
| 1002 | Protean Kingdom 3 | drops 18:51 | frame 75613 / stream 270 | 0 | 1 | 0 | 0 |
| 7000 | Dorion 1 | 18:08 | frame 65483 / stream 220 | 0 | 1 | 0 | 0 |
| 6000 | Death Valley 1 | 18:08 | frame 10152 / stream 128 | 0 | 1 | 0 | 0 |
| 2000 | Lunaskar Kingdom 1 | 18:08 | frame 169244 / stream 333 | 0 | 1 | 0 | 0 |
| 15000 | LandOfDespair-15000 | 02:10 | frame 14454 / stream 245 | 0 | 1 | 0 | 0 |

(02:10 also carried Dorion 7000 / stream 223 and Haddar Lighlands 3000 / stream 321 — both
`dm=0, preset=1, snow=0`, same as every other normal zone.)

## Answers

### 1. Zone 18501 "SnowWar" — expected snow war ON, preset 3 → **CONFIRMED**
- `is_snow_war_mode_active = 1` ✓
- `death_match_preset_event_id = 3` ✓
- `is_death_match_mode_active = 0` — SnowWar is driven by the **snow-war** flag, not the deathmatch flag.
  (Per catalog `FUN_145764170 @0x1457642CF`, the preset id selects `DeathMatchCharacterData` rows when
  *either* deathmatch **or** snow-war mode is active, so preset = 3 is the snow-war class-loadout set.)
- `death_match_class_restriction = 0` (any class).

### 2. Zone 18000 Deathmatch — expected death match ON, preset 1 (or 2 at 17:00/level-65) → **NOT IN ANY CAPTURE**
- No zone-18000 0x35 exists in any available capture. Zone 18000 would be served on TCP port **38000**
  (zone + 20000); that port has **0 frames** in all five official captures checked
  (`official-20261225-180854`, `official-drops-20261225-185119`, `official-session-20261226-021003`,
  `official-backup-20261226-021055`, `official-session-cont-20261226-024001`). The 18501 SnowWar room was
  captured; no Deathmatch room was. **The Deathmatch expectation (dm ON, preset 1/2) cannot be
  confirmed or corrected from these captures — not guessed here.**
- Note: `is_death_match_mode_active = 0` in every captured 0x35 (no deathmatch observed anywhere), so a
  live dm-ON sample is still outstanding.

### 3. Per-zone-only vs every-zone-while-event-runs → flags are **per zone-server, carried only in that server's own 0x35** (OBSERVED), with a timing caveat

- The flags are set **only** on the dedicated SnowWar event-room zone-server's 0x35 (zone 18501,
  value `snow_war = 1`). **Every** normal-zone 0x35 sampled — Dorion 7000, Death Valley 6000,
  Lunaskar 2000, Haddar 3000, Protean 1002, and even the idle event zone LandOfDespair-15000 — sends
  `snow_war = 0` and `dm = 0`.
- **Architecture backing this:** per the catalog, the field source is a per-process global singleton
  (`MMOServerGlobalSetting::IsSnowWarModeActive`, image-relative global `0x14C48DF8C`; deathmatch at
  `0x14C48DF85`), and each zone runs as its **own** zone-server process. In the captures the SnowWar
  room is served by a **different** zone-server (own IP + port 38501) than the normal town zones (their
  own IPs/ports). So "server-wide" in the field's name means *within one zone-server process*; it is
  **not** a realm-wide broadcast that lights up on every zone's 0x35. Only the dedicated event-instance
  process has it set.
- Corroborating per-server config: `death_match_preset_event_id` is sent **always** (not only during an
  event) and differs **per server** — `3` on the SnowWar server, `1` (default) on every normal-zone
  server. That is a per-zone-server configuration value, consistent with the flags being per-server too.
- **Timing caveat (honest limit):** in the drops capture the Protean-town connection (zone 1002) was live
  **616.7 s – 762.1 s** and the SnowWar connection **764.6 s – 1705.2 s** — they do **not overlap**
  (player left town, then entered the SnowWar room). So no *normal-zone* 0x35 was captured while a
  snow-war/deathmatch event was confirmed running concurrently on another server. The capture therefore
  proves the flag is carried in the event room's own 0x35 and is absent from all non-event 0x35, but it
  does **not** by itself prove a town server would still send `snow_war = 0` at the exact instant the
  event ran elsewhere. The architecture (per-process global + dedicated event server + per-server
  `preset_event_id`) is what makes "per zone-server, event room only" the sound conclusion.

## Bottom line
- **18501 SnowWar:** `is_snow_war_mode_active = 1`, `death_match_preset_event_id = 3`,
  `is_death_match_mode_active = 0`. Confirmed vs expectation.
- **18000 Deathmatch:** not present in any available capture — not confirmed, not corrected (no port-38000
  traffic anywhere).
- **Per-zone vs global:** the flags appear **only in the event room's own zone 0x35** (its dedicated
  zone-server process); all other zones send `0`. They are per-zone-server, not a single realm-wide value
  — subject to the no-concurrent-sample timing caveat above.

## Leak-check
No IPv4 address, no IP+port pair, no character name, no cipher key/nonce value, no JWT/session token, and
no raw capture bytes are included; only zone numbers, zone names (game data), the three flag/preset field
values, frame numbers, tcp.stream ids, and image-relative handler/global addresses.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
