//! The K129 moves to phase 3, the records assigned elsewhere and the closing of a phase.

use super::*;

/// The K129 move list of the Phase 3 plan (Task 1): inventory, equipment, NPC shop and money, drop and
/// loot, GM item commands. The id prefixes `MPC`, `SSC`, `PC` and `NPC` stand for the classes below.
const K129_MOVED_TCP: &[&str] = &[
    "tcp:0x30:server_move_inventory_stack",
    "tcp:0x30:inventory_refresh",
    "tcp:0x30:inventory_move_stack_result",
    "tcp:0x12:stat_pair_weight_report",
    "tcp:0x29:send_equip_item",
    "tcp:0x29:send_unequip_item",
    "tcp:0x29:equip_item_result",
    "tcp:0x29:unequip_item_result",
    "tcp:0x34:item_durability_update_self",
    "tcp:0x34:item_durability_update_actor",
];

/// `(class, RPC names)` of the K129 move list.
const K129_MOVED_RPCS: &[(&str, &[&str])] = &[
    (
        "ModularPlayerCharacter_C",
        &[
            // Inventory.
            "UpdateInventory",
            "MoveInventoryStackClinet",
            "MoveItemFailed",
            "DestroyInventoryStack",
            "DestroyInventoryStackClinet",
            "InventorySortServer",
            "UpdateSortInventory",
            "InventoryYenileServer",
            "InventoryFullError",
            "UseItemError",
            "UpdateInventoryNativeGiveItem",
            "UpdateInventoryNativeRobItemClinet",
            "ServerBagProcess",
            "ClinetBagProcess",
            "RobBagExpansionSlots",
            "AddDeleteItemLogCPP",
            // Equipment.
            "EquipItemRepair",
            "InventoryRepair",
            "MultiCastWeponDisable",
            // NPC shop and money.
            "SendServerShopBuying",
            "SendServerShopSelling",
            "BuyingError",
            "SellingError",
            "ChangeGoldClinetSend",
            "Client_GateTeleportCostError",
            // Drop and loot.
            "TryToLootBox",
            "TryToLootBoxSpecialbox",
            "TyLooatMagic",
            "LootItem",
            "LootItemSpecial",
            "OpenLootContainer",
            "ClientReceiveLoot",
            "ReceiveLoot",
            "LootNotificationMultiCast",
            "LootError",
            "DropItemSucces",
        ],
    ),
    ("MMOPlayerController_C", &["ItemBoxRec"]),
    (
        "SocialSystemComponent_C",
        &[
            "Server_ClearMyInventoryRequest",
            "Client_ClearInventoryUser",
            "Server_GetFreeShop",
            "Client_GetFreeShop",
            // From phase 8: the K55 test shop.
            "Server_TestShopGiveRewardItem",
            "Server_GetItemDropInfoOnServer",
            "Client_GetItemDropInfoOnServer",
            "Server_GmGiveRewardItem",
            "Server_GmGiveRewardEx",
            "Server_GmGetUserInventory",
            "Client_OutputInventoryDetails",
        ],
    ),
    // The copies on `NPC_C` that were at phase 4 (the phase-8 `Client_GateTeleportCostError` copy stays).
    (
        "NPC_C",
        &[
            "UpdateInventoryNativeGiveItem",
            "UpdateInventoryNativeRobItemClinet",
            "ServerBagProcess",
            "ClinetBagProcess",
            "RobBagExpansionSlots",
            "AddDeleteItemLogCPP",
            "ChangeGoldClinetSend",
            "ClientReceiveLoot",
        ],
    ),
];

