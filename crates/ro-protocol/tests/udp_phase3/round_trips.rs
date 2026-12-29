//! The parameter blocks of the Phase 3 RPCs: every case round trips, the moved rows keep their codec,
//! the refusals, the matrix rows and the captured gold change, loot and shop parameters.

use super::*;

#[test]
fn every_phase_three_rpc_parameter_block_round_trips() {
    let mut checked = 0;
    for case in cases() {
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
        checked += 1;
    }
    // 120 cases until Task 19 moved `MoveInventoryStackClinet` on to phase 8 (G-P3-44); 119 until
    // Task 24 moved its nine UDP rows on (G-P3-72, `the_rpcs_moved_to_phase_eight_keep_their_codec`);
    // 110 until Task 26 moved three more (fix round 1); 107 until it moved `ClinetDeatNotice` (fix
    // round 2, G-P3-97); 106 until Task 27 moved five rows on (three to phase 8, two to phase 6;
    // G-P3-100 … 103); Task 30 gave `OpenLootContainer` a codec (G-P3-35) and moved
    // `LootNotificationMultiCast` to phase 6 (G-P3-121); 101 until Task 32 moved six GM rows on to
    // phase 8 (R-PROTO-1); 95 until the final review moved fourteen rows with a codec on to phase 8
    // and the three bag rows to phase 4 (K171 (5)); 78 until Phase 4 Task 23 moved `MoveItemFailed`
    // on to phase 8 (RE-24).
    assert_eq!(checked, 77);
}

/// The moved RPCs that K363 carried on from phase 8 to phase 9 (K366 (5)): the official server sends
/// them; Phase 9 researches and builds them (`docs/superpowers/plans/2026-12-22-phase-8-hardening.md`,
/// "Carried to Phase 9"). `multiCastRunMontage` stays in phase 9 by K368 (4): it is not in this build
/// (removed from the client in build 2026-12-17), and the matrix closes no row for that. K371 moved
/// three more GM rows to phase 9: the class-to-class damage override (an RE row) and the two
/// `/ReLoadMagic` calls (Phase 9 builds the reload of the skill tables). K398 (1) and K401 (4) closed
/// `ClinetDeatNotice` and the player's `Multi_PlayMontage` as never sent ([`SENT_BACK_AS_NEVER_SENT`]).
const CARRIED_TO_PHASE_NINE: [&str; 7] = [
    "rpc:ModularPlayerCharacter_C.ClientGetTargetPlayer",
    "rpc:ModularPlayerCharacter_C.multiCastRunMontage",
    "rpc:ModularPlayerCharacter_C.SendMyInfo",
    "rpc:ModularPlayerCharacter_C.SendSkillPoint",
    "rpc:SocialSystemComponent_C.Server_ChangeDamageOverrideByClassToClass",
    "rpc:SocialSystemComponent_C.ReloadMagicClinet",
    "rpc:SocialSystemComponent_C.Server_SocialCommand_ReloadMagic",
];

/// The moved rows that K383 carried to phase 9 because they were open at the close of their phase
/// (P9-533): five phase 8 rows of the final review and the phase 6 loot notice; K403 (1) sent the skill
/// cooldown change back to phase 8 as never sent (its client body is an empty stub). K398 (1) and K401 (4)
/// closed the loot notice and the two NPC calls as never sent ([`SENT_BACK_AS_NEVER_SENT`]).
/// The carried rows K408 (2) moved on to phase 11 at the close of Phase 9: still not implemented and tested.
const MOVED_TO_PHASE_ELEVEN: [&str; 2] = [
    "rpc:ModularPlayerCharacter_C.ClientGetTargetPlayer",
    "rpc:SocialSystemComponent_C.ReloadMagicClinet",
];

const K383_CARRIED: [&str; 2] = [
    "rpc:NPC_C.MultiCastAlanEmiter",
    "rpc:NPC_C.MultiCastAlanNiagra",
];

/// The carried rows that K398 (1) and K401 (4) closed as never sent (never in the six official sessions
/// of 2026-12-22 to 2026-12-26 nor in the 15 before, although their trigger happened there): each went
/// back to the phase it was carried from, the way earlier never-sent decisions did, with its decision.
const SENT_BACK_AS_NEVER_SENT: [(&str, u8, &str); 5] = [
    ("rpc:ModularPlayerCharacter_C.ClinetDeatNotice", 8, "K398"),
    ("rpc:ModularPlayerCharacter_C.Multi_PlayMontage", 8, "K401"),
    ("rpc:NPC_C.Multi_PlayMontage", 8, "K398"),
    ("rpc:NPC_C.Multi_PlaySound", 8, "K398"),
    (
        "rpc:ModularPlayerCharacter_C.LootNotificationMultiCast",
        6,
        "K401",
    ),
];

