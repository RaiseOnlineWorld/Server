//! The forms of three answers recorded on the official server (2026-12-22, build 2026-12-17), with made-up
//! values: our writer against bits laid out by hand from the recorded layout. The recording itself stays
//! outside the repository (K125).

use ro_bitstream::BitWriter;
use ro_game::animal::AnimalEntry;
use ro_game::cash_shop::{SendResult, ShopSend};
use ro_protocol::enums::ItemFlag;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::{Dir, FString, TcpMessage, decode_tcp};
use ro_util::{ItemId, ItemSerial};

use crate::{NoRefs, bits_of, common, fresh, item_rows};

fn params<R: Rpc>(rpc: &R) -> Vec<bool> {
    let mut w = BitWriter::new();
    rpc.write_params(&mut w, &mut NoRefs).unwrap();
    bits_of(w)
}

/// `ClientUpdateAnimal`: `isfind` 0, the send bit of `Info`, then its six members in full: the item, its
/// skill, the level 0, the item's `Kind`, the end and the item's flag.
// covers: rpc:MMOPlayerController_C.ClientUpdateAnimal
#[test]
fn a_new_animal_is_written_in_the_recorded_form() {
    let mut compared = 0;
    for (kind, flag) in [
        (221_u8, ItemFlag::ItemFlagNotTrademerchant),
        (222, ItemFlag::ItemFlagBound),
    ] {
        let content = common::content_builder(common::dorion())
            .item_def(item_rows::def(508_000_001, |d| {
                d.item.kind = i32::from(kind);
                d.effect_magic = 30_000_002;
            }))
            .build()
            .unwrap();
        let entry = AnimalEntry {
            serial: ItemSerial(9),
            item: ItemId(508_000_001),
            expires_at: Some(jiff::Timestamp::from_second(1_800_000_003).unwrap()),
            flag,
        };
        let mut w = BitWriter::new();
        w.write_bit(false);
        w.write_bit(true);
        for word in [508_000_001_u32, 30_000_002, 0] {
            w.write_u32_le(word);
        }
        w.write_bytes(&[kind]);
        // The end in the server's local time (UTC+3, as recorded).
        w.write_u32_le(1_800_010_803);
        w.write_bytes(&[u8::from(flag)]);
        let ours = params(&ro_game::animal::added(
            &entry,
            &content.items,
            ro_game::server_zone::ServerZone::default(),
        ));
        assert_eq!(ours.len(), 2 + 4 * 32 + 2 * 8);
        assert_eq!(ours, bits_of(w));
        compared += 1;
    }
    assert_eq!(compared, 2);
}

/// `ClinetSendWebShop`: the request's number and text; the code 0 of a success is not sent (its send bit is
/// 0), the code of a refusal is.
// covers: rpc:MMOPlayerController_C.ClinetSendWebShop
#[test]
fn a_shop_answer_is_written_in_the_recorded_form() {
    let text = "0123456789abcdef0123456789abcdef";
    let send = ShopSend::of(&pc::ServerSendWebShopParams {
        id: Some(12_345_678),
        web_shop: Some(FString::new(text)),
        crc_web_shop: Some(FString::new("secret")),
    });
    for (result, code) in [
        (SendResult::Sent, None),
        (SendResult::NotInGame, Some(11)),
        (SendResult::NoRoom, Some(12)),
        (SendResult::TooHeavy, Some(13)),
    ] {
        let mut w = BitWriter::new();
        w.write_bit(true);
        w.write_u32_le(12_345_678);
        w.write_bit(true);
        w.write_u32_le(33);
        w.write_bytes(text.as_bytes());
        w.write_bytes(&[0]);
        w.write_bit(code.is_some());
        if let Some(code) = code {
            w.write_u32_le(code);
        }
        assert_eq!(params(&send.answer(result)), bits_of(w), "{result:?}");
    }
}

/// s2c 0x27/0x15 of a buff that runs already: message type 16, the text, system message type 2, no PvP
/// reset, log window group 1.
// covers: tcp:0x27:write_log_from_server
#[test]
fn the_line_of_a_running_buff_is_written_in_the_recorded_form() {
    let line = TcpMessage::WriteLogFromServer(fresh().buff_active_line());
    let mut ours = Vec::new();
    line.encode(&mut ours).unwrap();
    let text = b"The skill is already in the active.";
    let mut expected = vec![0x27, 0x15, 16, 35, 0];
    assert_eq!(text.len(), 35);
    expected.extend_from_slice(text);
    expected.extend_from_slice(&[2, 0, 1]);
    assert_eq!(ours, expected);
    assert_eq!(decode_tcp(Dir::S2C, &ours).unwrap(), line);
}
