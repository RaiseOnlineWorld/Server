# Phase 8 Task 26: the combat, stat and progression records

Plan: `docs/superpowers/plans/2026-12-22-phase-8-hardening.md` Task 26 (parts T26a to T26e). RE answers:
`docs/phase-8/re-combat-records.md` (RE8-11, RE8-12, RE8-13 and its correction, RE8-22). State of the
matrix: branch `phase-8/round21` (bd6aba6b6) plus Group 5 of round 22, 2026-12-26.

The plan's list of record ids for Task 26 holds **33 rows** (the heading says 34: `tcp:0x25:magic_type3_stun_actor`
was built by Phase 4 Task 38c and left the list). Every row has an entry below; none is left without a way.

## Ways

- **Built:** the server sends or answers it; a test drives it.
- **Refused (silent, `low`):** a c2s row with a `refusal` key in the catalog (K219): counted, logged once per
  interval, nothing changes, nothing is answered. The generated table test covers every such row:
  `ro-game` `refusals` `every_refused_call_is_counted_and_changes_nothing` (RPCs) and `ro-game` `endpoint`
  `every_refused_tcp_message_is_counted_and_reaches_no_instance` (TCP).
- **Never sent:** an s2c row the server does not write, with the evidence that its content travels another way or
  that nothing shows when the official server sends it. Plan Task 2: such a row counts as implemented only once a
  decision names it (`never_sent = { decision, reason }` in the catalog); for these rows that decision is Q3's
  batch at the start of Task 31 (plan: "No evidence by the start of T31: refused or never sent, by the user's
  batch decision (Q3)"). Until then the matrix keeps them `none`, and nothing in production builds them. Once
  the decision is in the catalog, `ro-protocol` `refusals` `no_production_code_builds_a_message_that_is_never_sent`
  covers each row (its vacuum count grows by the rows added).
- **Waits:** the row needs evidence first (a capture of Task 28b or a read of RE8-24). With none by the start of
  Task 31 it takes the never-sent way with Q3.

Every row whose meaning is open stays uncoded (R-PROTO-1); a codec round trip exists only where the catalog
resolved every field (`ro-protocol` `udp_phase3` `the_rpcs_moved_to_phase_eight_keep_their_codec`).

## The 33 rows

`MPC.` = `rpc:ModularPlayerCharacter_C.`, `PC.` = `rpc:MMOPlayerController_C.`, `PS.` = `rpc:MMOPlayerState_C.`,
`SSC.` = `rpc:SocialSystemComponent_C.`.

| # | Row | Dir | Part | Evidence | Way | Test (binary) |
|---|---|---|---|---|---|---|
| 1 | `rpc:CharacterHelperComponent_C.StartHelperClinet` | s2c | T26d | RE8-22; Phase 4 T33 (`docs/phase-4/re-player-helper.md`): the official server answers `StartHelperServer` with s2c 0x83 (4 of 4 captured starts); the client's native body of this RPC is an empty stub (vtable slot +0x508, `0x1412B41B0`) | Never sent (Q3 at T31); Task 28's capture of a running assistant (G-P4-130) checks it | none until the decision; then `no_production_code_builds_a_message_that_is_never_sent` (`ro-protocol` `refusals`) |
| 2 | `MPC.Client_SetAreaMaxHPBonusResult` | s2c | T26e | the answer to row 11, which is refused; no session (Dorion, Lunaskar Kingdom, Death Valley) holds either | Never sent (Q3 at T31): its request is refused, so nothing is answered | as row 1 |
| 3 | `MPC.Client_UpdateSkillCooldownReduceOrAdd` | s2c | T26b | RE8-12: `(SkillGroupID, Amount)`, native-only receiver; the unit of `Amount` is open (R-PROTO-1, G-P3-87); never captured | Waits (T28b: a cooldown change of a skill group); else never sent (Q3) | `the_rpcs_moved_to_phase_eight_keep_their_codec` (`ro-protocol` `udp_phase3`, codec only) |
| 4 | `MPC.ClinetDeatNotice` | s2c | T26e | G-P3-97: the 14 PvP death notices of D6A (Death Valley) came as the native twin `ClinetNativeDeatNotice`, which we send; a death by a monster (2026-12-12) sent neither; the three `EDeathNoticeType` kinds of this twin were never seen | Never sent (Q3 at T31); a capture of another notice kind (a rival kill) takes it back | `the_rpcs_moved_to_phase_eight_keep_their_codec` (codec only); after the decision as row 1 |
| 5 | `MPC.ClinetMonsterLocation` | s2c | T26e | carries an id and a location; the request it answers is not known; 0 calls in the 15 sessions and in the session of 2026-12-12 | Waits (RE: its request; T28b); else never sent (Q3) | as row 1 |
| 6 | `MPC.MultiCastWeponDisable` | s2c | T26e | one bool, the weapon-disabled visual (R3-02); no call in any session, the 12 equipment changes and the unequips of session B (frames 207258-207363) included | Waits (T28b: the state that sets `m_bWeaponsDisabled`); else never sent (Q3) | as row 1 |
| 7 | `MPC.Multi_PlayMontage` | s2c | T26e | G-P3-72: no call in either direction in the eleven UDP sessions of 2026-12-12 or before; no handler read gives its moment | Never sent (Q3 at T31) | `the_rpcs_moved_to_phase_eight_keep_their_codec` (codec only); after the decision as row 1 |
| 8 | `MPC.Multi_PlaySound` | s2c | T26e | absent from the reference capture `zone-20261204-141121-multi` and from every live session of the prototype | Never sent (Q3 at T31) | as row 1 |
| 9 | `MPC.SendMyInfo` | s2c | T26a | RE8-11: fields known (five stats, experience and its maximum as decimal texts, free stat points); native receiver, no capture and no body shows when the server sends it (G-P3-101); its content reaches the client in s2c 0x13/0x02 and the stat pushes | Never sent (Q3 at T31) | `the_rpcs_moved_to_phase_eight_keep_their_codec` (codec only); after the decision as row 1 |
| 10 | `MPC.SendSkillPoint` | s2c | T26a | RE8-11: the free skill points per category and the class; same evidence as row 9 (G-P3-101); the skill points travel in the progression records | Never sent (Q3 at T31) | as row 9 |
| 11 | `MPC.Server_SetAreaMaxHPBonus` | c2s | plan bullet | a client never sets its own maximum HP; no area that asks for it is known (R3-10) | Refused, `low`, K219 | `a_leftover_request_changes_nothing` (`ro-game` `refusals`); `every_refused_call_is_counted_and_changes_nothing` (`ro-game` `refusals`) |
| 12 | `MPC.multiCastRunMontage` | s2c | plan bullet | the official body of row 13 hands the animation to everybody through this multicast; no session holds either (G-P3-72) | Never sent while row 13 is refused (Q3 at T31); a sighting of row 13 builds both | `the_rpcs_moved_to_phase_eight_keep_their_codec` (codec only); after the decision as row 1 |
| 13 | `MPC.serverRunMontage` | c2s | plan bullet | an animation the client wants everybody to see; no session holds one | Refused, `low`, K219 | `a_leftover_request_changes_nothing`; `every_refused_call_is_counted_and_changes_nothing` (`ro-game` `refusals`) |
| 14 | `PC.ServerPlayerAnFx` | c2s | plan bullet | an effect the client wants everybody to see; no session holds one | Refused, `low`, K219 | as row 13 |
| 15 | `PS.ClinetSendPlayerLevel` | s2c | T26a | RE8-11: `Id` is the user id of the party member whose frame changes (`PartFrameUpdatePlayerLevel`, parameter `UserID`); closes G-P3-100 | Built (Phase 5 Task 7): to the other members at a level-up or an awakening, with the member's id of the party frame (trigger guessed) | `a_level_up_reaches_the_other_members` (`ro-game` `party_wire`): the plan's `a_level_up_reaches_the_party_frame_with_the_members_id` under its earlier name |
| 16 | `SSC.Server_RecastSavedMagic` | c2s | T26d | RE8-22: a player's name and a buff type, no time; it stands on the GM panel; whether the official server ever answers it at a login is open (G-P3-110) | Not offered (deviation from the plan's "built for a full GM"): a full GM reads why and nothing changes; anyone else is refused as `unauthorized_gm`. No buff is recast, so no end time can move | `a_gm_reads_why_and_nothing_changes`, `nobody_else_gets_an_answer` (`ro-game` `gm`) |
| 17 | `tcp:0x07:hp_set` | s2c | T26e | never captured; the official server sends the own HP as s2c 0x08/0x00, 0x08/0x01 and 0x15/0x02 scope 0 (1,206 times in the official session 173003), which we send | Never sent (Q3 at T31): its content travels another way | as row 1 |
| 18 | `tcp:0x07:mp_set` | s2c | T26e | as row 17, for the MP | Never sent (Q3 at T31) | as row 1 |
| 19 | `tcp:0x11:actor_flag_update` | c2s | T26d | RE8-22: the client's twin of our "buff ended" record (s2c 0x11 with `slot_flag` 4); the server ends a buff by its own clock, and a buff the player takes off is c2s 0x22 | Refused, `low`, K219 | `unproven_requests_change_nothing` (`ro-game` `bank`); `every_refused_tcp_message_is_counted_and_reaches_no_instance` (`ro-game` `endpoint`) |
| 20 | `tcp:0x13:char_state_full_init` | s2c | T26e | the official session of 2026-12-12 holds 266 s2c 0x13/0x02 and no other 0x13 sub-opcode; every stat push uses 0x13/0x02 | Never sent (Q3 at T31): its content travels in 0x13/0x02 | as row 1 |
| 21 | `tcp:0x15:name_message_hp_1` | s2c | T26e | never captured (no 0x15/0x01 or 0x15/0x03 in the 15 sessions or in session A of 2026-12-12); a unit's HP goes as 0x15/0x02, which we send | Never sent (Q3 at T31) | as row 1 |
| 22 | `tcp:0x15:name_message_mp` | s2c | T26e | as row 21, for the MP (sub 3) | Never sent (Q3 at T31) | as row 1 |
| 23 | `tcp:0x25:magic_type3_stun_time_damage_actor` | s2c | T26b | RE8-12: raises both flags of the same stun event; its sister 0x25/0x02 is sent since Phase 4 Task 38c; when the official server uses this one is not known (G-P3-87) | Waits (T28b: a stun with damage over time); else never sent (Q3) | as row 1 |
| 24 | `tcp:0x81:magic_trigger_clear` | s2c | T26b | RE8-12: `(trigger_clear_type: u8, who_is_called, caller_skill_id)`; the values of the type byte are open (R-PROTO-1, G-P3-85); Phase 4 Task 38c clears with the charge record | Waits (T28b: a trigger skill of a Rogue); else never sent (Q3) | as row 1 |
| 25 | `tcp:0x81:magic_trigger_execute` | s2c | T26b | RE8-12: `(trigger_exec_type: u8, base_trigger_num, target_name)`; the type byte's values are open (R-PROTO-1, G-P3-85); a fired trigger executes nothing yet | Waits (as row 24); else never sent (Q3) | as row 1 |
| 26 | `tcp:0x81:magic_trigger_update_base` | s2c | T26b | RE8-12: `trigger_base_num` alone, no type byte; its fields are known, its moment is not (we send `magic_trigger_update_charge`) | Waits (as row 24); else never sent (Q3) | as row 1 |
| 27 | `tcp:0x84:actor_hp_update` | s2c | T26e | G-P3-47: a monster's HP reaches its observers by the UDP `hp` property (375 updates, no s2c 0x84 in the official session of 2026-12-12); the writer `0x1457B2B00` returns at once unless the server setting `0x14C48F1EA` is on (Phase 4 Task 23) | Never sent (Q3 at T31): its content travels as a UDP property | as row 1 |
| 28 | `tcp:0x84:actor_hp_update_alt` | s2c | T26e | as row 27 | Never sent (Q3 at T31) | as row 1 |
| 29 | `tcp:0x84:actor_invisibility_update` | s2c | T26e | Phase 4 Task 23 (RE-22 addendum): a stealth is s2c 0x09 `actor_state_delta` with `state_tag` 7 and the UDP property `m_bInvisibilityType`; the 0x84 writer is off by the same server setting | Never sent (Q3 at T31) | as row 1 |
| 30 | `tcp:0x84:actor_mp_update` | s2c | T26e | as row 27, for the MP | Never sent (Q3 at T31) | as row 1 |
| 31 | `tcp:0x84:actor_mp_update_alt` | s2c | T26e | as row 27, for the MP | Never sent (Q3 at T31) | as row 1 |
| 32 | `tcp:0x84:actor_player_helper_flag_update` | s2c | T26d | RE8-22; Phase 4 T33: its one writer `0x1457B2B00` returns at once unless the server setting is on; observers get the UDP `ChangePlayerHelper` and `IsPlayerHelper` | Never sent (Q3 at T31); Task 28's capture of a running assistant (G-P4-130) checks it | as row 1 |
| 33 | `tcp:0x84:actor_res_hp_type_update` | s2c | T26e | the official sit of 2026-12-12 was answered by s2c 0x18 flag 2 alone; observers get other players' sits the same way; no s2c 0x84 at a sit, a stand-up or a death in the 16 official sessions | Never sent (Q3 at T31): its content travels in 0x18 and the UDP property | as row 1 |

