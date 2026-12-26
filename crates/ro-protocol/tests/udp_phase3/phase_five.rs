//! The parameter blocks of the Phase 5 RPCs (R-PROTO-8, Phase 5 close audit D-2): every implemented
//! Phase 5 RPC round trips to its last bit, every shorter prefix is refused, and a code outside its
//! enum is refused, never a panic. The party calls are checked in `party.rs`
//! (`the_party_calls_round_trip`) and the three level visibility calls in
//! `ro-game::udp_join` (`the_six_rows_come_back_and_refuse_a_cut_message`, their `LevelVisibilityInfo`
//! and `FName` forms); together with the cases here they are every implemented Phase 5 RPC of the
//! matrix. Values are constructed (R-PROTO-9).

use super::*;

use ro_protocol::matrix::Impl;

/// The implemented Phase 5 RPCs whose round trip and refusals are checked by another test.
const ELSEWHERE: [&str; 7] = [
    // `party.rs`, `the_party_calls_round_trip`.
    "MMOPlayerState_C.ClinetRemovePartFrame",
    "MMOPlayerState_C.ClinetSendInsertPartFrame",
    "MMOPlayerState_C.ClinetSendPartFrame",
    "MMOPlayerState_C.ClinetStatePartyInvite",
    // `ro-game` `udp_join/streaming.rs`, `the_six_rows_come_back_and_refuse_a_cut_message`.
    "MMOPlayerController_C.ClientAckUpdateLevelVisibility",
    "MMOPlayerController_C.ServerUpdateLevelVisibility",
    "MMOPlayerController_C.ServerUpdateMultipleLevelsVisibility",
];

/// `EQuestSystemType::DynamicWheelQuest` in its 3 bits, and 7, which the enum (0 to 3) does not have.
const WHEEL: W = W::Enum(2, 3, Some(7));

/// One `QuestStatusCPP`: the quest, then its `QuestTaskStatus` (the completed flag, the 25 kill
/// counters, the acceptance and completion dates, the count, the repeat and expiry dates, the hash,
/// the group).
fn quest_status(quest: u64) -> Vec<W> {
    /// 2026-12-19 00:00 UTC as `FDateTime` ticks.
    const TICKS: u64 = 639_332_352_000_000_000;
    let mut out = vec![W::Obj(quest), W::Int(1, 32)];
    out.extend((1..=25).map(|kills| W::Int(kills, 32)));
    out.extend([
        W::Int(TICKS, 64),
        W::Int(TICKS + 10_000_000, 64),
        W::Int(3, 32),
        W::Int(TICKS + 20_000_000, 64),
        W::Int(TICKS + 30_000_000, 64),
        W::Int(123_456, 32),
        W::Int(2, 8),
    ]);
    out
}

/// The `AddInfoLogWindow` text: flags, the history type `history`, namespace, key, source.
fn source_text(history: u64) -> Vec<W> {
    vec![
        W::Int(8, 32),
        W::Int(history, 8),
        W::Str("ns"),
        W::Str("key"),
        W::Str("The quest is not done."),
    ]
}

/// The `AddInfoLogWindow` parameters with the text of history type `history` and the red line colour.
fn info_log(history: u64) -> Vec<W> {
    let mut out = vec![W::Send];
    out.extend(source_text(history));
    out.extend([
        W::Send,
        W::F32(1.0),
        W::F32(0.000_304),
        W::F32(0.000_304),
        W::F32(1.0),
    ]);
    out
}

