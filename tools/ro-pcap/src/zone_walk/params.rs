//! The RPC parameter lines of `ro-pcap walk-zone` (Phase 3 Task 15a, T4-G2): the frame and the
//! decoded parameters of the catalogued loot, gold, inventory, shop, experience, level and death
//! RPCs the mining steps read.
//!
//! What a line may show:
//! - an RPC with a parameter codec: every parameter by its client name with its decoded value. A
//!   text value is shown as its character count, never as text ([`crate::mask`]): a player's
//!   name does not reach the report (K125);
//! - an RPC without a parameter codec (a parameter type is unresolved in the catalog, such as the
//!   `FText` of `ServerPartyListTarget.Level`): marked `open`, with the bit length of its
//!   parameters only. No parameter is named and no value is guessed (R-PROTO-1).

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::rpc::rpc_info;
use ro_protocol::matrix::{ParamValue, rpc_view};

use crate::mask::mask_debug;

/// The RPCs whose parameters and frames the report prints, by client function name, whatever
/// their class.
pub(super) const PARAMETER_RPCS: [&str; 41] = [
    "TryToLootBox",
    "TryToLootBoxSpecialbox",
    "TyLooatMagic",
    "OpenLootContainer",
    "LootItem",
    "LootItemSpecial",
    "DropItemSucces",
    "ClientReceiveLoot",
    "ReceiveLoot",
    "LootNotificationMultiCast",
    "LootError",
    "UpdateInventoryNativeRobItemClinet",
    "ChangeGoldClinetSend",
    "SendServerShopBuying",
    "SendServerShopSelling",
    "BuyingError",
    "SellingError",
    "Server_SetDisableXPGain",
    "ChangeExpClinet",
    "UpdateExpClinet",
    "ChangePlayerLvlClinet",
    "ChangePlayerLvlMultiCast",
    "ChangePlayerLevelMulticast",
    "ClinetNativeDeatNotice",
    "ClinetDeatNotice",
    "DeathNotify",
    "RespawnClient",
    "RegeneServer",
    "HizliKalk",
    "Server_ClientReviveReady",
    "ShowAnvilFx",
    "ServerGetStatus",
    "ClinetGetStatus",
    "StartHelperServer",
    "StartHelperClinet",
    "SetParytTargetServer",
    "TownForce",
    "ServerPlayerHelperUpdate",
    "ChangePlayerHelper",
    "ClientEventStartNotify",
    "GiftWidget",
];

/// Whether the report prints the parameters of the RPC `name`. Phase 3 Task 17: the loot request
/// the client sends is `LootItem` (`ServerLootItemGet`, which Task 15a kept pending here, is a
/// Blueprint function without `FUNC_Net`, never on the wire), and the revive requests and the loot
/// replies the session mining could not print are listed too. Phase 4 Task 33: the player helper's
/// calls and answers. P11-028: the start notice and the gift window of an event room, whose `RoomType` the
/// recordings give per room.
pub(super) fn listed(name: &str) -> bool {
    PARAMETER_RPCS.contains(&name)
}

/// A parameter value as the report shows it.
fn shown(value: &ParamValue) -> String {
    match value {
        ParamValue::Text(text) => {
            // An optional parameter prints without its `Some( )`.
            let inner = text
                .strip_prefix("Some(")
                .and_then(|rest| rest.strip_suffix(')'))
                .unwrap_or(text);
            if inner == "None" {
                "<not sent>".to_owned()
            } else {
                mask_debug(inner)
            }
        }
        ParamValue::Bytes(bytes) => format!("<{} bytes>", bytes.len()),
        ParamValue::Array { elem, count } => format!("<{count} x {elem}>"),
        ParamValue::Absent => "<not sent>".to_owned(),
        ParamValue::Redacted => "<redacted>".to_owned(),
    }
}

