# Batch 1j — mount/dismount (P9-180/R11) + death-with-buffs (P9-136/193) (2026-12-25, updated 2026-12-26 K352)

Behaviour settled by the user from official play (K352, peer ref ced3160c2). Wire carriers decoded with
ro-pcap `walk-tcp` on the field-decodable captures (session-1, official-drop-all-MERGED) + the 17.0.1
catalog. No ids/names/IPs.

## Behaviour (K352 — settled from play)
- **Mount (P9-180 / R11): a hit does NOT dismount.** In one of the user's captures they were hit while
  mounted and stayed mounted. A **mounted player cannot attack.** So P9-180 needs no capture for the
  behaviour — resolved.
- **Death (P9-136 / P9-193): every skill buff and debuff ends on death**; **scroll/potion, premium and
  event buffs continue** after the respawn.

## Wire carriers (decoded)
- **Buff end = s2c `0x11 buff_end`** `{ slot_flag: u8, skill: u32 (a MAGIC table number), buff_type: u8 }`
  (ro-pcap label `bp_u8_u32_u8_update`). Catalog evidence (official 2026-12-12 session): a c2s `0x22`
  buff-cancel `[0x22][u32 skill]` is answered ~0.02-0.03 s later by s2c `0x11` buff end with **slot_flag 4**
  carrying the same skill + its buff type, plus a s2c `0x13/0x02` stat snapshot. 0x11 is present in
  official-drop-all-MERGED (20× across the capture) — all from **cancels/expiries** (the player never
  dies there), not a death batch.
- **Actor state** (sit/stand/stance) = s2c `0x18 actor_state_flag_broadcast {state_flag 0..3, actor_id}`
  with bare c2s `0x18/0x00,/0x01` toggles (+`0x18/0x03 stand_up`); there is **no mount state flag** (the
  player is on foot in every decodable capture, consistent with "mounted can't attack" → no combat while
  mounted). Buff/debuff/CC application = s2c `0x23 magic_type4_damage {actor_id, skill_id, kind, stun,
  speed, duration_ms}`; kills = s2c `0x14 actor_skill_effect`.

## Still open (P9-136/193 wire)
Only the **death batch** of 0x11 buff-ends: at a player's death, which `0x11 buff_end` records the server
emits (one per ending skill buff/debuff, per K352), the **slot_flag** it uses at death (vs. 4 for a manual
cancel), and the ordering/timing relative to the death notice. Not in the farming captures (no
player-death-while-buffed moment). Needs a login-anchored capture of the player dying with active skill
buffs; then decode the 0x11 run right after the death.

## Mount-hit capture dating
The peer asked for the date of the capture where the player was hit while mounted. The field-decodable
captures (session-1, drop-MERGED) show the player on foot, so the mount-hit moment is in an **older
count-only capture** (20261210 / 20261212 / drop-20261222 do not field-decode — no login nonce). Count-only
data cannot show "mounted + hit", so the capture cannot be field-identified/dated from here; it needs the
user's own note of which session it was.

## Status
P9-180 (mount dismount-on-hit): **resolved** (K352 — no dismount; mounted can't attack). P9-136/193: behaviour
resolved (K352); buff-end carrier = s2c `0x11 buff_end {slot_flag, skill, type}`; the exact death batch
(records + slot_flag + timing) is the only remaining piece and needs a player-death-while-buffed capture.
