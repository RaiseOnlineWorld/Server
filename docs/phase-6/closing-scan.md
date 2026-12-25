# Phase 6 closing scan (K215 (3))

Scanned on 2026-12-25 on `phase-6-ahead` 01ee2d521. This scan only reads files. Nothing was built or run for it. The counts were taken from the repository at that commit, and each section says how. Where a row is called "done", that repeats what a commit, a test or a green job says; it was not proven again here. Section 8 names the side branches of the closing round, which were written after this scan. The closing run and its result are in the [gate report](acceptance-report.md).

**Rule:** each row is either done, or it stands in the plan of the phase that owns it. A row that no later task owns goes into the Phase 9 list (K277). Each carried line has an id `P6-C<n>` (section 8). The plans that own them enter them under "Carried by the Phase 6 closing scan", starting with the first task of Phase 7 (K215 (3)); this scan does not make those entries.

## 1. Result

| Source | Rows looked at | Outcome |
|---|---|---|
| Protocol matrix, phase 6 | 207 after the closing round | 167 implemented, 3 stub, 37 `none`; 171 with a test marker, 166 implemented and tested; one implemented row (`Client_ResetPointCallback`) has only a codec marker (section 2) |
| Gap rows of Phase 6 (`G-P6-*`) | 10 | none carries a closing mark; 3 are done (G-P6-03, -05, -10), the rest are open in part (section 3) |
| Older gap rows that Phase 6 took | 17 | section 3 |
| Skill matrix | 1,891 skills | Phase 6's kinds are built except `action-255` (section 4) |
| Plan boxes | 200 boxes, 18 ticked | the plan rarely ticks built work, so the boxes do not measure what is missing (section 5) |
| Carried lines of Phase 4 owned by Phase 6 | P4-C10 to C14, C36, C54, C56 | 4 done, 4 with an open half that the closing round builds (section 6) |
| Phase 9 list | 38 rows of phase 6 once both copies are merged | 24 answered, 14 open (section 7) |
| Carried lines of this scan | P6-C1 to P6-C17 | section 8 |
| Branches of this phase not merged | 0 of 13; 6 side branches of the closing round, joined on `phase-6-side` with `phase-5-ahead` 75b1642a7 (pushed as main 548af199c) | section 9 |
| Questions | 4, answered by K338 | section 10 |
| Decisions K260 to K337 that concern Phase 6 | 14 | section 11 |
| Guessed values | the sections "Social systems (Phase 6)" (53 rows), Task 6, K298 (3), K306 (4), K324 and P9-152 of `docs/phase-3/guessed-values.md` | the 53 approved as a whole (K338 (1)) |

## 2. The protocol matrix

Counted from the generated `docs/protocol/implementation-matrix.md` at 01ee2d521: its totals table, and the rows whose `phase` column is 6. That page was written by p6-batch6. It does not yet show `Client_TeleportBlockStatusRep` as a phase 6 row; c6a84f4a6 moved it from phase 8 to phase 6, and the closing round's generate step adds it.

- **206 rows:** 166 `implemented`, 3 `stub` and 37 `none`. 137 carry a test marker, and 132 are both implemented and tested.
- **33 implemented rows had no marker:**
  - the clan requests over tcp 0x27;
  - the clan RPCs of `ModularPlayerCharacter_C` and `SocialSystemComponent_C`;
  - the merchant rows;
  - the update request of the DPS meter;
  - `store_speed_reply`.

  `phase-6-markers` (c070983ef) marks all 33. Five markers sit on existing tests (one of those tests was extended). The other 28 rows are covered by new tests:
  - `item_services/clan.rs`;
  - `npc_wire/meter.rs`;
  - the unit test `wire::a_gift_of_battle_points_tells_the_giver_how_it_ended`.
- **After the closing round** (the page p6-batch8 wrote, b0943c275): **207 rows**, because `Client_TeleportBlockStatusRep` joined from phase 8 (P9-152). 167 are implemented, 3 stub and 37 `none`. 171 carry a marker and 166 are implemented and tested. The one implemented row without a marker outside the codec crate is `Client_ResetPointCallback`: its codec round trips in `ro-protocol::udp_phase3`, and `save/points.rs` `the_action_points_end_with_their_month` sends it but carries no marker (P6-C13).
- **The three stub rows:**
  - `MMOPlayerController_C.autoParty` is decoded, counted and logged. Phase 7's match queue answers it (Task 7).
  - `socketio:clan.c2s.get_server` and `socketio:clan.s2c.server_info`: the content of the server list is not known.