/// The report line of one call of a listed RPC: its direction, frame, class and name, the field
/// index and bit length of its parameters and, when the catalog has a codec for them, each
/// parameter with its value. `codec_class` is the class whose RPC records name the field: the
/// channel's class, or the class whose net cache it shares (a spawned NPC's `NPC_C`).
pub(super) fn parameter_line(
    dir: &str,
    frame: u64,
    (class, codec_class): (&str, &str),
    name: &str,
    index: u32,
    params: BitWriter,
) -> String {
    let bits = params.num_bits();
    let head =
        format!("frame {frame}: {dir} {class}.{name} (field {index}, {bits} parameter bits)");
    if !rpc_info(codec_class, index).is_some_and(|info| info.has_codec) {
        return format!(
            "{head}: open, a parameter type is unresolved in the catalog: bit length only"
        );
    }
    let bytes = params.finish(false);
    let mut reader = BitReader::new(&bytes, bits);
    match rpc_view(codec_class, name, &mut reader) {
        None => format!("{head}: open, the catalog has no parameter view: bit length only"),
        Some(Err(error)) => format!("{head}: parameters not decoded ({error})"),
        Some(Ok(view)) => {
            let values: Vec<String> = view
                .params()
                .iter()
                .map(|param| format!("{}={}", param.name, shown(&param.value)))
                .collect();
            let values = if values.is_empty() {
                "no parameters".to_owned()
            } else {
                values.join(", ")
            };
            format!("{head}: {values} ({} bits left)", reader.remaining())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::rpcs::RPCS;

    fn index_of(class: &str, name: &str) -> u32 {
        RPCS.iter()
            .find(|r| r.class == class && r.name == name)
            .and_then(|r| r.index)
            .map(u32::from)
            .unwrap()
    }

    #[test]
    fn every_listed_rpc_is_in_the_catalog() {
        for name in PARAMETER_RPCS {
            assert!(RPCS.iter().any(|r| r.name == name), "{name}");
        }
        assert!(listed("ChangeGoldClinetSend") && !listed("ServerUpdateCamera"));
    }

    /// P11-028: the `RoomType` the official server sends per room is read from the start notice and the gift
    /// window of the recordings, so both print their parameters (each has a codec: `RoomType` is `enum:RoomType`).
    #[test]
    fn the_rpcs_that_carry_a_room_type_are_listed() {
        let class = "MMOPlayerState_C";
        for name in ["ClientEventStartNotify", "GiftWidget"] {
            assert!(listed(name), "{name}");
            let info = RPCS.iter().find(|r| r.class == class && r.name == name);
            assert!(info.is_some_and(|r| r.has_codec), "{name}: {info:?}");
        }
    }

    #[test]
    fn unresolved_parameter_type_prints_only_its_length() {
        // ServerPartyListTarget.Level is an FText the catalog has no type for (`unresolved:TextProperty`:
        // which text history the client sends is not known): the RPC has no parameter codec, so the
        // line holds the bit length and no parameter, no value. LootError.Failed, the FText this test
        // used before, is typed `ftext_source` since.
        let class = "ModularPlayerCharacter_C";
        let name = "ServerPartyListTarget";
        let info = RPCS.iter().find(|r| r.class == class && r.name == name);
        assert!(
            info.is_some_and(|r| !r.has_codec),
            "the test needs an RPC without a parameter codec: {info:?}"
        );
        let mut params = BitWriter::new();
        params.write_bits(0xAB_CDEF, 40);
        let line = parameter_line(
            "c2s",
            9,
            (class, class),
            name,
            index_of(class, name),
            params,
        );
        assert_eq!(
            line,
            format!(
                "frame 9: c2s {class}.{name} (field {}, 40 parameter bits): open, a parameter type is unresolved in the catalog: bit length only",
                index_of(class, name)
            )
        );
        assert!(!line.contains("Level") && !line.contains('='), "{line}");
    }

    #[test]
    fn an_rpc_without_parameters_says_so() {
        let class = "ModularPlayerCharacter_C";
        let line = parameter_line(
            "s2c",
            4,
            (class, class),
            "ChangePlayerLvlMultiCast",
            index_of(class, "ChangePlayerLvlMultiCast"),
            BitWriter::new(),
        );
        assert!(
            line.ends_with("0 parameter bits): no parameters (0 bits left)"),
            "{line}"
        );
    }

    #[test]
    fn a_parameter_value_is_shown_without_its_option_and_without_its_text() {
        assert_eq!(shown(&ParamValue::Text("Some(1000)".to_owned())), "1000");
        assert_eq!(shown(&ParamValue::Text("None".to_owned())), "<not sent>");
        assert_eq!(
            shown(&ParamValue::Text(
                "Some(FString { units: Ansi([90, 0]) })".to_owned()
            )),
            "FString { units: Ansi(<1 chars>) }"
        );
        assert_eq!(shown(&ParamValue::Bytes(vec![1, 2, 3])), "<3 bytes>");
    }

    #[test]
    fn a_death_notice_never_shows_a_name() {
        use ro_protocol::FString;
        use ro_protocol::rep::Rpc;
        use ro_protocol::rpcs::modular_player_character_c::ClinetNativeDeatNoticeParams;
        use ro_protocol::ue::Vector;
        let class = ClinetNativeDeatNoticeParams::CLASS;
        let params = ClinetNativeDeatNoticeParams {
            notice_type: None,
            deat_player_name: Some(FString::new("Zorblaxor")),
            killer_actor: Some(FString::new("Vexalon")),
            location_pf: Some(Vector {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            }),
            bpp_deat_nation_pf: None,
            bpp_killer_nation_pf: None,
        };
        let mut bits = BitWriter::new();
        params
            .write_params(&mut bits, &mut super::super::AnyRefs)
            .unwrap();
        let line = parameter_line(
            "s2c",
            3,
            (class, class),
            ClinetNativeDeatNoticeParams::NAME,
            index_of(class, ClinetNativeDeatNoticeParams::NAME),
            bits,
        );
        assert!(
            line.contains("DeatPlayerName=FString { units: Ansi(<9 chars>) }"),
            "{line}"
        );
        assert!(
            line.contains("KillerActor=FString { units: Ansi(<7 chars>) }"),
            "{line}"
        );
        assert!(line.contains("(0 bits left)"), "{line}");
        // Neither as text nor as the unit values of the text.
        assert!(
            !line.contains("Zorblaxor") && !line.contains("90, 111"),
            "{line}"
        );
    }
}