#[test]
fn k129_moved_records_belong_to_phase_three() {
    let (c, matrix) = committed();
    let mut checked = 0usize;
    let ids = K129_MOVED_TCP.iter().map(|id| (*id).to_owned()).chain(
        K129_MOVED_RPCS
            .iter()
            .flat_map(|(class, names)| names.iter().map(move |n| format!("rpc:{class}.{n}"))),
    );
    let (mut moved_on, mut moved_to_six, mut moved_to_four, mut taken_back, mut carried) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for id in ids {
        let source = source_of(&c, &id).unwrap_or_default();
        assert!(
            source.contains("Owning phase 3 (K129, Phase 3 Task 1)"),
            "{id}: the source names the move"
        );
        // The Phase 3 triage (Task 8, `docs/phase-3/row-triage.md`) moved thirteen of these
        // records on to phase 8, each with its note in `source`: the eight `NPC_C` copies
        // (owner-only RPCs, never sent for an NPC), `MultiCastWeponDisable`, `LootItem` and
        // `ReceiveLoot` (pending evidence) and the read pair of the GM drop-info editor (K132 Q9).
        // Task 17 took `LootItem` back with the evidence (the client sends it, 21 calls in the
        // official session 2026-12-12). Task 19 moved `MoveInventoryStackClinet` on to phase 8
        // (controller ruling 2026-12-13, G-P3-44: never sent, the move answer is s2c 0x30/0x01).
        // Task 22 moved `item_durability_update_actor` on to phase 8 (pending evidence: no
        // official stream holds one). Task 30 moved `LootNotificationMultiCast` to phase 6
        // (controller ruling 2026-12-14, G-P3-121: never sent, its audience unknown). Task 32 moved
        // `Server_GmGiveRewardEx` on to phase 8 (pending evidence: the values of `iRewardType` are
        // open, R-PROTO-1). The final review (K171 (5), `docs/phase-3/pending-rows.md`) moved the
        // special box and the magic loot (`TryToLootBoxSpecialbox`, `LootItemSpecial`,
        // `TyLooatMagic`, `ItemBoxRec`; G-P3-122) and `LootError` (G-P3-120) on to phase 8 and the
        // three bag rows to their owning phase 4 (G-P3-41), all pending evidence. Phase 4 Task 23
        // moved `MoveItemFailed` on to phase 8 (RE-24: no code of the build calls it). Phase 4 Task 31
        // took `TyLooatMagic` back into phase 4 (two live calls, the Magical Looter worn). Every other
        // record of the list is a Phase 3 row.
        // Phase 4 Task 35 moved `RobBagExpansionSlots` on to phase 8 (K210 (5): a GM tool).
        let rob_bag = "rpc:ModularPlayerCharacter_C.RobBagExpansionSlots";
        let moved_by_triage = id.starts_with("rpc:NPC_C.")
            || id.ends_with(".MultiCastWeponDisable")
            || id.ends_with(".ReceiveLoot")
            || id.ends_with("_GetItemDropInfoOnServer")
            || id.ends_with(".MoveInventoryStackClinet")
            || id.ends_with(".Server_GmGiveRewardEx")
            || id == "tcp:0x34:item_durability_update_actor"
            || id.ends_with(".TryToLootBoxSpecialbox")
            || id.ends_with(".LootItemSpecial")
            || id.ends_with(".ItemBoxRec")
            || id.ends_with(".LootError")
            || id.ends_with(".MoveItemFailed")
            || id == rob_bag;
        let bag = id.starts_with("rpc:ModularPlayerCharacter_C.")
            && (id.ends_with(".ServerBagProcess") || id.ends_with(".ClinetBagProcess"));
        if id.ends_with(".TyLooatMagic") {
            assert_eq!(phase_of(&matrix, &id), Some(4), "{id}");
            assert!(
                source.contains(&phase_three_move_note(4))
                    && source.contains("taken back from phase 8 by Phase 4 Task 31"),
                "{id}: the source names the triage move and the take-back"
            );
            taken_back += 1;
        } else if moved_by_triage {
            // K363 carried two of them on to phase 9 (K366 (5)): `MoveInventoryStackClinet` and
            // `item_durability_update_actor`; the triage note stays.
            let phase = carried_phase(&c, &id, 8);
            assert_eq!(phase_of(&matrix, &id), Some(phase), "{id}");
            assert!(
                source.contains(&phase_three_move_note(8)),
                "{id}: the source names the triage move"
            );
            moved_on += 1;
            if phase == 9 {
                carried += 1;
            }
        } else if id.ends_with(".LootNotificationMultiCast") {
            assert_eq!(phase_of(&matrix, &id), Some(6), "{id}");
            assert!(
                source.contains(&phase_three_move_note(6)),
                "{id}: the source names the move"
            );
            moved_to_six += 1;
        } else if bag {
            assert_eq!(phase_of(&matrix, &id), Some(4), "{id}");
            assert!(
                source.contains(&phase_three_move_note(4)),
                "{id}: the source names the move"
            );
            moved_to_four += 1;
        } else {
            assert_eq!(phase_of(&matrix, &id), Some(3), "{id}");
        }
        checked += 1;
    }
    // Vacuum guard: 10 TCP records and 56 RPC records, 21 of them moved on to phase 8 (the
    // triage's 13, less `LootItem`, which Task 17 took back, plus `MoveInventoryStackClinet`,
    // Task 19, `item_durability_update_actor`, Task 22, `Server_GmGiveRewardEx`, Task 32, and the
    // five of the final review less `TyLooatMagic`, which Phase 4 Task 31 took back, and
    // `MoveItemFailed`, Phase 4 Task 23, and `RobBagExpansionSlots`, Phase 4 Task 35), 1 to phase 6
    // (Task 30), 2 to phase 4 (the final review)
    // and 1 taken back into phase 4. Of the 21, K363 carried 2 on to phase 9 (K366 (5)); K398 (1) closed both
    // as never sent, back in phase 8 (matrix audit M2).
    assert_eq!(
        (checked, moved_on, moved_to_six, moved_to_four, taken_back),
        (66, 21, 1, 2, 1)
    );
    assert_eq!(carried, 0);
    // The phase-8 `NPC.` copy of the gate-cost error stays (pre-flight m6).
    assert_eq!(
        phase_of(&matrix, "rpc:NPC_C.Client_GateTeleportCostError"),
        Some(8)
    );
}