/// The phase and the never-sent decision of a row of [`SENT_BACK_AS_NEVER_SENT`]; the decision is
/// checked against the catalog's `never_sent` table.
fn sent_back(id: &str) -> Option<u8> {
    let &(_, phase, decision) = SENT_BACK_AS_NEVER_SENT.iter().find(|(r, _, _)| *r == id)?;
    let row = ro_protocol::refusal::never_sent()
        .iter()
        .find(|n| n.record == id)
        .unwrap_or_else(|| panic!("{id}: not in the never_sent table"));
    assert_eq!(row.decision, decision, "{id}");
    Some(phase)
}

/// The RPCs Tasks 24 (G-P3-72), 26, 27 (G-P3-100, 101) and 32 and the final review (K171 (5))
/// moved to phase 8 keep their codec: each round trips, every shorter prefix is refused, and each
/// is a phase 8 row, or a phase 9 row when K363 carried it on or K371 moved it
/// ([`CARRIED_TO_PHASE_NINE`]).
// covers: rpc:SocialSystemComponent_C.Client_GMAddAttackDamageEvent rpc:SocialSystemComponent_C.Server_ChangeDamageOverrideByClassToClass
// covers: rpc:SocialSystemComponent_C.Server_GmGiveRewardEx rpc:SocialSystemComponent_C.Server_UpdateForceAttackDamageGMEvent
// covers: rpc:SocialSystemComponent_C.SetTargetAttackRateDeffence rpc:SocialSystemComponent_C.SetTargetResistances
// covers: rpc:CharacterHelperComponent_C.TownForce rpc:ModularPlayerCharacter_C.MoveItemFailed
// covers: rpc:ModularPlayerCharacter_C.ClinetDeatNotice
// covers: rpc:MMOPlayerController_C.ServerPlayerAnFx rpc:ModularPlayerCharacter_C.ClientGetTargetPlayer
// covers: rpc:ModularPlayerCharacter_C.Multi_PlayMontage rpc:ModularPlayerCharacter_C.multiCastRunMontage
// covers: rpc:ModularPlayerCharacter_C.serverRunMontage rpc:SocialSystemComponent_C.Client_GetTargetAttackRateDeffence
// covers: rpc:SocialSystemComponent_C.Client_GetTargetResistances rpc:SocialSystemComponent_C.GetTargetAttackRateDeffence
// covers: rpc:SocialSystemComponent_C.GetTargetResistances rpc:MMOPlayerState_C.ClinetSendPlayerLevel
// covers: rpc:ModularPlayerCharacter_C.SendMyInfo rpc:ModularPlayerCharacter_C.SendSkillPoint
// covers: rpc:MMOPlayerController_C.ItemBoxRec rpc:ModularPlayerCharacter_C.Client_UpdateSkillCooldownReduceOrAdd
// covers: rpc:ModularPlayerCharacter_C.LootItemSpecial rpc:ModularPlayerCharacter_C.TryToLootBoxSpecialbox
// covers: rpc:NPC_C.MultiCastAlanEmiter rpc:NPC_C.MultiCastAlanNiagra
// covers: rpc:NPC_C.Multi_PlayMontage rpc:NPC_C.Multi_PlaySound
// covers: rpc:SocialSystemComponent_C.Client_ExchangeItemRunResult rpc:SocialSystemComponent_C.ReloadMagicClinet
// covers: rpc:SocialSystemComponent_C.Server_RecastSavedMagic rpc:SocialSystemComponent_C.Server_SocialCommand_ReloadMagic
#[test]
fn the_rpcs_moved_to_phase_eight_keep_their_codec() {
    let mut checked = 0;
    let mut carried = 0;
    let mut k383 = 0;
    let mut never_sent = 0;
    for case in moved_cases() {
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r)
            .unwrap_or_else(|e| panic!("{}.{}: {e}", case.class, case.name));
        assert_eq!(r.position(), n, "{}.{}: bits left", case.class, case.name);
        let m = back.num_bits();
        assert_eq!(bits_of(&back.finish(false), m), bits_of(&bytes, n));
        for k in 0..n {
            assert!((case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err());
        }
        let id = format!("rpc:{}.{}", case.class, case.name);
        let want = if CARRIED_TO_PHASE_NINE.contains(&id.as_str()) {
            carried += 1;
            if MOVED_TO_PHASE_ELEVEN.contains(&id.as_str()) {
                11
            } else {
                9
            }
        } else if K383_CARRIED.contains(&id.as_str()) {
            k383 += 1;
            9
        } else if let Some(phase) = sent_back(&id) {
            never_sent += 1;
            phase
        } else {
            8
        };
        assert_eq!(matrix::record(&id).map(|r| r.phase), Some(want), "{id}");
        checked += 1;
    }
    // Vacuum guard: the nine rows of Task 24, the four of Task 26, the three of Task 27, the six
    // of Task 32 and the fourteen of the final review (K171 (5)), less `AIFlyAtack` (Phase 4 Task 38c), `TyLooatMagic` (Phase 4
    // Task 31 took it back to phase 4), `Client_ExchangeItemRunResult` (the play-test fix of 2026-12-23 took it back)
    // and `Client_TeleportBlockStatusRep` (Phase 6 took it back with `TP Block`, P9-152). K363
    // carried six of them on to phase 9 and K371 moved three more there; K383 carried five more (P9-533).
    // K398 (1) and K401 (4) sent four of them back to phase 8 as never sent (the fifth, the loot notice,
    // is a row of `the_rows_moved_out_of_phase_three_keep_their_codec`).
    assert_eq!(checked, 32);
    assert_eq!(carried, CARRIED_TO_PHASE_NINE.len());
    assert_eq!(k383, K383_CARRIED.len());
    assert_eq!(never_sent, SENT_BACK_AS_NEVER_SENT.len() - 1);
}

