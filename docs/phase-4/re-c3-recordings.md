# C3: what the official 17.0.0 recordings show (build 2026-12-17)

Written 2026-12-23 from the official recordings (C3 of the RE queue); the catalog layers of 2026-12-04 and 2026-12-17 take these values. Counts, lengths and frame kinds only: no text, id, name or address of a player or account was printed or written. The login tail was never printed or saved: only its length and the number of distinct values (compared as hashes in memory).

## Sources

| Recording | Read | Zone TCP connections |
|---|---|---|
| `official-drop-20261222_00001_20261222183814.pcapng` (18:38 to 20:06) | yes | 5, port 27000 |
| `official-drop-all-MERGED.pcapng` (20:09 to 22:03, the two `official-drop-all` files) | yes | 3, ports 27000, 21000, 21002 |
| `official-drop-backup-20261222_00001_20261222211439.pcapng` | no zone connection readable: it starts inside the connections, without their nonce frame, so no record can be deciphered | 0 |
| `official-drop-udp-*`, `official-drop-udpmine-*` | UDP only | - |

No 17.0.0 recording newer than 2026-12-22 is in the prototype's `captures/`. For comparison (point 4) the two official sessions of 2026-12-12 (client 2026-12-04) were read the same way.

Method: one Python process per run through `capture-lock.sh`, the readers of `tools/drop-tables` (branch `phase-8/t28a-evidence`) and the record layouts of branch `phase-4/build-17-login` (`fad1aeab2`), which include `is_clan_premium`, `trailing_null`, `trailing_zeros` and `login_tail`. A record counts only when its layout reads it to the last byte; every s2c record of the recordings did.

## 1. The byte `is_clan_premium` (s2c 0x03/0x01 short own spawn, s2c 0x03/0x06 entries)

"In a clan" means `player_clan_id` is neither 0 nor 0xFFFFFFFF; every such entry also carries a clan name, no other does.

| Record | Value | In a clan | Records | Distinct characters |
|---|---|---|---|---|
| own spawn 0x03/0x01 | 0 | no | 6 | 1 |
| remote list 0x03/0x06 | 0 | no | 238 | 120 |
| remote list 0x03/0x06 | 0 | yes | 171 | 112 |
| remote list 0x03/0x06 | 1 | yes | 3 | 3 |

- Only the values 0 and 1 occur.
- **1 only for characters in a clan**: 3 characters of 2 clans (1 and 2 members seen). No character outside a clan has 1.
- **Per clan, one value**: 98 clans seen, 0 with both values. In each of the two clans with 1, every member seen has 1. That fits a flag of the clan, not of the character.
- Own character: 1 character in all 6 logins, in no clan, value 0, although it played with premium (K238): the byte is not the player's own premium.
- Whether those two clans had Clan Premium active is not known from the recording. A clan with and without it, recorded with the clan window open, would prove the name.

## 2. Trailing bytes of s2c 0x01 and s2c 0x35/0x01

| Record | Records | Length | Trailing bytes |
|---|---|---|---|
| s2c 0x01 `login_result` | 6 | 40 in all 6 (39 with client 2026-12-04) | 1 byte, `00` in all 6 |
| s2c 0x35/0x01 `zone_info` | 6 | 202 (4), 211 (2) | 4 bytes, `00 00 00 00` in all 6 |

Every one of the 12 records reads to its end with these bytes. Never seen: a refused login, or a zone with other values (all 6 zone infos are of three zones: port 27000 four times, 21000, 21002).

## 3. The tail of the login request (c2s 0x01)

| | Logins |
|---|---|
| Recorded logins of the 17.0.0 client | 8 (5 and 3) |
| After the text: 4 zero bytes and nothing more | 3 (all three before 19:00 in the first recording) |
| After the text: 4 zero bytes and 4 more | 5 (the two later logins of the first recording and all three of the second) |
| Distinct values of the 4 bytes | **1**: the same 4 bytes in all 5, in both recordings |
| The 4 zero bytes | zero in all 8 |

So the tail is either absent or 4 bytes long, never another length. Its value did not change over 5 logins on two recordings 1.5 hours apart, so it is no counter, time or per-session nonce; whether it depends on the account, the machine or the client is not known. As the catalog already does (`secret = true`), it stays unprinted.

## 4. Frame kinds of the 45 s2c records of `catalog/builds/2026-12-17/tcp/frame_types.toml`

`compressed` in the layer means: zlib envelope when the payload has at least `tcp.zlib.server_send_min_body` = 101 bytes, else a cipher frame. Every zlib envelope seen came in a plain frame.