- **The 37 `none` rows, by reason:**
  - **Not sent on purpose, because the chat socket carries the same thing (K308 (4)).** These wait for recording item 27:
    - `tcp:0x27:chat_party_message`;
    - `MMOPlayerState_C.ClinetClanMessagePM`;
    - `ClinetSendSeekingPartyStatusUpdate`;
    - the four friend calls `Client_FriendAddRequest`, `Client_FriendAddRequestCall`, `Client_FriendRequestSendStatus` and `Client_UpdateFriendList`.
  - **Never sent for an NPC:** `NPC_C.Client_ClanCapeSkinUpdate`. No NPC wears a cape.
  - **Fields not resolved (R-PROTO-1).** These need RE or a recording first:
    - `ClientPartyListTarget` and `ServerPartyListTarget`: Level is an FText and Texture is an object.
    - `Client_UpdateAcceptedListTarget` and `ClinetSendGameMasterParty`: byte widths.
    - `ClinetSendUserStatusUpdate` and `ClinetroomTargetMaster`: parameters without a catalog meaning.
    - `Server_GmSummonParty`: what it does.
    - `SetFiveClanCrystalClass`: an object.
    - `Client_ClanNameChangeResult`, `Client_UpdateClanNoticeError` (errCode width), `ClinetGuiInviteUI` and `ClinetClanInvite`.
    - `ChatWhoResponse`: its request is unknown.
    - `tcp:0x08:character_helper_set_target`, `party_member_equip_duration` and `party_member_weapon_durations`: when the official server sends them is unknown.
  - **The party roll and the loot notices (G-P3-121, P9-163):** `PartyLootNotification`, `LootNotificationMultiCast`, `Server_ExecutePartyCommand` and `Server_PartyLeaderGetRoll`. The roll's s2c sub-opcode and its layout are not known (RE batch 17 (b)).
  - **The auction house:** `MultiCastAHPazar` and `NotifyAuctionHouseUser`. The meaning of `IsClose` is not known.
  - **The server list:** `Client_GetServerList`.
  - **Clan socket events:**
    - `nation_change`, `clan_name_change`, `character_shortcuts`, `shout_item` and `shout_monster`;
    - `item_failed_pool`, a K198 (3) conflict that goes to the user.
- `closed_phase` stays 5. Raising it to 6 needs the `none` rows above settled or marked `never_sent` (P6-C1).

## 3. Gap rows

**The rows of Phase 6.** They are in `docs/phase-0/gap-list.md` (G-P6-01 to -05) and `docs/phase-1/gap-list.md` (G-P6-06 to -10); no other gap list holds a `G-P6` row. None of them carries a closing mark.

| Row | Built | Open | Owner of the rest |
|---|---|---|---|
| G-P6-01, clan socket events | `get-members`, `buffs`, `teleport-event`, `create-clan`, `pazar_message` (tests in `ro-social/tests/clan_service.rs`) | the `lucky` event; the window answers of `message`; the sioclient-cpp version | lucky: Phase 7. `message`: P9-038. Version: P6-C10 |
| G-P6-02, not in Node | clan tables 0230/0231; the auction socket; most SocialSystemComponent RPCs | the `none` rows of section 2 | section 2; lucky: Phase 7 |
| G-P6-03, `GuildInfoFlag` | width and meaning verified (EClanTypeFlag, plain u8, P9-298); the call (a175ec770); its marker on `phase-6-markers` | `docs/data/tables/clan.md` line 92 still says "not proven" | done; the mark and the table text: P6-C13 |
| G-P6-04, reset times | the month of the action points (d7bf6ee3f, `Client_ResetPointCallback(ActionPoint)`) | `loyalty_monthly`, the daily and season battle point resets | Phase 7 T25 |
| G-P6-05, `create-clan` | catalogued, built and tested (`clan_service.rs`) | nothing | done; mark missing (P6-C13) |
| G-P6-06, social data without a table | migrations 0230 to 0234, 0510, 0511 | title bonuses; whether the login's `PazarBackupDb` is filled from the market tables | titles: Phase 7 T26. `PazarBackupDb`: P6-C11 |
| G-P6-07, clan `handshake_login` `character` | the object built by hand (`ro-social/src/clan/wire.rs`); `seek_open` is 0 as a fact | the generated struct (T11); 17 `clan` keys left out as unknown | P6-C7; the keys: P9-040 |
| G-P6-08, chat binding | the token path (`chat/identity.rs`) behind `RO_CHAT_IDENTITY_KEY`; the address rule with its fixes (a24dded77, a59b5ad03) | the key stays unset, because which handshake field carries `generateToken` is not proven | K305 (4) decides the remaining case, as T21 asks; the RE question: P6-C8 |
| G-P6-09, party, clan and alliance chat | delivery (`chat/hearers.rs`, tests in `chat_groups.rs`) | same-channel placement (K298 (3)) | `phase-6-k298` (P6-C2) |
| G-P6-10, travel window | `teleport-event` answers an empty list (1fb31cbc8) | a shared PvP server (P9-254, design) | done; mark missing (P6-C13) |

