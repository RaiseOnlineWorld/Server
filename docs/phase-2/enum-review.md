# Phase 2 enum and struct review (Task 41, K124)

The review of the client enums, structs, classes and data tables that belong to the Phase 2 systems
(movement, relevancy, zone/channel/gate/teleport, chat and social messages, GM, system messages), run at
the start of the phase (K124, amended). For every Phase 2 wire field that carries a code it says which
client enum it is, where the evidence allows a link; where no enum fits it says so; it lists the Phase 2
enums no field uses yet with their likely owner. The links are pinned by
`tools/ro-codegen/tests/enum_links.rs` (exact values).

Sources: `catalog/enums/rise/*.toml`, `catalog/enums/blueprint.toml`, `catalog/enums/engine/*.toml`, the
dump `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (prototype `docs/`; parameter types of
the RPCs), the SDK header, the Phase 2 RE (`docs/phase-2/re/*.md`, including the peer's Task 8a batch 2
and Task 16b blocks), `docs/phase-2/official-session.md`, `docs/phase-2/row-triage.md`.

## 1. Wire fields that carry a code

| Field | Enum | Since | Evidence | Status |
|---|---|---|---|---|
| Socket.IO c2s `chatMessage.MessageType`, s2c `chatMessage.MessageType` | `EMessageType` (1 Say, 2 Yell, 6 Whisper, 8 Global, …) | Task 15 | live-verified values; K126 delivery | verified |
| Socket.IO s2c `chatMessage.PlayerNation` | `Nation` (1 Karus, 2 Elmorad) | **Task 41** | the client's social message struct `SMessage` has exactly the keys of this event (`MessageType` enum:EMessageType, `ChannelID`, `FromSocialID`, `PlayerName`, `Message`, `Nation` enum:Nation) | verified (struct) |
| TCP 0x27 `user_nation`, in each of the 8 records that carry it (`chat_party_message`, `chat_say_receive`, `chat_yell_receive`, `chat_general_receive`, `chat_clan_receive`, `chat_private_receive`, `chat_gm_message_27`, `chat_gm_message_28`) | `Nation` | **Task 41** | the handler's parameter is named `userNation` and picks the name colour by nation; the records themselves stay guessed (never captured) | name only: the link rests on the parameter name, weaker than the `SMessage` struct evidence of `chatMessage.PlayerNation`; the records stay guessed |
| UDP `SocialSystemComponent_C.Client_ReceiveSystemMessage.SystemMessageType` | `MMO_ESystemMessageType` (1 Alert) | Task 16 | the zone-entry line of the reference capture carries 1 (Alert); 4 bits | observed |
| UDP `Server_GmChangeGmMode.NewGmMode`, `ModularPlayerCharacter_C.MulticatNewGmMode.NewGmMode` | `EGmModeType` (0 NoGmMode, 1 HideGmMode, 2 FxGmMode, 3 GmMode) | catalog | dump parameter types; K121 U-7 | verified |
| UDP `Server_GmUpdatePlayerAuthority.NewAuthority`, `Client_UpdatePlayerAuthority.NewAuthority`; TCP 0x03/0x01 `m_bAuthority`, 0x31 `PlayerInfoDb.Authority` | `AuthorityTypes` (0 GM, 1 player, 11 muted, 12 attack disabled, 250 limited GM, 255 banned) | catalog / Phase 1 | dump; K94 P4 | verified |
| UDP `Server_GmChangeNation.NewNation` | `Nation` | catalog | dump | verified |
| TCP s2c 0x02/0x02 `smooth_sync_state.movement_mode` (and c2s 0x02) | `EMovementMode` | catalog | SmoothSync+0x5F9 | verified |
| TCP 0x03/0x06 `clan_authority` | `ECLANYETKI` | catalog | NativePlayerState.ClanYetki | verified |
| TCP 0x29 `equip_slot_type` | `EquipmentType` | catalog | live | verified |
| `ZoneInfo.m_zoneType` (0x35, chat area), `content.zone_definition.zone_type` | `ZoneAbilityType` | catalog | SDK | verified |

## 2. Codes without a client enum

| Field | Finding |
|---|---|
| TCP s2c 0x38 `reject_reason` | no enum: the client handler `FUN_14562EC20` switches on 1 (HP too low), 2 and 3 (damage within 3.0 s, two timers) and a default (`[Err-%d]`); the texts are wide-string literals in the switch (peer Task 8a batch 2). The values stay in the field's `meaning`; Task 25/27 choose them. |
| TCP c2s 0x05/0x03 `destination_index` (was `gate_request_byte` / `string_kind`; Task 27) | no enum: it is the 0-based position of the chosen destination in the gate's menu (`map_gate_destination.list_index`; 5 of 5 accepted captured requests, Task 27), not a selector; `EGateObjectType` and `EDoTeleportType` do not apply. |
| TCP 0x02 / 0x05 `actor_kind` | a registry selector of the client (0x02: 0 = player, 1 = a non-player kind; 0x05: 0x64 selects registry 1). Candidate `UnitType` for 0x02 (0 UnitPlayer, 1 UnitNPC) by value only — not linked. |
| TCP s2c 0x01 `result_code` | a flag the login BP event receives; no enum. The "Teleport Wait" refusal is a text (`?ErrorMessage=Teleport Wait?ReLogin=1`, fact `tcp.login.refusal_teleport_wait`). |
| `BeaconTeleportUser.TeleportError` | a string (empty = success; peer Task 16b D), not a code. |
| UDP `ClientAdjustPosition.ServerMovementMode` | the engine's packed movement mode (`UCharacterMovementComponent::PackNetworkMovementMode`: an `EMovementMode` plus the ground-mode or custom-mode bits), not a plain `EMovementMode`; no link (Task 22 owns the row, conditional on Task 37). |

## 3. Candidates (value match only, not linked)

| Field | Candidate enum | Why only a candidate |
|---|---|---|
| UDP `Server_JoinChannelID.ChannelType` (phase 6) | `RiseOnline_EChannelTypes` / `MMO_EChannelTypes` (0 General, 1 Trade, 2 Party, 3 Guild) | the dump gives a ByteProperty without its enum; the values fit the chat channels (controller ruling: candidate, no link) |
| UDP `ClientUpdatePlayerAuthorityBp.NewAuthority` (phase 8) | `AuthorityTypes` | same parameter name as `Client_UpdatePlayerAuthority`, whose type is the enum; the Bp variant is a plain ByteProperty in the dump |
| UDP `ClinetSendMessageType.TypeMessage` (phase 8) | `PlayerContorllerMessage` (0 DaulMode) | a ByteProperty; one-value enum of the controller; no capture |
| UDP `Server_GmGiveRewardEx.iRewardType` (phase 3, K129) | (`EGMCommandType` reward entries 10–13?) | values unknown; no capture |

## 4. Phase 2 enums no field uses yet

| Enum | Values | Likely owner | Note |
|---|---|---|---|
| `EDoTeleportType` | 0 None, 1 Channel, 2 Gate | Tasks 27, 28 (server-side kind of a transfer) | no wire field carries it: `BeaconTeleportUser` has no type member |
| `EGateObjectType` | 0 None, 1 Teleport, 2 Skill | Task 27 | the gate actor's own type; not on the wire |
| `SpecialRegionInfo` | 0 RegionTeleportDisbaled, … | Task 25 (town return / teleport refused inside a region; `content.map_region`) | data, not wire |
| `EChatChannel`, `EChatChannelType`, `EChatMessageType` | the client's chat UI channels | Task 18 (reference only) | the wire uses `EMessageType`; no field carries these |
| `ENativeSystemMessageType`, `RiseOnline_ESystemMessageType` | same values as `MMO_ESystemMessageType` | — | duplicates of the linked enum (Task 16 picked the Blueprint one) |
| `RiseOnline_ECommandType`, `EGMCommandType` | command and GM-command kinds | Task 29 (names of the admin/GM commands) | `Server_ExecuteServerCommand` carries an `FName`, the GM RPCs are one RPC per command |
| `EWalkType` | 0 Sprint, 1 Walk, 2 SitDown, 3 Mound | Task 23 (server-side walk type of the speed check) | not on the wire (R-10: walk/run is a native speed swap) |
| `EStateMove`, `EMoveDirection` | client movement/animation states | — | not on the wire |
| `EPlayerStateMessageType`, `EReportType` | party/clan state messages; report kinds | Phase 6 | `ReportPMChat` carries three strings, no type |
| `EObjectErrorMessageType` | object possession errors | Phases 4, 7 | |
| `ETravelFailure`, `ENetworkFailure`, `ENetCloseResult`, `ETravelType`, `ETeleportType` | engine | Phase 8 (NMT Failure/CloseReason) | `ETeleportType` is the engine's physics teleport flag, not a game teleport |
| `ELoginGateFailure`, `ELoginGateState` | the login web gate | — | browser challenge UI, not a zone message |

## 5. Structs, classes and data tables

| Item | State | Owner |
|---|---|---|
| `SMessage` (struct) | the client's social message: the keys of the Socket.IO `chatMessage`; `MessageType` enum:EMessageType, `Nation` enum:Nation | Task 18 (reference for the s2c shape) |
| `BeaconTeleportUser` (struct) | members known; their meanings are in the peer's Task 16b block D (`TeleportGuid` = TeleportHash, secret; `ZoneID` destination zone number; `ZonePort` UDP port, TCP = +20000; `ZoneKanalID` channel id) but not yet in the catalog | Task 16b / 27 |
| `ZoneNetworkChannel`, `ChannelSpesificRulesData` (structs) | meanings set (Task 16); `IsRowEnable` = the ROW Assistant may run on the channel (Phase 4 Task 33) | Task 17 |
| `SocialGameState_C.zoneChannelInfo` (class property) | RepLayout handle 27 (prototype) vs 73 (build layer) open; session 2 captured the channel-2 UDP | Task 16b / 17 |
| `ModularPlayerCharacter_C` remote-open properties (class) | the remote pawn's property set and relevancy facts | Task 19 |
| `MMOPlayerState_C` (class) | owner-only (R-15): never opened for another player | Task 19 |
| `SKILLSHOTCUT` (struct) | added by Task 11 (RPC 304, 0x31) | Task 11 |
| `ZoneInfo` (struct) | linked (`ZoneAbilityType`) | Tasks 17, 24 |
| `ServerListInfo` | not a catalog struct: the in-game server list of the travel window (clan Socket.IO `teleport-event`, K121 U-6) | Phase 6 (Task 18a moved) |
| Content tables `zone_definition`, `zone_map`, `map_gate`, `map_gate_destination`, `teleport_gate`, `map_start_point` | enum columns typed (`room_type`, `zone_type`, `event_room_type`, `dungeon_type`, `nation`, `town_nation`); `teleport_gate` holds no code | Task 9 (done) |

## 6. Rows taken back to Phase 2

`SocialSystemComponent_C.Client_GetSpecificCommandStatus` and `Server_GetSpecificCommandStatus` (moved to
phase 8 by Task 35 as a chat-command path): the six parameters of the answer are the rules of
`ChannelSpesificRulesData` in the same order (`RowAssistActive` = `IsRowEnable`, then the five
`…Disabled` flags), so the pair is the channel-rules status query. Back in phase 2, owner Task 17
(controller ruling); `docs/phase-2/row-triage.md` says so. Whether the official client and server use the
pair is not captured (Tasks 13, 36).

**Update (K136, Phase 2 acceptance):** neither side ever sent the pair, officially or to our server, so
both rows moved to phase 8 again. The parameter meanings above stay in the catalog
(`enum_links.rs` `the_channel_rule_status_rows_carry_the_channel_rules`).