/// The bag rows the final review moved to their owning phase 4 keep their codec (K171 (5),
/// G-P3-41): each round trips, every shorter prefix is refused, a bag operation outside its enum is
/// refused, and each is a phase 4 row, but `RobBagExpansionSlots`, a GM tool of phase 8 (K210 (5),
/// Phase 4 Task 35).
#[test]
fn the_bag_rows_moved_to_phase_four_keep_their_codec() {
    let mut checked = 0;
    let mut refused_enums = 0;
    for case in moved_to_four_cases() {
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r)
            .unwrap_or_else(|e| panic!("{}.{}: {e}", case.class, case.name));
        assert_eq!(r.position(), n, "{}.{}: bits left", case.class, case.name);
        let m = back.num_bits();
        assert_eq!(bits_of(&back.finish(false), m), bits_of(&bytes, n));
        for k in 0..n {
            assert!((case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err());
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
        let id = format!("rpc:{}.{}", case.class, case.name);
        let phase = if case.name == "RobBagExpansionSlots" {
            8
        } else {
            4
        };
        assert_eq!(matrix::record(&id).map(|r| r.phase), Some(phase), "{id}");
        checked += 1;
    }
    // Vacuum guard: `ClinetBagProcess`, `RobBagExpansionSlots` and `ServerBagProcess`, and the
    // enums they carry (the bag operation, the rune slot members of the slot information).
    assert_eq!(checked, 3);
    assert!(refused_enums >= 2, "{refused_enums}");
}

/// The premium rows (Phase 4 Task 14): each round trips, every shorter prefix and a result code
/// outside its enum are refused, and each is an implemented phase 4 row.
#[test]
fn the_premium_rows_round_trip() {
    /// 2026-12-19 00:00 UTC as `FDateTime` ticks.
    const TICKS: u64 = 639_332_352_000_000_000;
    // Two `PREMIUM_MAININFO`: kind, server, end.
    let infos = [
        W::Send,
        W::Int(2, 16),
        W::Int(3, 8),
        W::Int(0, 8),
        W::Int(TICKS, 64),
        W::Int(5, 8),
        W::Int(1, 8),
        W::Int(TICKS + 10_000_000, 64),
    ];
    let mut result = vec![
        W::Send,
        W::Enum(4, 3, Some(7)),
        W::Send,
        W::Int(3, 8),
        W::Send,
        W::Int(1_797_638_400, 32),
    ];
    result.extend(infos);
    let mut change = vec![W::Send, W::Int(3, 8), W::Send, W::Int(1_797_638_400, 32)];
    change.extend(infos);
    // `PREMIUM_INFOEX`: active, kind, address, kind, label, end.
    change.extend([
        W::Send,
        W::Bool(true),
        W::Int(6, 8),
        W::Str("ab"),
        W::Int(6, 8),
        W::Str("PREMIUM CAFE"),
        W::Int(TICKS, 64),
    ]);
    let mut cases = [
        case!(
            mmo_player_controller_c::ServerSwitchPremiumTypeParams,
            [W::Send, W::Int(2, 8)]
        ),
        case!(mmo_player_controller_c::ClientSwitchPremiumResultParams, []),
        case!(
            social_system_component_c::ClientPremiumStateChangeParams,
            []
        ),
    ];
    cases[1].spec = result;
    cases[2].spec = change;
    let mut refused_enums = 0;
    for case in &cases {
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r)
            .unwrap_or_else(|e| panic!("{}.{}: {e}", case.class, case.name));
        assert_eq!(r.position(), n, "{}.{}: bits left", case.class, case.name);
        let m = back.num_bits();
        assert_eq!(bits_of(&back.finish(false), m), bits_of(&bytes, n));
        for k in 0..n {
            assert!((case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err());
        }
        for (at, piece) in case.spec.iter().enumerate() {
            if let W::Enum(_, width, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, width, None);
                let (bytes, n) = write(&spec);
                let result = (case.roundtrip)(&mut BitReader::new(&bytes, n));
                assert!(matches!(result, Err(DecodeError::InvalidEnum { .. })));
                refused_enums += 1;
            }
        }
        let id = format!("rpc:{}.{}", case.class, case.name);
        assert_eq!(matrix::record(&id).map(|r| r.phase), Some(4), "{id}");
    }
    assert_eq!(refused_enums, 1, "vacuum guard");
}