| Record | Layer value | Seen in 17.0.0 (frames) | Sizes (compressed records) | Result |
|---|---|---|---|---|
| `0x01` login_result | cipher | cipher 6 | - | agrees |
| `0x02/0x02` position_smoothsync_broadcast | plain | plain 209042 | - | agrees |
| `0x03/0x01` actor_spawn_self_compact | compressed | cipher 6 | cipher 51..51 bytes | agrees |
| `0x03/0x01` actor_spawn_self_full | compressed | zlib envelope (plain frame) 6 | zlib 4374..4374 bytes | agrees |
| `0x03/0x05` actor_spawn_full_list | compressed | cipher 808, zlib envelope (plain frame) 285 | cipher 38..70 bytes; zlib 102..43856 bytes | agrees |
| `0x03/0x06` actor_spawn_compact_remote_list | compressed | cipher 1056, zlib envelope (plain frame) 37 | cipher 6..88 bytes; zlib 125..724 bytes | agrees |
| `0x04` zlib_envelope_s2c | plain | plain 332 (the envelopes of the compressed records below) | - | agrees |
| `0x05` actor_init_transform | plain | plain 93 | - | agrees |
| `0x06` player_attack_event | plain | plain 527 | - | agrees |
| `0x08/0x00` party_member_hp_update | plain | plain 1385 | - | agrees |
| `0x08/0x01` party_member_mp_update | plain | plain 919 | - | agrees |
| `0x08/0x03` party_member_status_update | plain | plain 42 | - | agrees |
| `0x09` actor_state_delta | plain | plain 34 | - | agrees |
| `0x10` stealth_skill_notice | plain | - | - | not in the recordings |
| `0x11` bp_u8_u32_u8_update | plain | cipher 50 | - | **differs** |
| `0x12` item_weight_update | cipher | cipher 530 | - | agrees |
| `0x13/0x02` char_state_attr_delta | cipher | cipher 433 | - | agrees |
| `0x14` actor_skill_effect | plain | plain 2740 | - | agrees |
| `0x15/0x02` name_message_hp_2 | plain | cipher 3126 | - | **differs** |
| `0x16` skill_lock_removed_broadcast | plain | plain 242 | - | agrees |
| `0x18` actor_state_flag_broadcast | plain | plain 3418 | - | agrees |
| `0x19` skill_cast_phase_broadcast | plain | plain 5480 | - | agrees |
| `0x20` magic_attack_result | cipher | cipher 1596 | - | agrees |
| `0x21` magic_attack_arrow_apply | plain | plain 2041 | - | agrees |
| `0x23` magic_type4_damage | plain | plain 194 | - | agrees |
| `0x24` actor_max_walk_speed_set | plain | - | - | not in the recordings |
| `0x25/0x01` magic_type3_time_damage_self | cipher | cipher 4 | - | agrees |
| `0x26` ai_play_montage | plain | plain 1256 | - | agrees |
| `0x27/0x15` write_log_from_server | cipher | cipher 85 | - | agrees |
| `0x27/0x29` chat_item_link | cipher | - | - | not in the recordings |
| `0x29/0x01` equip_item_result | cipher | cipher 19 | - | agrees |
| `0x29/0x02` equip_item_visual_multicast | plain | plain 175 | - | agrees |
| `0x29/0x03` unequip_item_result | cipher | cipher 4 | - | agrees |
| `0x30/0x00` inventory_refresh | cipher | - | - | not in the recordings |
| `0x30/0x01` inventory_move_stack_result | cipher | cipher 8 | - | agrees |
| `0x31/0x01` inventory_full_sync | compressed | zlib envelope (plain frame) 4 | zlib 10644..13477 bytes | agrees |
| `0x33` player_change_mount | plain | plain 52 | - | agrees |
| `0x34/0x00` item_durability_update_self | cipher | cipher 2983 | - | agrees |
| `0x34/0x01` item_durability_update_actor | cipher | - | - | not in the recordings |
| `0x35/0x01` zone_info | cipher | cipher 6 | - | agrees |
| `0x38/0x01` town_teleport_reject | cipher | cipher 27 | - | agrees |
| `0x78` login_sub_tunnel | cipher | - | - | not in the recordings |
| `0x80` pong | cipher | cipher 940 | - | agrees |
| `0x81/0x03` magic_trigger_update_charge | cipher | - | - | not in the recordings |
| `0x83` player_helper_start_result | cipher | cipher 71 | - | agrees |

36 agree, 2 differ, 7 are not in the recordings.

**The two that differ**: both were wrong already for 2026-12-04. The official sessions of 2026-12-12 show them as cipher frames too: `0x11` 113 cipher frames and `0x15/0x02` 1206. The layer of 2026-12-04 has `plain` for them: `0x11` from the Node prototype's reply plan (Node's own frames, not the official server's), `0x15/0x02` guessed. Both layers should say `cipher`. One value was guessed "like 0x11" and was not seen, so it may be wrong for the same reason: `0x10` `stealth_skill_notice` (plain).

**The compressed rule holds**: no cipher frame of a compressed record is above 88 bytes, no envelope below 102. The recordings bound the threshold to 89..102; the catalog's 101 fits.

**Not in the recordings** (7): `0x10` stealth_skill_notice, `0x24` actor_max_walk_speed_set, `0x27/0x29` chat_item_link, `0x30/0x00` inventory_refresh, `0x34/0x01` item_durability_update_actor, `0x78` login_sub_tunnel, `0x81/0x03` magic_trigger_update_charge. They keep their copied value until a recording shows them.

## 5. The stun record s2c 0x25/0x02

Not in the recordings: neither in the 17.0.0 ones nor in the two of 2026-12-12. Of opcode 0x25 only `0x25/0x01` `magic_type3_time_damage_self` occurs: cipher, 4 frames (17.0.0) and 50 (2026-12-12), as the layer says. A recording in which a monster or a player stuns the character would show 0x25/0x02.

## For the join with the RE peer

| Point | Recording says | Needs from the peer |
|---|---|---|
| 1 | per clan, 1 only in a clan, 0/1 only | what the client does with it; whether it is Clan Premium |
| 2 | always zero | what the client reads them as |
| 3 | absent or 4 bytes, one value in 5 logins | what writes it, and when |
| 4 | 2 values wrong (`0x11`, `0x15/0x02` are cipher) | nothing (the client accepts both kinds) |
| 5 | not seen | nothing; a recording with a stun |
