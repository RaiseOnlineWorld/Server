//! The records on the wire: the captured `ShowAnvilFx` and the list of what an item needs.

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::Bits;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;

use super::fixture::*;
use super::ue_client::{AnyRefs, decode, take};

/// `ShowAnvilFx` as the official server sent it four times (capture `phase3-anvil-20261212-203244`,
/// frames 13865, 14080, 14233 and 14428, other players' pawns): 26 parameter bits, the anvil
/// `DorionAnvil_2` by its NetGUID and a success.
// covers: rpc:ModularPlayerCharacter_C.ShowAnvilFx
#[test]
fn the_anvil_effect_is_the_captured_one() {
    const BYTES: [u8; 4] = [0x17, 0x2d, 0x06, 0x00];
    const BITS: usize = 26;
    let captured: Bits = take(&mut BitReader::new(&BYTES, BITS), BITS);
    let decoded: pawn::ShowAnvilFxParams = decode(&captured);
    assert_eq!(decoded.anvil, Some(ObjectRef::new(1477)));
    assert_eq!(decoded.succes, Some(1));
    let mut w = BitWriter::new();
    decoded.write_params(&mut w, &mut AnyRefs).unwrap();
    let written = Bits::from_writer(w);
    assert_eq!(written.len(), BITS);
    assert_eq!(written.as_bytes(), captured.as_bytes());
}

fn needs(item: i32, scroll: i32, only_grade: bool) -> social::GetUpgradeRequiredDatasServerParams {
    social::GetUpgradeRequiredDatasServerParams {
        item_id: Some(item),
        scroll_id: Some(scroll),
        is_only_grade_update: only_grade,
    }
}

/// Scroll, the two materials with their counts, fee, result.
type Row = (i32, (i32, i32), (i32, i32), i32, i32);

/// The answer to `request`: found, accessory, the rows in scroll order.
fn ask(
    s: &mut Smith,
    request: &social::GetUpgradeRequiredDatasServerParams,
) -> (bool, bool, Vec<Row>) {
    let mark = s.mark();
    s.send_social(request);
    let mut answers = s.social_calls::<social::ClientResultUpgradeRequiredDatasParams>(mark);
    assert_eq!(answers.len(), 1, "{request:?}");
    let answer = answers.remove(0);
    let mut rows: Vec<Row> = answer
        .required_item_data
        .unwrap_or_default()
        .iter()
        .map(|row| {
            (
                row.scroll_id,
                (row.material_id1, row.material_count1),
                (row.material_id2, row.material_count2),
                row.upgrade_cost,
                row.output_item_id,
            )
        })
        .collect();
    rows.sort_unstable();
    (answer.is_success, answer.b_is_accessory, rows)
}

/// `GetUpgradeRequiredDatas_Server`: fee, shards and result of every scroll of the item, from the same
/// tables an attempt uses; a scroll of its own narrows it, an unknown item has none.
// covers: rpc:SocialSystemComponent_C.GetUpgradeRequiredDatas_Server rpc:SocialSystemComponent_C.Client_ResultUpgradeRequiredDatas
#[tokio::test]
async fn the_needs_of_an_item_are_the_ones_an_attempt_takes() {
    let mut s = smith().await;
    let none = (0, 0);
    let common = (COMMON_SCROLL.0, none, none, 800, BRACERS_2.0);
    let rare = (RARE_SCROLL.0, none, none, 800, BRACERS_2.0);
    let enchant = (STRENGTH_SCROLL.0, none, none, 250_000, STRONG_BRACERS_1.0);
    assert_eq!(
        ask(&mut s, &needs(BRACERS_1.0, 0, false)),
        (true, false, vec![rare, common, enchant])
    );
    assert_eq!(
        ask(&mut s, &needs(BRACERS_1.0, 0, true)),
        (true, false, vec![rare, common]),
        "an enchant raises no grade"
    );
    let shards = (RARE_SHARD.0, 2);
    assert_eq!(
        ask(&mut s, &needs(RARE_6.0, RARE_SCROLL.0, false)),
        (
            true,
            false,
            vec![(RARE_SCROLL.0, shards, none, 40_000, RARE_7.0)]
        )
    );
    let (shards, second) = ((EARRING_SHARD.0, 2), (EARRING_1.0, 1));
    assert_eq!(
        ask(&mut s, &needs(EARRING_1.0, 0, true)),
        (
            true,
            true,
            vec![(EARRING_SCROLL.0, shards, second, 400_000, EARRING_2.0)]
        )
    );
    for (item, scroll) in [(1, 0), (-5, 0), (BRACERS_1.0, POTION.0), (POTION.0, 0)] {
        assert_eq!(
            ask(&mut s, &needs(item, scroll, false)),
            (false, false, Vec::new()),
            "{item}"
        );
    }
}
