//! The quest records themselves, without an instance: every field, the size of the longest list, and the
//! two fields the prototype had wrong.

use ro_bitstream::BitWriter;
use ro_db::{OwedPoints, QuestRow};
use ro_game::quest::wire::{MAXIMUM_LISTED, QuestAssets};
use ro_net_ue::NetGuid;
use ro_protocol::enums::{EQuestSystemType, MmoESystemMessageType};
use ro_protocol::facts;
use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::*;

/// 2026-11-30 00:53:20 UTC.
const NOW_S: i64 = 1_796_000_000;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(NOW_S + second).unwrap()
}

/// `FDateTime` ticks of `at(second)` three hours ahead of UTC.
fn ticks(second: i64) -> i64 {
    const PER_SECOND: i64 = 10_000_000;
    (NOW_S + second + 3 * 3_600) * PER_SECOND + facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS
}

/// The number the tests give quest `id`: odd, as a static object's.
fn guid(id: QuestId) -> u64 {
    u64::try_from(id.0).unwrap() * 2 + 1_001
}

fn assets(content: &Content) -> QuestAssets {
    let mut assets = QuestAssets::default();
    for quest in content.quests.iter() {
        assets.learn(quest, NetGuid(guid(quest.id)));
    }
    assets
}

fn with_rows(rows: &[QuestRow], content: &Content) -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    player.quests = QuestLog::from_stored(player.character, rows, &content.quests);
    player
}

fn finished(quest: i32, second: i64) -> QuestRow {
    QuestRow {
        quest: QuestId(quest),
        hash: QuestHash(quest),
        completed: true,
        tasks: [0; 5],
        accepted_at: at(second - 60),
        completed_at: Some(at(second)),
        count: 3,
        repeatable_at: Some(at(second + 600)),
        expires_at: None,
        owed: OwedPoints::default(),
    }
}

#[test]
fn every_field_of_an_entry_has_its_value() {
    let mut account = hunt(BEARS);
    account.is_account_quest = true;
    account.hash = QuestHash(-77);
    let content = world(vec![hunt(WOLVES), account]).build().unwrap();
    let open = QuestRow {
        hash: QuestHash(-77),
        completed: false,
        tasks: [1, 2, 3, 4, 5],
        expires_at: Some(at(900)),
        ..finished(BEARS.0, 0)
    };
    let player = with_rows(&[finished(WOLVES.0, 0), open], &content);
    let lists = player.quest_lists(&assets(&content));
    let accepted = lists.accepted_quests.unwrap();
    let completed = lists.completed_quests.unwrap();
    assert_eq!((accepted.len(), completed.len()), (1, 1));

    let (quest, state) = (&accepted[0].quest, &accepted[0].task_progress);
    assert_eq!(*quest, ObjectRef::new(guid(BEARS)));
    let tasks = [
        state.task1,
        state.task2,
        state.task3,
        state.task4,
        state.task5,
    ];
    assert_eq!((state.completed, tasks), (0, [1, 2, 3, 4, 5]));
    assert_eq!(state.count, 3, "the completions before this acceptance");
    assert_eq!(state.accep_date.ticks, ticks(-60));
    assert_eq!(state.quest_expiration_date.ticks, ticks(900));
    assert_eq!(
        (state.complate_date.ticks, state.repeatable_date.ticks),
        (0, 0)
    );

    let (quest, state) = (&completed[0].quest, &completed[0].task_progress);
    assert_eq!(*quest, ObjectRef::new(guid(WOLVES)));
    assert_eq!((state.completed, state.count), (1, 3));
    assert_eq!(state.accep_date.ticks, ticks(-60));
    assert_eq!(state.complate_date.ticks, ticks(0));
    assert_eq!(state.repeatable_date.ticks, ticks(600));
    assert_eq!(state.quest_expiration_date.ticks, 0);
}