/// Every implemented Phase 5 RPC but those of [`ELSEWHERE`], with a parameter block in which every
/// parameter is sent, by class and then catalog name.
fn phase_five_cases() -> Vec<Case> {
    use mmo_player_controller_c as pc;
    use modular_player_character_c as mc;
    use social_system_component_c as sc;
    let mut cases = vec![
        case!(
            pc::ClientCanSpinRandomDynamicQuestStatusParams,
            [W::Send, WHEEL, W::Bool(true)]
        ),
        case!(
            pc::ClientGetRandomDynamicQuestRequestParams,
            [W::Bool(true), W::Send, WHEEL, W::Send, W::Obj(42)]
        ),
        case!(
            pc::NativeServerPlayerSkillQuestParams,
            [W::Send, W::Obj(42), W::Send, W::Int(2, 8)]
        ),
        case!(
            pc::OpenClinetPlayerSkillQuestParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(pc::ServerCanSpinRandomDynamicQuestParams, [W::Send, WHEEL]),
        case!(
            pc::ServerGetRandomDynamicQuestParams,
            [W::Bool(true), W::Send, WHEEL]
        ),
        case!(
            mc::AcceptQuestParams,
            [W::Send, W::Obj(42), W::Send, W::Obj(44)]
        ),
        case!(mc::AddInfoLogWindowParams, []),
        case!(
            mc::ClientCraftingProcessSpeedChangeParams,
            [W::Send, W::Int(3, 8)]
        ),
        case!(mc::ClinetCoplateAcceptQuestParams, [W::Send, W::Int(4, 32)]),
        case!(mc::ClinetGiveQuestParams, [W::Send, W::Int(3, 32)]),
        case!(mc::ClinetNewAcceptQuestParams, []),
        case!(
            mc::ClinetRecvSkillOpenParams,
            [
                W::Send,
                W::Int(2, 16),
                W::Int(123_456, 32),
                W::Int(654_321, 32)
            ]
        ),
        case!(mc::ClinetUpdateAcceptedQuestParams, []),
        case!(mc::GetServerQuestParams, []),
        case!(mc::RandomizeQuestAcceptClientParams, [W::Send, W::Obj(42)]),
        case!(mc::SendClinetUpdateQuestTaskParams, []),
        case!(mc::ServerGiveQuestParams, [W::Send, W::Obj(42)]),
        case!(
            mc::ServerTeleportQuestSlotParams,
            [
                W::Send,
                W::Obj(42),
                W::Send,
                W::Int(1, 32),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            mc::TurnInQuestParams,
            [
                W::Send,
                W::Obj(42),
                W::Send,
                W::Int(1, 32),
                W::Send,
                W::Obj(44),
                W::Bool(true)
            ]
        ),
        case!(mc::UpdateAcceptedCompletedQuestsParams, []),
        case!(mc::UpdateCompletedQuestInfoParams, []),
        case!(
            sc::ClientCharacterSkillTransferRequestResultParams,
            [
                W::Send,
                W::Int(4, 32),
                W::Send,
                W::Int(2, 16),
                W::Int(123_456, 32),
                W::Int(654_321, 32)
            ]
        ),
        case!(sc::ClinetPartyInviteUiParams, [W::Send, W::Str("ab")]),
        case!(sc::ServerCharacterSkillTransferRequestParams, []),
        case!(
            sc::ServerGmQuestOperationParams,
            [W::Send, W::Str("ab"), W::Send, W::Enum(1, 2, Some(3))]
        ),
        case!(sc::ServerPossesObjectParams, [W::Send, W::Obj(42)]),
    ];
    for case in &mut cases {
        let one = |index: u64| {
            let mut out = vec![W::Send, W::Int(index, 32), W::Send];
            out.extend(quest_status(42));
            out
        };
        let spec = match case.name {
            "AddInfoLogWindow" => info_log(0),
            "ClinetNewAcceptQuest" => {
                let mut out = vec![W::Send];
                out.extend(quest_status(42));
                out
            }
            "ClinetUpdateAcceptedQuest" => one(1),
            "SendClinetUpdateQuestTask" => one(2),
            "UpdateAcceptedCompletedQuests" => {
                let mut out = vec![W::Send, W::Int(1, 16)];
                out.extend(quest_status(42));
                out.extend([W::Send, W::Int(2, 16)]);
                out.extend(quest_status(44));
                out.extend(quest_status(46));
                out
            }
            "UpdateCompletedQuestInfo" => {
                let mut out = vec![W::Send, W::Int(2, 16)];
                out.extend(quest_status(44));
                out.extend(quest_status(46));
                out
            }
            _ => continue,
        };
        case.spec = spec;
    }
    cases
}

// covers: rpc:MMOPlayerController_C.Client_CanSpinRandomDynamicQuestStatus rpc:MMOPlayerController_C.Client_GetRandomDynamicQuestRequest
// covers: rpc:MMOPlayerController_C.NativeServerPlayerSkillQuest rpc:MMOPlayerController_C.OpenClinetPlayerSkillQuest
// covers: rpc:MMOPlayerController_C.Server_CanSpinRandomDynamicQuest rpc:MMOPlayerController_C.Server_GetRandomDynamicQuest
// covers: rpc:ModularPlayerCharacter_C.AcceptQuest rpc:ModularPlayerCharacter_C.AddInfoLogWindow
// covers: rpc:ModularPlayerCharacter_C.Client_CraftingProcessSpeedChange rpc:ModularPlayerCharacter_C.ClinetCoplateAcceptQuest
// covers: rpc:ModularPlayerCharacter_C.ClinetGiveQuest rpc:ModularPlayerCharacter_C.ClinetNewAcceptQuest
// covers: rpc:ModularPlayerCharacter_C.ClinetRecvSkillOpen rpc:ModularPlayerCharacter_C.ClinetUpdateAcceptedQuest
// covers: rpc:ModularPlayerCharacter_C.GetServerQuest rpc:ModularPlayerCharacter_C.RandomizeQuestAccept_Client
// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateQuestTask rpc:ModularPlayerCharacter_C.ServerGiveQuest
// covers: rpc:ModularPlayerCharacter_C.Server_TeleportQuestSlot rpc:ModularPlayerCharacter_C.TurnInQuest
// covers: rpc:ModularPlayerCharacter_C.UpdateAcceptedCompletedQuests rpc:ModularPlayerCharacter_C.UpdateCompletedQuestInfo
// covers: rpc:SocialSystemComponent_C.Client_CharacterSkillTransferRequestResult rpc:SocialSystemComponent_C.ClinetPartyInviteUI
// covers: rpc:SocialSystemComponent_C.Server_CharacterSkillTransferRequest rpc:SocialSystemComponent_C.Server_GmQuestOperation
// covers: rpc:SocialSystemComponent_C.Server_PossesObject
#[test]
fn every_phase_five_rpc_parameter_block_round_trips() {
    let mut checked = 0;
    let mut empty = 0;
    for case in phase_five_cases() {
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r)
            .unwrap_or_else(|e| panic!("{}.{}: {e}", case.class, case.name));
        assert_eq!(r.position(), n, "{}.{}: bits left", case.class, case.name);
        let m = back.num_bits();
        assert_eq!(
            bits_of(&back.finish(false), m),
            bits_of(&bytes, n),
            "{}.{}",
            case.class,
            case.name
        );
        if n == 0 {
            empty += 1;
        }
        checked += 1;
    }
    // Vacuum guard: the 34 implemented Phase 5 RPCs less the 7 of `ELSEWHERE`; two of them
    // (`GetServerQuest`, `Server_CharacterSkillTransferRequest`) have no parameter.
    assert_eq!(checked, 27);
    assert_eq!(empty, 2);
}

#[test]
fn a_short_phase_five_block_and_a_code_outside_its_enum_are_refused() {
    let mut refused_prefixes = 0;
    let mut refused_enums = 0;
    for case in phase_five_cases() {
        let (bytes, n) = write(&case.spec);
        for k in 0..n {
            let mut r = BitReader::new(&bytes, k);
            assert!(
                (case.roundtrip)(&mut r).is_err(),
                "{}.{}: a block of {k} of {n} bits decodes",
                case.class,
                case.name
            );
            refused_prefixes += 1;
        }
        for (at, piece) in case.spec.iter().enumerate() {
            if let W::Enum(_, width, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, width, None);
                let (bytes, n) = write(&spec);
                let result = (case.roundtrip)(&mut BitReader::new(&bytes, n));
                assert!(
                    matches!(result, Err(DecodeError::InvalidEnum { .. })),
                    "{}.{}: code {bad} decodes",
                    case.class,
                    case.name
                );
                refused_enums += 1;
            }
        }
    }
    // The quest system of the four wheel calls and the GM quest operation.
    assert_eq!(refused_enums, 5);
    assert!(refused_prefixes > 5_000, "vacuum guard: {refused_prefixes}");
}