#[test]
fn k129_kept_records_stay_in_phase_four() {
    let (_, matrix) = committed();
    let kept = [
        // Upgrade.
        "rpc:ModularPlayerCharacter_C.ServerUprageItemBp",
        // Set bonus: no wire record of its own. Its only records were the GM set-item editor, which
        // K132 Q9 puts in phase 8 (Phase 3 Task 8, `phase_three_decisions_assign_their_rows`).
        // Mount.
        "tcp:0x33:player_change_mount",
        // Appearance.
        "rpc:ModularPlayerCharacter_C.ServerHideHelmet",
        // Helper.
        "tcp:0x83:player_helper_start_result",
        // Premium.
        "rpc:MMOPlayerController_C.Client_SwitchPremiumResult",
        // Bank.
        "rpc:ModularPlayerCharacter_C.ServerBankaIslem",
        "rpc:ModularPlayerCharacter_C.SendClinetBankaIslem",
    ];
    for id in kept {
        assert_eq!(phase_of(&matrix, id), Some(4), "{id}");
    }
}

#[test]
fn phase_three_report_line_counts_open_rows() {
    let (_, matrix) = committed();
    let three = matrix.totals().get(&3).copied().unwrap_or_default();
    // Vacuum guard: phase 3 owns exactly the rows its triage keeps (`docs/phase-3/row-triage.md`):
    // 165 at Task 8: 161 of the 181 phase-3 rows of K136 and the 66 rows of the K129 move list,
    // and four rows taken from phases 4 and 6. Later tasks add rows with their line, and an owner that
    // finds a row unused moves it with its line.
    let text = std::fs::read_to_string(root().join(PHASE_THREE_TRIAGE)).unwrap();
    let kept_lines = triage_rows(&text)
        .iter()
        .filter(|(_, t)| matches!(t, Triage::Kept(_)))
        .count();
    assert!(kept_lines > 0, "the triage keeps rows");
    assert_eq!(three.total, kept_lines);
    // Since the Phase 3 final review (K171 (5): the rows without evidence moved, s2c 0x26 and
    // `Server_SetDisabledSkillUsage` implemented) every row phase 3 keeps is implemented and tested;
    // phase 3 closed at Task 42 (`closed_phase = 3`), so the line carries the "(closed)" marker.
    assert_eq!(
        three.done, three.total,
        "every phase 3 row is implemented and tested"
    );
    let line = format!(
        "phase 3 (closed): {} of {} rows not implemented+tested",
        three.total - three.done,
        three.total
    );
    assert!(
        matrix.report_lines().contains(&line),
        "{:?}",
        matrix.report_lines()
    );
}

#[test]
fn player_helper_belongs_to_phase_four() {
    // K112: the 0x83 player helper (ROWA) is Phase 4.
    let (_, matrix) = committed();
    assert_eq!(
        phase_of(&matrix, "tcp:0x83:player_helper_start_result"),
        Some(4)
    );
}

