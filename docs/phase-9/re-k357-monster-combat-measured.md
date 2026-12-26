# K357 — per-monster measured combat values (official 17.0.1 captures, 2026-12-26)

Measured monster combat data extracted from three official-server zone captures (2026-12-25 session-1
+ 2026-12-26 primary + drop-all-MERGED), aggregated. Produced by the peer's `tools/monster-stats`
pipeline run against the SpawnSSid-aware ro-pcap; the content reference (level/base stats) is the
read-only `content.npc_stat` server DB. CSVs in `docs/phase-9/k357-data/`.

## Method
- `recording.py` parses each pcap with its own `zone_udp` reader (decodes actor spawns incl. **SpawnSSid =
  MonsterInfoDb row key = npc_id**, and the actor IRep), builds per-session actor/hp/event tables.
- `fights.py` correlates player↔monster HP deltas: LAG window 0.2–1.3 s (≤1.6 s), excludes regen/heal and
  multi-attacker windows, single-candidate attribution (else dropped), per-monster hits/misses.
- `content.py` exports the server reference (312 monsters, 1006 spawns, class coefficients) read-only via
  `RO_DB_URL`; monster **level + maximum_health come from the server spawn entry** (not the wire — not in
  MonsterInfoDb/NPC_C/InitNpcClinet/spawn CSVs), while **damage/defense/attack_delay are measured from the
  observed fights**.

## Files (`k357-data/`)
- **k357-monster-values.csv** — `npc_id, column, value, low, high, observations, confidence, basis,
  capture_dates, builds, difficulty`. 286 rows / 59 monsters. `column` ∈ {level, maximum_health,
  maximum_mana (all 59, from spawn entry), damage (27), defense (32), attack_delay (18),
  poison_resistance (32)}. `basis` states whether each value was read from the server or measured.
- **k357-monster-skills.csv** — monster skills seen used on the player: `npc_id, skill_id, kind, trigger,
  hp_percent*, times_seen, chance_percent, first_damage, tick_damage, …, difficulty` (11 rows; e.g. the
  Mountain Harpie / curse-swing casts).
- **k357-monsters-seen.csv** — measured vs content-DB per monster: `monster_id, name, level, hp, mp, seen,
  map, build, capture_dates, …, our_level, our_hp, our_mp, our_status, difficulty`. `our_*` = the content
  DB's value; `our_status` observed = the capture confirmed it, guessed = DB value not seen in capture.
- **k357-coverage.csv** — per monster, which dimensions are measured vs `missing` (many open-world monsters
  have `attack`/`defence` missing — too few full fights in these captures).

## difficulty column
Derived from the monster's map: **easy** = `L_SoloDungeon` (Land of Despair solo dungeon, 9 monsters),
**conquest** = `L_IsleOfConquest_Revize` (5), **field** = open-world (Haddar Highlands / Lunaskar / Dorion,
45). Monster-values/monster-skills join npc_id→map via monsters-seen (a monster appears in one map here).

## Caveats / gaps
- **level is server-only** — reported from `content.npc_stat`; a monster with no `content.npc_stat` row
  (town NPCs, some bosses) has no level here. Not derivable from the client or the wire.
- **No direct damage wire field** — per-hit damage = target HP delta (the pipeline's whole premise); damage
  columns exist only where enough clean single-attacker fights were observed (coverage.csv shows `missing`).
## Player stats (k357-player-stats.csv)
Own-character stats extracted from the zone-TCP **0x13/0x02 `char_state_attr_delta`** records (the stat
panel the server pushes to the owning client — no id, stream-owner-implicit, so it is own-char-only;
verified: one `str_stats` per capture-character). One row per distinct stat state ("per change", deduped on
the full stat set excluding the flapping `max_weight`), with capture_date / build / difficulty.
- Columns: attack (`total_atack_power`), defence (`total_defanse`), max_hp, max_mana, the five base stats +
  their item bonuses (str/sta/dex/int/cha), resistances, ap/ac/hp/mp/exp/noah/np bonuses, max_weight,
  total_gear_score.
- **class** is inferred from the dominant invested base stat (STR→warrior, DEX→rogue, INT→mage/priest) —
  the `total_physical_attack_for_<class>` fields are gear bonuses, 0 in most states, so not a class signal.
- **level is NOT in this opcode** — it rides the self-spawn (`0x03/0x01 actor_spawn_self_full`), which
  ro-pcap withholds because it names the player; so level cannot go into a leak-safe CSV from the capture
  (it is on the account/char side). Left as a marker in the column.
- Content of these captures: a **255-STR warrior** (2026-12-25 + 2026-12-26 primary, 13 states) and a
  **DEX rogue alt** (2026-12-26 drop capture, 150 states — a buff/gear-heavy grind, attack swinging 3→269
  with pots/buffs and leveling). The fit's player side can use attack/defence directly (more direct than
  level).