**Older rows that Phase 6 took** (the plan's "Gap rows" table):

| Row | Built | Open | Owner of the rest |
|---|---|---|---|
| G-P2-30 | the whisper echo removed (`chat/route.rs`) | the official whisper shape | P9-141 (its text is stale: P6-C13) |
| G-P4-172 | the party, clan and alliance audiences (`social/show.rs`, 849219c96) | a capture with two clients | P9-189 |
| G-P3-121 | nothing | the loot notices and the roll | P9-163; section 2 |
| G-P3-126 | `party/share.rs`, a pure port (2d38263b3) | **not wired:** it has no caller, and `instance/loot.rs` sets `owner_party: NO_PARTY` | `phase-6-share` (P6-C3) |
| G-P4-26 | the clan percent enters `exp::raised` | a party member's part (as for G-P3-126) | `phase-6-share` |
| G-P4-133 | the party target 0x27/0x31 (56349f543) | the leader's target to the members (`character_helper_set_target`); the shared 10-hour drop limit | P6-C5 |
| G-P3-32 | party casts by mode-1 targeting (158475eba) | cast modes 3 and 4 | P9-145 |
| G-P3-112, type 55 | `buff/gains.rs` `boosted_battle_points` (Phase 4 T37) | the test of T7b | `phase-6-small` (P4-C13) |
| G-P4-152, clan half | refusal 2, `NationCode::InClan` | nothing | done; mark missing |
| G-P4-111, clan part | the clan discount on the craft cost | the clan's craft experience percent | P9-187 (Phase 8) |
| G-P3-144, market part | the market in the anti-dupe simulation (8017d776b, c6c0c64f8) | a run of the simulation that includes the market | the closing run (`all`) |
| G-P4-51 | the premium order limits and durations (`stall/marketplace.rs`) | the premium's daily assistant gift has no consumer | P6-C12 |
| G-P3-103 | a player kill gives 8; the listed bosses (K324, K327; 7783b97e2) | an official kill followed by `SendClientActionPointsChange` | P9-159 |
| G-P4-70 | the economy log row of kind 4 (efd9ff311) | the record, which is G-P4-96 | – |
| G-P4-96 | nothing | the awakening sends no `SendClientActionPointsChange` | `phase-6-small` (P4-C14) |
| G-P1-24 | punishments (4029c00ca, 9974372a8); `PunishmentParameters` is sent empty | `VerifyRank`, `PunishmentEndAt` | P9-140; `Client_UpdatePunishment`: Phase 8 T19 |
| G-P3-102 | the ActionPoint kind of the callback | kinds 0 and 1 | Phase 7 T25 |

## 4. The skill matrix

Counted from `docs/protocol/skill-matrix.md` as p6-batch6 wrote it (6a563c145). These pages are written by `ro-skill-matrix`, never by hand.

| Who uses it | Skills | none | stub | implemented | tested |
|---|---|---|---|---|---|
| class skills | 1,255 | 27 | 18 | 260 | 950 |
| item skills | 437 | 51 | 0 | 43 | 343 |
| monster skills | 128 | 23 | 4 | 2 | 99 |
| no user found | 71 | 71 | 0 | 0 | 0 |
| all | 1,891 | 172 | 22 | 305 | 1,392 |

**The phase 6 kinds are built:**
- `party-members`, 129 of 129;
- the party warps `warp-12`, `warp-15` and `warp-35`;
- `warp-25` and `warp-26`;
- `warp-1`, `Recall` included;
- `sacrifice`, `Blood Sacrifice` cast for a member.

**One kind still waits for the party:** `action-255`, `Mark the Weakling` (2 skills; "its members see the mark"). What the mark sends to the members is not known, so it is not built (P6-C4). Because of this one kind, the plan's acceptance line "no row of the skill matrix waits for a party or a clan" is not met.

## 5. Plan boxes

Counted in `docs/superpowers/plans/2026-12-22-phase-6-social.md`: **200 boxes, 18 ticked.** The ticked ones are in T5 (1), T8 (5), T12b (1), T12c (2), T13 (1), T14 (6) and T18 (2).

Built work was mostly left unticked. For example, the T7b boxes are open although 158475eba built that task, and the T18 box "action points from kills" is open although 7783b97e2 built it. So the open boxes are not a list of what is missing; sections 2, 3, 6 and 8 are.

Task 20 is open (P6-C6):
- there is no `crates/ro-server/tests/e2e_social.rs`;
- there is no load test of 200 listings and 300 players;
- there is no `docs/phase-6/live-test.md`.

## 6. Carried lines of Phase 4

Taken from the plan's table "Carried by the Phase 4 closing scan" and from `docs/phase-4/closing-scan.md`.

| Line | State |
|---|---|
| P4-C10, the party skills | the bulk is done (158475eba, 763d49f7d, 16fdc2477, ec9e184e8, a59eed31c); `action-255` is open (P6-C4) |
| P4-C11, a party skill refused at another player | done: 158475eba lifts the refusal |
| P4-C12, Friend Teleport and Summoning Scroll | the party part is done (`magic/type8.rs`); the "PVE" zone limit is on `phase-6-small` |
| P4-C13, buff 55 | the code exists (Phase 4 T37); the test is on `phase-6-small` |
| P4-C14, the awakening sends no record (G-P4-96) | on `phase-6-small` |
| P4-C36, clan points; GM nation change | the points are done (a175ec770, K292); the K306 (4) half is on `phase-6-k306` |
| P4-C54, the awakening's log row (P9-315) | done (efd9ff311) |
| P4-C56, the clan discount (P9-317) | done (5267e4f16; tests in a1e3e1bb6) |

P5-C2 (K272 (2), the repository's move to 17.0.0) named Phase 6 Task 1. K334 moved Phase 5's leftovers to Phase 7, so it is not Phase 6's.

## 7. Phase 9 list

The newest copy of `docs/phase-9/open-list.md` (on `phase-4-item`) has 37 rows of phase 6: 19 answered and 18 open. The Phase 6 tree's copy differs in two ways: it adds P9-298 (answered), and it marks P9-278, P9-279, P9-280 and P9-293 answered. Once the two copies meet, the list has **38 rows: 24 answered and 14 open**.

**Open rows, waiting for a recording:**
- P9-126: the market.
- P9-127: party and trade.
- P9-135: the Clan Bank.
- P9-141: the shape of a whisper.
- P9-145: cast modes 3 and 4.
- P9-159: action points from kills. They are now built for the listed bosses, so only whether the record follows is open.
- P9-163: `LootNotificationMultiCast`.
- P9-189: who sees an item shown in the chat. The party, clan and alliance audience is built; the Say and Yell audience is guessed.

**Open rows, for other reasons:**
- Left out on purpose: P9-251 (the friend and board rows, K273 (2)) and P9-254 (`teleport-event` answers an empty list).
- Guessed values: P9-140, P9-267 (clan founding level 30) and P9-268 (the Clan Bank and Premium rules). `phase-6-guess` covers P9-268.
- Other: P9-342, the clan socket events the catalog does not model. `item-recovery` is known since aace98ae3; `guild-boss-control` is Phase 7's.

**Rows to mark:**
- P9-028 is answered by RE (batch 4 confirms the B4 body) but not marked.
- P9-152 has phase 8, but Phase 6 built it: the teleport block push, 0091448d4.

## 8. Carried lines of this scan

**Built in the closing round.** These side branches were written test-first after this scan. A branch's line stays carried, with the owner below, unless the gate report names the branch as joined and green.

| Branch | Commit | What | If not joined |
|---|---|---|---|
| `phase-6-markers` | c070983ef | coverage markers for the 33 unmarked implemented rows, 28 of them on new tests | Phase 7 T1 |
| `phase-6-share` | 3cc2e329f, 228a8338c | T6: a kill's experience split by level among the members here, alive and within 50 m; the generator's party and the box's `owner_party` and loot list; a shared box's gold split at the pick-up, each share its member's own commit (G-P3-126, G-P4-26) | P6-C3 |
| `phase-6-k298` | c4c473a08 | K298 (3): at a login and a zone gate the channel follows a party member, then a clan member, then the stored channel, then the fill; a named channel is never overruled; a full channel is skipped (P9-197) | P6-C2 |
| `phase-6-k306` | ebbd05717 | K306 (4): a GM's nation change removes a clan member in the same transaction (the leave rule, guessed) and tells the clans' owner; a leader is refused (`LeadsAClan`) | P6-C9 |
| `phase-6-small` | 80db5163b, 8c056ba37 | G-P4-96: a paid awakening sends `SendClientActionPointsChange`; P4-C13: `buff_55_raises_battle_points`. The PVE limit of P4-C12 is not built: no data field says which zones are "PVE" (P6-C15) | P4-C13, C14 go to Phase 7 T1 |
| `phase-6-guess` | a2c96f9f2 | the section "Social systems (Phase 6)" of `docs/phase-3/guessed-values.md`: 53 rows, the six misplaced Phase 6 rows of the Phase 4 mounts section moved into it (P9-268); the closing round adds the sections of Task 6, K298 (3) and K306 (4) | P6-C14 |

| Id | What is carried | Owner |
|---|---|---|
| P6-C1 | The `none` rows that are never sent on purpose (K308 (4) and the NPC cape) need the `never_sent` key before `closed_phase` can reach 6 | Phase 8 Task 2 |
| P6-C2 | K298 (3) channel placement, if `phase-6-k298` is not joined | Phase 7 T1 |
| P6-C3 | T6 party sharing, if `phase-6-share` is not joined | Phase 7 T1 |
| P6-C4 | `action-255`, `Mark the Weakling`: K338 (2) builds it with the mark shown to the caster only (guessed); RE 018a0bd7c (phase-4-item) reads the members' part as a party minimap marker | Phase 7 T1 |
| P6-C5 | G-P4-133: the leader's target sent to the members (`tcp:0x08:character_helper_set_target`) and the shared 10-hour drop limit; also the party durations 0x08/0x05 and 0x08/0x06. The client half is answered (RE 144e137b3: c2s `CharacterHelperSystem.SetParytTargetServer` and `MMOClinetObjectMng.SendPartyTargetId`); the TCP wire needs a recording | a recording; a Phase 9 row |
| P6-C6 | Task 20: `e2e_social.rs` (three clients through login, zone and sockets), the load test of 200 listings and 300 players, the live list for the user. T20 stays open, as Phase 5's did | Phase 8 (load: T30) and the play test |
| P6-C7 | G-P6-07: the generated struct of the clan `handshake_login` `character` object | Phase 8 (catalog) |
| P6-C8 | G-P6-08 answered by RE ba846fefe (phase-4-item): the chat handshake carries no token; the client authenticates with `session_key` and `character_id` in the handshake query. The token path of `chat/identity.rs` (behind the unset `RO_CHAT_IDENTITY_KEY`) is to be replaced by that check | Phase 7 T1 |
| P6-C9 | K306 (4), if `phase-6-k306` is not joined | Phase 7 T1 |
| P6-C10 | G-P6-01: the client's Socket.IO stack, answered by RE ba846fefe: socket.io-client-cpp on websocketpp 0.8.1, EIO=4. Nothing to build; the gap row's mark goes with P6-C13 | Phase 8 T33 |
| P6-C11 | G-P6-06: whether the login's `PazarBackupDb` comes from the market tables | Phase 8 (login) |
| P6-C12 | G-P4-51: the premium's daily assistant gift has no consumer | Phase 7 |
| P6-C13 | **Closing marks and stale texts**, and the coverage marker of `Client_ResetPointCallback` on `the_action_points_end_with_their_month`. Marks for G-P6-03 (and `clan.md` line 92), G-P6-05, G-P6-10, the clan half of G-P4-152, the Phase 6 part of G-P4-172, the echo of G-P2-30, the build of G-P3-103 and the market part of G-P4-51. The texts of P9-141, P9-028, P9-159 and P9-152 | Phase 8 T33 (as for P4-C70 and P5-C7) |
| P6-C14 | The Phase 6 guessed register, if `phase-6-guess` is not joined | Phase 7 T1 |
| P6-C15 | P4-C12 (RE b9ca9b95f: no zone field separates a PVE zone; to be read again with the live dumper): Friend Teleport (magic 30028185, item 810411100) says "on PVE zones"; no column of its rows and no zone field says which zones are PVE (`ZoneDefinition` has `zone_type`, `room_type`, the attack flags, `is_player_kill_zone`, `is_war_zone`; Arden and Death Valley are "PvP&PvE"). The Summoning Scroll's text names no zone limit | RE (peer `rise`); a Phase 9 row |
| P6-C17 | P9-342 (RE phase-4-item, `docs/phase-9/re-p9-342-clan-party-socket-requests.md`): the clan socket's request payloads (`get-clan`, `get-clans`, `get-requests`) and `party-seek` (`new`, `list`, `delete`) are to be compared with our handlers; each difference becomes a row | Phase 7 T1 |
| P6-C16 | T6 beyond the closing round: item receivers in a party (`share::receiver`, outcomes 4, 5, 7), the 5 % box-ownership rule, `LootPartyDropAverageOn` and `PartyExperienceBonusPercent` as settings, party pickups in the anti-dupe simulation | Phase 7 T1 (settings need a migration: user approval) |

## 9. Branches

Every branch of this phase is merged into `phase-6-ahead`: `phase-6-audit`, `phase-6-clansock`, `phase-6-gaps`, `phase-6-markers` (at its base), `phase-6-side`, `phase-6/independent-parts`, `phase-6/t14-friends`, `phase-6/t15-market`, `phase-6/t17-marketplace`, `phase-6/t2-t3-tables`, `phase-6/t4-social-actors` and `phase-6/t5-chat`. `phase-6-sock` was deleted: it held no commit of its own, and the stray byte of G-P2-14 came from the shim. Section 8 names the six side branches of the closing round.

## 10. Questions for the user

Answered by K338 (2026-12-25):
- (1) The 53 Phase 6 guessed values are approved as a whole.
- (2) `Mark the Weakling` is built with the mark shown to the caster only (guessed). What the party's members receive follows RE or a recording (P6-C4).
- (3) The K298 (3) order is confirmed as built.
- (4) K306 (4) follows the leave rule: donations do not come back.

Controller rulings recorded with it:
- The play test follows the close (K317).
- The `none` rows the chat socket carries wait for recording item 27 before they are marked `never_sent`.

## 11. Decisions K260 to K337 that concern Phase 6

| K | What it settles for Phase 6 | State |
|---|---|---|
| K273 | founding level 30 (guessed); five friend and board rows socket-only; friendship across nations; no disband while the treasury holds gold | built (`social/clan/types.rs`, `social/friend/mod.rs`, a41dc6fa0, 42dfdf3d7) |
| K281 (2) | party skills, warps and Blood Sacrifice in T7b | built (158475eba) |
| K290 (3) | friendly placed actors and the portal act on the party | built (9884a16b5, a59eed31c) |
| K292 | `Points` and `ClanPointFund` (guessed) | built (a175ec770) |
| K298 (3) | the channel follows a party member, then a clan member | on `phase-6-k298` |
| K305 (4) | the address binding stays; an ambiguous address leaves the socket unbound | built (a24dded77, a59b5ad03) |
| K306 (4) | a GM nation change removes a clan member; a leader hands over first | on `phase-6-k306` |
| K308 (4) | the RPCs that duplicate the chat socket stay socket-only | catalog notes |
| K315, K317 | rounds test only the changed crates; a finished phase goes to main and to the later phases | process (9c33bc672, 87a8f608c) |
| K318 | inert buff kinds | merged (c85fdd571; seams fixed in 1e54e577b) |
| K324 | ordinary monsters give 0 action points; the listed bosses give theirs; the party in range shares | built (7783b97e2) |
| K327 | the middle steps; Death Valley gives 0 until a recording; the teleport block push | built (7783b97e2, 0091448d4, 01ee2d521) |
| K334 | Phase 5's leftovers go to Phase 7 | holds: `phase-5/audit-fix-a..d` are not in `phase-6-ahead` |
| K337 | the close audit stands for the reviewers; the 17.0.1 environment reds do not block | applies to Phase 6's close |
| K338 | the close questions: the register approved, Mark the Weakling for the caster, the K298 (3) order, the K306 (4) leave rule | section 10; P6-C4 |