Count: 1 built, 4 refused, 1 not offered, 20 never sent (Q3), 7 waiting for evidence (rows 3, 5, 6, 23, 24, 25, 26).

**K363 (2026-12-26):** the 20 rows above marked "Never sent (Q3 at T31)" are not never sent: the user's answer says the official server sends them, so they are researched and built in Phase 9 instead of a Q3 batch: rows 9, 10 and 1 as P9-455; rows 17, 18, 20 to 22 and 27 to 33 as P9-456; rows 2, 4, 7, 8 and 12 as P9-457 (row 12, `multiCastRunMontage`, is gone from the packages of build 2026-12-17). Their catalog records keep `phase = 8` until the matrix can name Phase 9 (plan section "Carried to Phase 9 (K363)"). The seven waiting rows stay with T28b, and without evidence they are not marked `never_sent` either.

## The gap rows of Task 26

What each needs; the gap lists stay authoritative for the state (`docs/phase-1/gap-list.md`).

| Gap row | Part | Way |
|---|---|---|
| G-P3-47 | T26e | rows 27 to 31: never sent, Q3 |
| G-P3-75 | T26c | waits for RE8-24 (the writers of `+0x14D4`, `+0x14D8`, `+0x14E4`) |
| G-P3-84 | T26c | direct type 35 built (Phase 4 Task 37); 51 waits for RE8-24 (with G-P3-130); the rest by the skill matrix (K224) |
| G-P3-85 | T26b | rows 24 to 26: wait for a capture of a trigger skill |
| G-P3-86 | – | the user decides it with Q3 as "kept as it is" |
| G-P3-87 | T26b | rows 3 and 23 |
| G-P3-100 | T26a | closed by row 15 |
| G-P3-101 | T26a | rows 9 and 10: never sent, Q3 |
| G-P3-105 | – | the user decides it with Q3 as "kept as it is" |
| G-P3-110 | T26d | row 16: not offered; the login replay of saved buffs is K158's |
| G-P3-112 | T26c | buff type 10 reaches the magic damage (`ro-game` `buffs` `magic_attack_enters_the_magic_damage`); a rune of type 10 is fire resistance and the two are kept apart (`a_fire_rune_and_a_magic_attack_buff_are_not_mixed_up`, RE8-13 as corrected); 11, 16, 29, 30, 55 and 165 and up by the skill matrix |
| G-P3-130 | T26c | waits for RE8-24 (`ExecuteSkill` with the caster as target) |
| G-P3-136 | – | the user decides it with Q3 as "kept as it is" |
| G-P3-146 | T26c | waits for RE8-24 (where a skill's `MagicSendType` is kept) |
| G-P4-19, G-P4-20 | T26c | wait for RE8-24 |
| G-P2-12 (a) | T26c | waits for RE8-24 (what the walk and run toggle sends) |
| G-P3-18, G-P3-23, G-P3-104 | T26c | only if Phase 4 T20 did not strike them; G-P3-104 waits for RE8-24 |

## The skill matrix's none and stub rows, for T26c (P9-520)

Phase 8 Task 1 sends every skill that the skill matrix (K224) still shows as `none` or `stub` to T26c's list; T26c's rest is
Phase 9's (P9-524 for its live reads, P9-517 for the scan over all phases). Read on 2026-12-28 from the generated pages
`docs/protocol/skills/<package>.md` of `phase-9-ahead` (532deca14) by a script over their State column: **192 skills, 170
`none` and 22 `stub`**, the totals of `docs/protocol/skill-matrix.md`. (The Phase 8 closing scan counted 167 and 22 on
1,891 skills; the matrix holds 1,894 now.) The generated pages stay the authority for each row's state: when an effect is
built the page changes and the row leaves this list at the next regenerate (`docs/tools/skill-matrix.md`).

| Why (first line of the Server column, grouped) | Skills |
|---|---|
| never cast: no effect | 42 |
| never cast: nobody casts it | 39 |
| never cast: set proc not built | 23 |
| never cast: no monster casts it | 23 |
| inert | 20 |
| never cast: buff kind not built | 15 |
| never cast: placed actor without its numbers | 11 |
| never cast: passive without effect | 11 |
| never cast: open action not built | 3 |
| not done | 2 |
| never cast: event warp not built | 1 |
| never cast: self revive without a carrier | 1 |
| never cast: monster summon not built | 1 |

Each row's way, in the order of K224's sources: reverse engineering of the client, online sources, then the user. A skill
that nobody casts (no user found, no monster casts it) needs no effect until a user appears (the packages without-user and
monsters-closed).

### `warrior` (8 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Blood Sacrifice | 30158949, 30324613 | stub | inert `missing-row-type-25`: the skill names an effect row that does not exist |
| Whirlwind | 30158994, 30324274 | none | never cast: placed actor without its numbers |
| Warrior's Surge | 30159304, 30324584 | none | never cast: buff kind not built |
| Avoidance | 30159343, 30324495 | none | never cast: passive without effect |

### `rogue` (8 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Deadly Touch | 30160899, 30326691 | none | never cast: passive without effect |
| Explosive Bolt | 30161146, 30326298 | stub (played 2026-12-23) | not done `direct-type-201`: at once -100, over time 0 |
| Confuse | 30161350, 30326630 | stub | inert `buff-215-monster`: on a monster it changes nothing |
| Assasination | 30161375, 30326655 | none | never cast: passive without effect |

### `mage-2` (9 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Higher Magic | 29951236 | none | never cast: passive without effect |
| Curse X | 29951243 | none | never cast: placed actor without its numbers |
| Accessory Passive Bonus | 30028722 | none | never cast: buff kind not built |
| Meditation | 30154767, 30320559 | none | never cast: passive without effect |
| Magic Curse | 30154808, 30320472 | stub | inert `buff-181`: only its icon and time for 90 s |
| Magic Weakness | 30154809, 30320473 | stub | inert `buff-181`: only its icon and time for 90 s |

### `priest-1` (11 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Aura | 29951237 | none | never cast: placed actor without its numbers |
| GateSkill | 29951239 | none | never cast: placed actor without its numbers |
| HealShield | 29951240 | none | never cast: placed actor without its numbers |
| Shield | 29951241, 29951242 | none | never cast: placed actor without its numbers |
| Healing Circle | 30156643, 30322307 | none | never cast: placed actor without its numbers |
| Fragility | 30156902, 30322566 | stub | inert `buff-252-monster`: on a monster it changes nothing |
| Undying | 30156927, 30322591 | none | never cast: passive without effect |

### `priest-2` (7 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Weak Spot | 30155961, 30156945, 30321625, 30322225 | stub | inert `buff-181`: only its icon and time for 90 s |
| Misfortune | 30156965, 30322629 | stub | inert `buff-181`: only its icon and time for 90 s |
| TestSkill | 30321632 | none | never cast: placed actor without its numbers |

### `items-boosts` (23 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Accessory Passive Bonus | 30028711 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028712 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028713 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028714 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028716 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028721 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028723 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028724 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028725 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028726 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028727 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028728 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028729 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028730 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028731 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028732 | none | never cast: buff kind not built |
| Accessory Passive Bonus | 30028733 | none | never cast: set proc not built |
| Red Dragon Claw | 30028735 | none | never cast: buff kind not built |
| Red Dragon Breath | 30028737 | none | never cast: set proc not built |
| Red Dragon Aegis | 30028738 | none | never cast: set proc not built |
| Red Dragon Deathsong | 30028739 | none | never cast: buff kind not built |
| Red Dragon Pyrestorm | 30028740 | none | never cast: set proc not built |
| Random Defense Skill | 30028746 | none | never cast: set proc not built |

### `items-other` (13 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Skil1 | 30024803, 30024805, 30024806, 30024807, 30024808, 30024809, 30024810, 30024811, 30024812, 30024813 | none | never cast: no effect |
| Zıplama | 30024817 | none | never cast: event warp not built |
| Resurrection Scroll | 30065628 | none | never cast: self revive without a carrier |
| Sigil of Monster Summon | 30076814 | none | never cast: monster summon not built |

### `items-restore` (12 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Red Dragon Ashrend | 30028708 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028709 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028710 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028715 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028717 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028718 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028719 | none | never cast: set proc not built |
| Accessory Passive Bonus | 30028720 | none | never cast: set proc not built |
| Red Dragon Pyrestorm | 30028734 | none | never cast: set proc not built |
| Red Dragon Spear | 30028736 | none | never cast: set proc not built |
| Red Dragon Pyrestorm | 30028741 | none | never cast: set proc not built |
| Red Dragon Blazetail | 30028742 | none | never cast: set proc not built |

### `monsters-open` (10 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| solod4AlanSkili Kitlemeli | 29951075 | none | never cast: no monster casts it |
| solod4Fly Kilitlemeli2 | 29951076 | none | never cast: no monster casts it |
| Acid_FLY_2, Flying Skill. Etkisi; Sadece Hasar. | 29951139 | none | never cast: no monster casts it |
| Venom_Acid_Fly_TARGET, Fly skill adama değdiğinde adam da çıkacak FX. | 29951140 | none | never cast: no monster casts it |
| Toplu_Target_Random_FX, Mage 18 gibi birden adamın içinde patlıyor. Etkisi; Anlık Damage ve Zehir, FX'in süresi ne kadarsa Zehir süreside o kadar olacak. | 29951142 | none | never cast: no monster casts it |
| Random_Tekli_Mızrak, Etraf da random olarak düşüyor 15-20 saniye. Etkisi; Mini küçük alan olsun bu zaten tek mızrak atıyor. düştüğü yerde damage vursun yeter. | 29951149 | none | never cast: no monster casts it |
| RazorClaw Flying Skill. | 29951156 | none | never cast: no monster casts it |
| Curse III | 29979223 | stub | inert `unnamed-buff-5`: a type-4 row the skill does not name: never read |
| Curse II | 29979224 | stub | inert `unnamed-buff-5`: a type-4 row the skill does not name: never read |
| Curse I | 29979225 | stub | inert `unnamed-buff-5`: a type-4 row the skill does not name: never read |

### `monsters-closed` (17 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| solod4Fire_Ball_Fly_Lizard, Flying Skill. Etkisi; Hasar. | 29951045 | none | never cast: no monster casts it |
| solod3Fire_Ball_Fly_Lizard, Flying Skill. Etkisi; Hasar. | 29951048 | none | never cast: no monster casts it |
| solod2Fire_Ball_Fly_Lizard, Flying Skill. Etkisi; Hasar. | 29951051 | none | never cast: no monster casts it |
| solod1Fire_Ball_Fly_Lizard, Flying Skill. Etkisi; Hasar. | 29951054 | none | never cast: no monster casts it |
| Fly Kilitlemeli2 | 29951066 | none | never cast: no monster casts it |
| Fly Kilitlemeli | 29951067 | none | never cast: no monster casts it |
| solod3AlanSkili Kitlemeli | 29951080 | none | never cast: no monster casts it |
| solod3Fly Kilitlemeli2 | 29951081 | none | never cast: no monster casts it |
| solod2AlanSkili Kitlemeli | 29951085 | none | never cast: no monster casts it |
| solod2Fly Kilitlemeli2 | 29951086 | none | never cast: no monster casts it |
| solod1AlanSkili Kitlemeli | 29951090 | none | never cast: no monster casts it |
| solod1Fly Kilitlemeli2 | 29951091 | none | never cast: no monster casts it |
| Magic Ranger | 29979081 | none | never cast: no monster casts it |
| Poison Ranger | 29979082 | none | never cast: no monster casts it |
| Ice Ranger | 29979083 | none | never cast: no monster casts it |
| Fire Ranger | 29979084 | none | never cast: no monster casts it |
| Curse IV | 29979222 | stub | inert `unnamed-buff-5`: a type-4 row the skill does not name: never read |

### `without-user` (74 skills)

| Skill | Numbers | State | Why (the generated page's Server column) |
|---|---|---|---|
| Poisonous Plant | 29951065 | none | never cast: nobody casts it |
| Sting | 29951104 | none | never cast: nobody casts it |
| RazorClaw Fly Target Bum, Flying skill çarptığın da adama bu FX patlayacak. Etkisi; Yiyen kişi Slow yiyecek ve Kamera ekranında küçük su taneleri ile ekranı blurlanacak. | 29951152 | none | never cast: nobody casts it |
| Wasp | 29951157 | none | never cast: nobody casts it |
| Lizardman | 29951161 | none | never cast: nobody casts it |
| Slimy | 29951162 | none | never cast: nobody casts it |
| Sting2 | 29951163 | none | never cast: nobody casts it |
| Stinger2 | 29951164 | none | never cast: nobody casts it |
| Seer2 | 29951165 | none | never cast: nobody casts it |
| Soothsayer2 | 29951166 | none | never cast: nobody casts it |
| Oracle2 | 29951167 | none | never cast: nobody casts it |
| Icy Trail | 29951232 | none | never cast: no effect |
| Fire Trail | 29951233 | none | never cast: no effect |
| AuradeBUF | 29951234 | none | never cast: nobody casts it |
| Vital Touch | 29951235 | none | never cast: nobody casts it |
| Poisonous Mushroom | 29951238 | none | never cast: no effect |
| Dispelling Aura | 29951295 | none | never cast: no effect |
| Frosthorn2 | 29951439 | none | never cast: nobody casts it |
| Gorkhan2 | 29951441 | none | never cast: nobody casts it |
| Gift Rain | 29951715, 29951716, 29951717, 29951718 | none | never cast: nobody casts it |
| KuleLunaskar | 29951744 | none | never cast: nobody casts it |
| KuleProtean | 29951807 | none | never cast: nobody casts it |
| Curse IX | 29961081 | none | never cast: nobody casts it |
| Bash III | 29979187 | none | never cast: nobody casts it |
| Bash IV | 29979209 | none | never cast: nobody casts it |
| Stun II | 29979230 | none | never cast: nobody casts it |
| Stun IV | 29979231 | none | never cast: nobody casts it |
| Curse VIII | 29979246 | none | never cast: nobody casts it |
| Curse VII | 29979251 | none | never cast: nobody casts it |
| Stun I | 29979298 | none | never cast: nobody casts it |
| Stun I | 29979299 | none | never cast: nobody casts it |
| Great mana potion | 30028141, 30028143, 30028144, 30028145, 30075459, 30075581 | none | never cast: nobody casts it |
| De Buff Reduce %20 | 30028206 | none | never cast: nobody casts it |
| De Buff Reduce %10 | 30028207 | none | never cast: nobody casts it |
| CrystalFor | 30028690 | none | never cast: nobody casts it |
| Transformation Skill | 30057246 | none | never cast: no effect |
| Otto | 30076646, 30076647, 30076648, 30076649, 30076650, 30076651, 30076652, 30076653, 30076654, 30076655, 30076656, 30076657, 30076658, 30076659, 30076660, 30076661, 30076662, 30076663, 30076664, 30076665, 30076666, 30076667, 30076668, 30076669, 30076670, 30076671 | none | never cast: no effect |
| Provoke | 30318808, 30318809, 30318810 | none | never cast: open action not built |
| Freezing Aura | 30320168 | none | never cast: no effect |