/// The rows Tasks 27 and 30 moved to another phase keep their codec: Task 27's
/// `Client_ResetPointCallback` (G-P3-102: its `EPointResetType` is the battle and action point
/// reset) and `SendClientActionPointsChange` (moved to phase 6, G-P3-103; phase 4 since the web shop
/// sends it, Phase 4 Task 28), and Task 30's `LootNotificationMultiCast` (G-P3-121: it carries the looter's name and
/// had 0 calls at the looted boxes of the official session; its audience is unknown).
/// Each round trips, every shorter prefix is refused, and each is a row of its phase.
// covers: rpc:ModularPlayerCharacter_C.Client_ResetPointCallback rpc:ModularPlayerCharacter_C.SendClientActionPointsChange
// covers: rpc:ModularPlayerCharacter_C.LootNotificationMultiCast
#[test]
fn the_rows_moved_out_of_phase_three_keep_their_codec() {
    let cases = [
        case!(
            modular_player_character_c::ClientResetPointCallbackParams,
            [W::Send, W::Enum(1, 2, None)]
        ),
        case!(
            modular_player_character_c::SendClientActionPointsChangeParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::LootNotificationMultiCastParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Str("ab")
            ]
        ),
    ];
    let phases = [6, 4, 6];
    assert_eq!(phases.len(), cases.len());
    let mut checked = 0;
    let mut never_sent = 0;
    for (case, phase) in cases.into_iter().zip(phases) {
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r).unwrap();
        assert_eq!(r.position(), n);
        let m = back.num_bits();
        assert_eq!(bits_of(&back.finish(false), m), bits_of(&bytes, n));
        for k in 0..n {
            assert!((case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err());
        }
        let id = format!("rpc:{}.{}", case.class, case.name);
        // the loot notice was open at the close of phase 6: K383 carried it to phase 9, and K401 (4)
        // sent it back to phase 6 as never sent
        let phase = match sent_back(&id) {
            Some(back) => {
                never_sent += 1;
                back
            }
            None => phase,
        };
        assert_eq!(matrix::record(&id).map(|r| r.phase), Some(phase), "{id}");
        checked += 1;
    }
    assert_eq!(never_sent, 1);
    assert_eq!(checked, 3);
}