#[test]
fn records_assigned_elsewhere_have_their_phase() {
    // The plan's "assigned elsewhere by Task 1": 0x27 party/clan subs → 6, eight of the party → 5 (Phase 5 Task 7); 0x84, 0x07, 0x15,
    // 0x26, c2s 0x18/0x01 (`actor_state_flag_01` since Task 16) and the combat group → 3; the other 0x29 subs, 0x30, 0x34 → 3 (K129); 0x40 → 5;
    // 0x37, 0x41 → 7; GM RPCs by the system they touch. The Phase 3 triage (Task 8) moved five of
    // the ten 0x84 records to the phase of their system; Task 29 moved a sixth pending evidence.
    let (c, matrix) = committed();
    let mut checked = 0usize;
    for opcode in &c.tcp {
        for m in &opcode.sub_opcodes {
            let id = format!("tcp:{:#04x}:{}", opcode.id, m.name);
            let want = match opcode.id {
                // Phase 5 Task 7: the party itself is built with the quests (K214 (3)); what is left of it
                // (the shared target, the party finder) stays in phase 6.
                0x27 if matches!(
                    m.name.as_str(),
                    "party_invite"
                        | "party_invite_accept"
                        | "party_invite_decline"
                        | "party_leave"
                        | "party_disband"
                        | "party_kick_member"
                        | "party_change_leader"
                        | "party_membership_set"
                ) =>
                {
                    Some(5)
                }
                0x27 if m.name.starts_with("party_") || m.name.starts_with("clan_") => Some(6),
                // K363 carried the phase 8 rows of 0x84, 0x07, 0x15 and 0x34 below on to phase 9
                // (K366 (5)): the official server sends them; they are researched and built there.
                0x84 => Some(match m.name.as_str() {
                    "actor_merchant_state_update" => 6,
                    // Phase 4 Task 33: the official server does not send it (phase 8), then K363;
                    // K386 closed it as never sent, back in phase 8.
                    "actor_player_helper_flag_update" => 8,
                    "actor_team_id_update" | "actor_ai_hp_turn_update" => 7,
                    // Task 29 moved the stance record pending evidence (phase 8): the official sit
                    // was carried by s2c 0x18, and no session holds an s2c 0x84. Then K363, and K386
                    // closed it as never sent, back in phase 8.
                    "actor_invisibility_update" | "actor_res_hp_type_update" => 8,
                    // The final review moved the four HP and MP records pending evidence (phase 8;
                    // K171 (5), G-P3-47: a monster's HP travels as its UDP `hp`). Then K363, and
                    // K386 closed them as never sent, back in phase 8.
                    "actor_hp_update"
                    | "actor_hp_update_alt"
                    | "actor_mp_update"
                    | "actor_mp_update_alt" => 8,
                    _ => 3,
                }),
                // Task 24 moved the never-captured HP and MP records to phase 8 pending evidence
                // (G-P3-71: session A of 2026-12-12 holds none); K363 carried them to phase 9, and K398 (1)
                // closed them as never sent, back in phase 8.
                0x07 => Some(8),
                0x15 if m.name == "name_message_hp_1" || m.name == "name_message_mp" => Some(8),
                0x15 | 0x26 => Some(3),
                // The final review moved the never-captured stun and trigger records pending
                // evidence (K171 (5), G-P3-85, G-P3-87); Phase 4 Task 38c took the stun back.
                0x25 if m.name == "magic_type3_stun_actor" => Some(4),
                0x25 if m.name == "magic_type3_stun_time_damage_actor" => Some(8),
                0x81 if m.name != "magic_trigger_update_charge" => Some(8),
                _ if opcode.group == "combat" => Some(3),
                0x29 if m.name != "equip_item_visual_multicast" => Some(3),
                // Task 22 moved the observers' durability record to phase 8 pending evidence;
                // K363 carried it to phase 9, and K398 (1) closed it as never sent, back in phase 8.
                0x34 if m.name == "item_durability_update_actor" => Some(8),
                0x30 | 0x34 => Some(3),
                // Phase 4 Task 35: the rune system is built in phase 5 (K210 (2)).
                0x40 => Some(5),
                0x37 | 0x41 => Some(7),
                _ => None,
            };
            if let Some(want) = want {
                assert_eq!(phase_of(&matrix, &id), Some(want), "{id}");
                checked += 1;
            }
        }
    }
    // Vacuum guard: the groups above held 75 messages at Task 1; Task 16 added the c2s 0x06
    // basic-attack request, the c2s 0x18 subs 0x00, 0x02 (the sit request) and 0x03 and the
    // c2s 0x22 buff-cancel request.
    assert_eq!(
        checked, 80,
        "the groups above changed: update this count and the note above it with the change"
    );
    assert_eq!(phase_of(&matrix, "tcp:0x18:actor_state_flag_01"), Some(3));
    let social = "rpc:SocialSystemComponent_C.";
    for (name, want) in [
        ("Server_GmSpawnMonster", 3),
        ("Server_GmKillNpc", 3),
        ("Server_GmKillPlayer", 3),
        ("Server_GmChangeLevel", 3),
        ("Server_GmChangeClass", 3),
        ("Server_GmGiveRewardItem", 3),
        // Task 32 moved it on to phase 8 pending evidence (`iRewardType` open, R-PROTO-1).
        ("Server_GmGiveRewardEx", 8),
        ("Server_GmQuestOperation", 5),
        ("Server_GmSummonParty", 6),
    ] {
        assert_eq!(
            phase_of(&matrix, &format!("{social}{name}")),
            Some(want),
            "{name}"
        );
    }
}

