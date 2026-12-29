# Matrix-86 TCP group (#1-11) — zone-TCP s2c record layouts

The TCP matrix records are the zone-TCP (opcode) messages, not UE RPCs. Their field layouts are the
authoritative server-side field-level implementation in `catalog/tcp/opcodes/*.toml` (build
2026-12-23), byte-anchored to captures (K33: world gameplay rides these opcodes, not UE RPCs). The
client parses them natively (FMMOClinetSocket → a runtime-dispatched handler; the opcode→handler
map is built at run time, P9-553, so the per-opcode native reader address is not statically
tabulated — but the wire layout below is what the client reads). `status` = the catalog's own
confidence (verified = byte-anchored to a capture; guessed = layout inferred, not yet seen on the
wire). Receiver of every s2c record = the owning player's client. No secret values (cipher nonces
are field names only).

## 0x07 `hp_mp_set` (character) — guessed
- `hp_set` (s2c): current u32, max u32. `mp_set` (s2c): current u32, max u32.
- Trigger: server HP/MP set outside combat deltas. Branchless carriers.

## 0x13 `character_state` (character) — verified (full_init guessed)
- `char_state_full_init` (guessed) and `char_state_attr_delta` (verified): same 24-field stat
  block — total_atack_power u32, total_defanse u32, max_weight u32, item_weight u32, max_hp u32,
  max_mana u32, then per-stat {str,sta,dex,int,cha} each {base u8, item_bonus u32, skill_bonus u32},
  then total_fire_r / total_cold_r / total_lightning_r u32.
- full_init = whole sheet on zone entry; attr_delta = re-sent on any stat change (equip/stat/buff).
  Branchless.

## 0x15 `name_message` (character) — verified (hp_2), rest guessed
- `name_message_hp_1`/`name_message_hp_2` (s2c): scope u8, attached_value i32, name string,
  event_flag u8, actor_registry u8, actor_id u64, hp u32 (hp_2 is the verified variant).
- `name_message_mp` (s2c): scope u8, attached_value i32, name string, actor_registry u8,
  actor_id u64, mp u32.
- Floating name + HP/MP tag over an actor; `scope` = who sees it, `actor_registry`+`actor_id` =
  which actor. Trigger: actor enters view / tagged HP-MP change.

## 0x17 `client_mode_flag` (system) — guessed
- `client_mode_flag_toggle` (s2c): mode_flag u8. Branchless.

## 0x34 `item_durability` (inventory) — verified (self), actor guessed
- `item_durability_update_self` (verified): slot_index u8, durability i32, slot_type u8.
- `item_durability_update_actor` (guessed): actor_id u64, slot_index u8, durability i32,
  slot_type u8. Trigger: durability loss on hit / repair.

## 0x36 `game_loading_screen` (system) — guessed
- `game_loading_screen` (s2c): loading_map_name string, show_loading bool8. Loading overlay;
  trigger: zone/map transition.

## 0x79 `login_push` (login) — verified
- `login_push` (c2s): the client's login push (no payload fields catalogued).
- `login_push_tunnel_resume` (s2c, guessed): tunnel_resume_skip_byte u8, main_cipher_nonce bytes
  — carries the per-session zone cipher nonce (value not reproduced here).

## 0x81 `magic_trigger` (combat) — guessed (the "magic trigger ×2" rows)
- `magic_trigger_update_base` (s2c): trigger_base_num i32.
- `magic_trigger_clear` (s2c): **trigger_clear_type u8**, caller_skill_id i32, who_is_called string.
- `magic_trigger_update_charge` (s2c): trigger_base_num i32, trigger_charge_status i32.
- `magic_trigger_execute` (s2c): **trigger_exec_type u8**, base_trigger_num i32, target_name string.
- Per P9-554: no `EMagicTriggerExecutionTypes` enum exists in build 17; `trigger_exec_type` /
  `trigger_clear_type` (both u8 on the wire) map to the magic-trigger domain's `EMagicTriggerBaseType`
  (byte) / the MAGIC_TRIGGER table's plain `ExecuteType` int, not a single exec-type enum.

## Status / gaps
- The layouts above are the matrix answer for #1-11 (fields + widths + direction + receiver +
  trigger). The `guessed` subs (0x07, full_init, 0x17, 0x36, 0x81, name_message_hp_1/mp,
  durability_update_actor) are layout-inferred and still want a byte-anchored capture or the
  read-only breakpoint session to reach `verified` — the one remaining lever, since the
  opcode→handler map is runtime-built (P9-553) and not statically tabulated.
- None of these TCP records carries a result/error switch (they are state-push carriers), so the
  "branch values" R-PROTO-1 dimension is N/A for the TCP group.
- The unnamed s2c records 0x8f/0xd0 (P9-540) and 0x3f/0x46 (P9-541) are NOT in this group
  (separate `[[unnamed]]` matrix entries) and still need their native readers.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