#[test]
fn a_short_block_and_a_code_outside_its_enum_are_refused() {
    let mut refused_enums = 0;
    for case in cases() {
        let (bytes, n) = write(&case.spec);
        for k in 0..n {
            let mut r = BitReader::new(&bytes, k);
            assert!(
                (case.roundtrip)(&mut r).is_err(),
                "{}.{}: a block of {k} of {n} bits decodes",
                case.class,
                case.name
            );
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
    // The enums with room for a value outside them: the bag operation, the item deletion kinds,
    // the classes, the death notice kind, the nations, the skill kinds, the equipment slots, the
    // rune slot members.
    assert!(refused_enums >= 20, "{refused_enums}");
}

#[test]
fn the_cases_are_the_phase_three_rpcs_of_the_matrix() {
    let phase_three: BTreeSet<String> = matrix::rpc_keys()
        .iter()
        .filter(|(_, _, id)| matrix::record(id).is_some_and(|r| r.phase == 3))
        .map(|(class, name, _)| format!("{class}.{name}"))
        .collect();
    let with_codec: BTreeSet<String> = phase_three
        .iter()
        .filter(|id| {
            RPCS.iter()
                .any(|r| format!("{}.{}", r.class, r.name) == **id && r.has_codec)
        })
        .cloned()
        .collect();
    let checked: BTreeSet<String> = cases()
        .iter()
        .map(|c| format!("{}.{}", c.class, c.name))
        .collect();
    assert_eq!(checked, with_codec);
    let without: Vec<&String> = phase_three.difference(&with_codec).collect();
    assert_eq!(without, WITHOUT_CODEC);
    // The loot request on the wire is a Phase 3 row again (Task 17 took it back).
    assert!(phase_three.contains("ModularPlayerCharacter_C.LootItem"));
}

#[test]
fn the_gold_change_loot_and_shop_parameters_decode_as_captured() {
    use modular_player_character_c::{
        ChangeGoldClinetSendParams, ClientReceiveLootParams, DropItemSuccesParams, LootItemParams,
        SendServerShopBuyingParams,
    };
    // A gate cost as the official session 2026-12-12 sends it: Type 1, 5000, the gold left.
    let (bytes, n) = write(&[
        W::Send,
        W::Int(1, 8),
        W::Send,
        W::Int(5000, 64),
        W::Send,
        W::Int(1_700_998, 64),
    ]);
    assert_eq!(n, 139, "the captured gold change has 139 parameter bits");
    let gold = ChangeGoldClinetSendParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    assert_eq!(
        (gold.type_value, gold.new_gold, gold.current_gold),
        (Some(1), Some(5000), Some(1_700_998))
    );
    // A sale of an item worth nothing: the amount is not sent.
    let (bytes, n) = write(&[
        W::Send,
        W::Int(2, 8),
        W::Bool(false),
        W::Send,
        W::Int(9, 64),
    ]);
    let sale = ChangeGoldClinetSendParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    assert_eq!(sale.new_gold, None);

    // LootItem and its answer carry the box slot.
    let (bytes, n) = write(&[W::Send, W::Int(1, 32)]);
    let take = LootItemParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    let done = DropItemSuccesParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    assert_eq!((take.slot, done.slot), (Some(1), Some(1)));

    // A received item is one InventorySlotInfo of 572 bits: with its send bit and the Picket bit
    // the 574 parameter bits of the captured ClientReceiveLoot frames.
    let mut slot = vec![W::Send];
    slot.extend([606_700_000, 1, 20, 0, 0, 0].map(|v| W::Int(v, 32)));
    for _ in 0..4 {
        slot.extend([
            W::Bool(false),
            W::Bool(false),
            W::Enum(0, 6, None),
            W::Int(0, 32),
            W::Enum(0, 3, None),
            W::Enum(0, 2, None),
            W::Int(0, 32),
        ]);
    }
    slot.extend([W::Int(0, 64), W::Int(0, 8), W::Bool(false)]);
    let (bytes, n) = write(&slot);
    assert_eq!(n, 574);
    let loot = ClientReceiveLootParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    let item = loot.new_item.unwrap();
    assert_eq!(
        (item.item_num, item.amount, item.slot_number),
        (606_700_000, 1, 20)
    );
    assert!(!loot.picket);

    // The shop basket: a u16 count and BuyingPacket elements {ItemId, Count}.
    let (bytes, n) = write(&[
        W::Send,
        W::Int(2, 16),
        W::Int(391_010_000, 32),
        W::Int(1, 32),
        W::Int(391_010_000, 32),
        W::Int(100, 32),
        W::Send,
        W::Obj(77),
    ]);
    let buy = SendServerShopBuyingParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    let basket = buy.buying_packet.unwrap();
    assert_eq!(basket.len(), 2);
    assert_eq!((basket[1].item_id, basket[1].count), (391_010_000, 100));
    assert_eq!(buy.shop_npc.unwrap().net_guid, 77);
}