/// Phase 2 closed at its acceptance (plan Phase 2 Task 34 Step 2): it keeps exactly the triaged rows
/// and reports as closed, and the next phase stays open without failing the gate.
#[test]
fn closed_phase_two_owns_the_kept_rows_and_reports_closed() {
    let (c, matrix) = committed();
    let closed = c.matrix.as_ref().map_or(0, |s| s.closed_phase);
    assert!(
        closed >= 2,
        "phase 2 stays closed (Task 34); phase 3 closed at Task 42 (closed_phase {closed})"
    );
    let totals = matrix.totals();
    let two = totals.get(&2).copied().unwrap_or_default();
    // Vacuum guard: phase 2 owns exactly the rows Task 35 kept (`docs/phase-2/row-triage.md`), and
    // some of the plan's listed rows are among them.
    let text = std::fs::read_to_string(root().join("docs/phase-2/row-triage.md")).unwrap();
    let kept_lines = triage_rows(&text)
        .iter()
        .filter(|(_, t)| matches!(t, Triage::Kept(_)))
        .count();
    assert!(kept_lines > 0);
    assert_eq!(two.total, kept_lines);
    assert!(
        PHASE_TWO_ROWS
            .iter()
            .any(|(id, _)| phase_of(&matrix, id) == Some(2))
    );
    let line = format!(
        "phase 2 (closed): {} of {} rows not implemented+tested",
        two.total - two.done,
        two.total
    );
    assert!(
        matrix.report_lines().contains(&line),
        "{:?}",
        matrix.report_lines()
    );
    // An open phase never fails the gate: the first phase after the closed ones has open rows
    // (vacuum guard: `closing_the_next_phase_fails_while_a_row_is_open` shows they would be
    // offenders once it closes), and none of them is one while it stays open (G-Q-65).
    let (open_phase, _) = totals
        .iter()
        .find(|(phase, t)| **phase > closed && t.total > t.done)
        .unwrap();
    let marker = format!("(phase {open_phase})");
    assert!(
        matrix
            .open_in_closed_phases()
            .iter()
            .all(|row| !row.contains(&marker)),
        "an open phase never fails the gate"
    );
}

#[test]
fn closing_the_next_phase_fails_while_a_row_is_open() {
    // A temporary phase table that closes every phase up to the first one after the last closed
    // phase that still has an open row: every row of that phase that is not implemented and tested
    // is an offender, and a phase between them, done already, closes without one (since the Phase 3
    // final review, K171 (5), phase 3 is done while the table still leaves it open; phase 4 is the
    // first open one).
    let (mut c, matrix) = committed();
    let closed = c.matrix.as_ref().map_or(0, |s| s.closed_phase);
    let totals = matrix.totals();
    let (next, open_totals) = totals
        .iter()
        .find(|(phase, t)| **phase > closed && t.total > t.done)
        .map(|(phase, t)| (*phase, *t))
        .unwrap();
    // only the closed phase changes: the current client of the table still decides which rows are done
    // (a row gone from the current build is done), and its unnamed messages stay
    c.matrix = Some(ro_codegen::model::MatrixSettings {
        closed_phase: next,
        ..c.matrix.clone().unwrap_or_default()
    });
    let matrix = Matrix::new(&c, &TestEvidence::scan(&root()).unwrap());
    let offenders = matrix.open_in_closed_phases();
    let marker = format!("(phase {next})");
    let open: Vec<&String> = offenders
        .iter()
        .filter(|row| row.contains(&marker))
        .collect();
    // the rows of that phase that are not done, and its messages no source names ([[unnamed]], K385)
    let unnamed = c
        .matrix
        .as_ref()
        .map_or(0, |s| s.unnamed.iter().filter(|u| u.phase == next).count());
    assert_eq!(open.len(), open_totals.total - open_totals.done + unnamed);
    // Only that phase's rows are offenders: the done phases close cleanly.
    assert_eq!(open.len(), offenders.len());
    // Vacuum guard: the open phase has open rows, so closing it fails.
    assert!(!open.is_empty(), "phase {next}");
    let closed_line = format!("phase {next} (closed): ");
    assert!(
        matrix
            .report_lines()
            .iter()
            .any(|l| l.starts_with(&closed_line))
    );
}