/// The prototype sent the quest's number as `QuestHash` and the type of its registration as `QuestGroup`.
#[test]
fn hash_and_group_are_those_of_the_quest() {
    let mut account = hunt(BEARS);
    account.is_account_quest = true;
    account.hash = QuestHash(-77);
    let content = world(vec![hunt(WOLVES), account]).build().unwrap();
    let mut player = with_rows(&[], &content);
    for quest in content.quests.iter() {
        player.quests.accept(quest, at(0), None).unwrap();
    }
    let assets = assets(&content);
    let state = |quest| {
        let record = player.quest_accepted(quest, &assets).unwrap();
        let state = record.new_quest_durum.unwrap().task_progress;
        (state.quest_hash, state.quest_group)
    };
    assert_eq!(state(BEARS), (-77, 1), "a quest of the account");
    assert_eq!(state(WOLVES), (WOLVES.0, 2), "a quest of the character");
    assert_eq!(player.quest_accepted(HURRY, &assets), None);
}

/// The longest list there can be stays inside the 64 KiB of one bunch, with room for the other answers of
/// `GetServerQuest`; what is left out are the oldest completions.
#[test]
fn the_longest_list_fits_one_record() {
    const FINISHED: i32 = 489;
    /// What the pets, the crafts and the opened skills may need beside it.
    const ROOM_BYTES: usize = 8 * 1024;
    let quests: Vec<Quest> = (1..=FINISHED + 1).map(|id| hunt(QuestId(id))).collect();
    let content = world(quests).build().unwrap();
    let rows: Vec<QuestRow> = (1..=FINISHED)
        .map(|id| finished(id, i64::from(id)))
        .collect();
    let mut player = with_rows(&rows, &content);
    let last = content.quests.quest(QuestId(FINISHED + 1)).unwrap();
    player.quests.accept(last, at(9_000), None).unwrap();
    // Numbers of the full five bytes.
    let mut assets = QuestAssets::default();
    for quest in content.quests.iter() {
        let number = (1 << 33) + guid(quest.id);
        assets.learn(quest, NetGuid(number));
    }
    let lists = player.quest_lists(&assets);
    let sent = lists.completed_quests.as_ref().unwrap();
    assert_eq!(lists.accepted_quests.as_ref().unwrap().len(), 1);
    assert_eq!(sent.len(), MAXIMUM_LISTED - 1);
    let oldest = sent
        .iter()
        .map(|quest| quest.task_progress.quest_hash)
        .min();
    let left_out = FINISHED - i32::try_from(MAXIMUM_LISTED - 1).unwrap();
    assert_eq!(oldest, Some(left_out + 1));
    let mut w = BitWriter::new();
    lists.write_params(&mut w, &mut ue_client::AnyRefs).unwrap();
    let bytes = w.num_bits().div_ceil(8);
    assert!(bytes > 50 * 1024, "vacuum guard: {bytes}");
    assert!(
        bytes + ROOM_BYTES <= ro_net_ue::bunch::MAX_BUNCH_BYTES,
        "{bytes}"
    );
}

/// The two records that carry a place, and the line of a script.
// covers: rpc:ModularPlayerCharacter_C.ClinetCoplateAcceptQuest
#[test]
fn a_place_is_the_place_in_the_accepted_list() {
    let player = common::player(&common::warrior_row(), 1);
    assert_eq!(player.quest_given_up(3).index, Some(3));
    let accept = player.quest_accept_completed(4);
    assert_eq!(accept.index, Some(4));
    let mut w = BitWriter::new();
    accept
        .write_params(&mut w, &mut ue_client::AnyRefs)
        .unwrap();
    let bits = ro_net_ue::Bits::from_writer(w);
    let read: pawn::ClinetCoplateAcceptQuestParams = ue_client::decode(&bits);
    assert_eq!(read, accept);
    let line = player.quest_script_line("Hello.");
    assert_eq!(
        line.system_message_type,
        Some(MmoESystemMessageType::Status)
    );
    assert_eq!(line.message.unwrap().to_text().unwrap(), "Hello.");
}