/// The refused turn-in line is a source text (`ETextHistoryType::Base`); any other history type is
/// refused, never read as one.
#[test]
fn an_info_log_line_that_is_no_source_text_is_refused() {
    use modular_player_character_c::AddInfoLogWindowParams;
    let (bytes, n) = write(&info_log(0));
    let read = AddInfoLogWindowParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    let text = read
        .log_string
        .as_ref()
        .map(|t| t.source.to_text().unwrap());
    assert_eq!(
        text.as_deref(),
        Some("The quest is not done."),
        "vacuum guard"
    );
    let (bytes, n) = write(&info_log(1));
    let result = AddInfoLogWindowParams::decode(&mut BitReader::new(&bytes, n));
    assert!(
        matches!(result, Err(DecodeError::Unsupported { .. })),
        "{result:?}"
    );
}

#[test]
fn the_phase_five_cases_are_the_implemented_phase_five_rpcs_of_the_matrix() {
    let phase_five: BTreeSet<String> = matrix::rpc_keys()
        .iter()
        .filter(|(_, _, id)| {
            matrix::record(id).is_some_and(|r| r.phase == 5 && r.impl_state == Impl::Implemented)
        })
        .map(|(class, name, _)| format!("{class}.{name}"))
        .collect();
    let checked: BTreeSet<String> = phase_five_cases()
        .iter()
        .map(|c| format!("{}.{}", c.class, c.name))
        .collect();
    let elsewhere: BTreeSet<String> = ELSEWHERE.iter().map(|id| (*id).to_owned()).collect();
    assert!(checked.is_disjoint(&elsewhere));
    let both: BTreeSet<String> = checked.union(&elsewhere).cloned().collect();
    assert_eq!(both, phase_five);
    assert_eq!(phase_five.len(), 34, "vacuum guard");
}