/// The finished quests alone are the same entries as in both lists, and a repeatable one is in neither.
#[test]
fn the_finished_list_alone_has_the_same_entries() {
    let content = content();
    let rows = [
        finished(WOLVES.0, 0),
        finished(DAILY_BREAD.0, 1),
        finished(HURRY.0, 2),
    ];
    let player = with_rows(&rows, &content);
    let assets = assets(&content);
    let alone = player.quest_completed_list(&assets).completed_quests_data;
    let both = player.quest_lists(&assets).completed_quests;
    assert_eq!(alone, both);
    assert_eq!(alone.unwrap().len(), 2);
}

/// The two records that name a quest beside the lists; none for a quest the connection does not know.
#[test]
fn a_quest_of_the_wheel_is_named_by_its_network_id() {
    let content = content();
    let player = with_rows(&[], &content);
    let known = assets(&content);
    let reference = Some(ObjectRef::new(guid(BEARS)));
    let spun = player.wheel_quest(BEARS, true, &known).unwrap();
    assert!(spun.b_is_party);
    assert_eq!(spun.quest_asset_ptr, reference);
    let pool = player.random_pool_quest(BEARS, &known).unwrap();
    assert_eq!(pool.quest_asset_data, reference);
    let nothing = QuestAssets::default();
    assert_eq!(player.wheel_quest(BEARS, true, &nothing), None);
    assert_eq!(player.random_pool_quest(BEARS, &nothing), None);
}

/// `rpc` as the other end reads it.
fn read_back<R: Rpc>(rpc: &R) -> R {
    let mut w = BitWriter::new();
    rpc.write_params(&mut w, &mut ue_client::AnyRefs).unwrap();
    ue_client::decode(&ro_net_ue::Bits::from_writer(w))
}

/// The wheel's question as the client writes it, its answer and the record of the random pool as the client
/// reads them; a question cut short or naming a system the enum does not have is refused.
// covers: rpc:MMOPlayerController_C.Server_CanSpinRandomDynamicQuest rpc:MMOPlayerController_C.Client_CanSpinRandomDynamicQuestStatus
// covers: rpc:ModularPlayerCharacter_C.RandomizeQuestAccept_Client
#[test]
fn the_wheel_records_round_trip_and_refuse_malformed_frames() {
    let content = content();
    let player = with_rows(&[], &content);
    let wheel = EQuestSystemType::DynamicWheelQuest;
    for may_spin in [false, true] {
        let status = player.wheel_status(wheel, may_spin);
        let told = (status.quest_system_type, status.b_is_success);
        assert_eq!(told, (Some(wheel), may_spin));
        assert_eq!(read_back(&status), status);
    }
    let pool = player.random_pool_quest(BEARS, &assets(&content)).unwrap();
    assert_eq!(pool.quest_asset_data, Some(ObjectRef::new(guid(BEARS))));
    assert_eq!(read_back(&pool), pool);

    let ask = pc::ServerCanSpinRandomDynamicQuestParams {
        quest_system_type: Some(wheel),
    };
    assert_eq!(read_back(&ask), ask);
    let mut w = BitWriter::new();
    ask.encode(&mut w).unwrap();
    let bits = w.num_bits();
    assert_eq!(bits, 1 + 3, "the send bit and the 3 bits of the system");
    let bytes = w.finish(false);
    let read = |bytes: &[u8], bits: usize| {
        let mut r = ro_bitstream::BitReader::new(bytes, bits);
        pc::ServerCanSpinRandomDynamicQuestParams::read_params(&mut r, &mut ue_client::AnyRefs)
    };
    assert_eq!(
        read(&bytes, bits).unwrap(),
        ask,
        "vacuum guard: the frame reads"
    );
    assert!(read(&bytes, bits - 1).is_err(), "cut inside the system");
    // 7 is no `EQuestSystemType` (0 to 3).
    let mut w = BitWriter::new();
    w.write_bit(true);
    w.write_bits(7, 3);
    let bits = w.num_bits();
    let unknown = w.finish(false);
    assert!(
        read(&unknown, bits).is_err(),
        "a system the enum does not have"
    );
}
