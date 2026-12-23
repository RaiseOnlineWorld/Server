//! The placed town NPCs in `ro-pcap walk-zone --town-npcs` (Phase 4 Task 24: the evidence of the
//! NPC init seeds, `docs/data/tables/npc_init_seed.md`, made reproducible).
//!
//! Two kinds of line, both game data only (K125: an NPC's name, level and shop list are content):
//! - every s2c `InitNpcClinet`: the actor's object name and the six values;
//! - every open of a placed `NPC_C` (a static actor whose export carries the class checksum of
//!   `NPC_C`): its object name, `SpawnSSid` (the NPC id), `hp` and `MaxHp`.

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::replication::{ContentObject, read_content_block_header};
use ro_protocol::rep::{ReplicatedClass, Rpc};
use ro_protocol::rpcs::mmo_player_controller_c::InitNpcClinetParams;
use ro_protocol::udp::NpcCRep;
use ro_protocol::{DecodeError, FString};

use super::{AnyRefs, take};

/// A value as the report shows it; `-` for one the wire did not carry.
fn shown<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

/// The report line of one `InitNpcClinet`, `actor` the object name of the NetGUID it names.
pub(super) fn init_line<'a>(
    frame: u64,
    params: BitWriter,
    actor: impl Fn(u64) -> Option<&'a str>,
) -> String {
    let bits = params.num_bits();
    let bytes = params.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    match InitNpcClinetParams::read_params(&mut r, &mut AnyRefs) {
        Err(error) => format!("frame {frame}: town NPC init not decoded ({error})"),
        Ok(p) => format!(
            "frame {frame}: town NPC init {}: name {:?} type {} selling_group {} level {} title {} box_drop_type {} ({} bits left)",
            p.npc
                .as_ref()
                .and_then(|npc| actor(npc.net_guid))
                .unwrap_or("?"),
            p.npc_name
                .as_ref()
                .map(FString::to_text)
                .transpose()
                .ok()
                .flatten()
                .unwrap_or_default(),
            shown(p.npc_type),
            shown(p.selling_grup),
            shown(p.npc_level),
            shown(p.npc_title),
            shown(p.box_drop_type),
            r.remaining()
        ),
    }
}

/// The report line of one open of the placed `NPC_C` named `actor`; `content` the bunch after
/// `SerializeNewActor`.
pub(super) fn open_line(
    frame: u64,
    actor: &str,
    content: &mut BitReader<'_>,
) -> Result<String, DecodeError> {
    while content.remaining() > 0 {
        let h = read_content_block_header(content, true, &mut AnyRefs)?;
        let payload = take(content, h.payload_bits);
        if h.object != ContentObject::Actor || !h.has_rep_layout {
            continue;
        }
        let bits = payload.num_bits();
        let payload = payload.finish(false);
        let mut r = BitReader::new(&payload, bits);
        let v = NpcCRep::read_props(&mut r, &mut AnyRefs)?.values;
        return Ok(format!(
            "frame {frame}: town NPC open {actor}: SpawnSSid {} hp {} MaxHp {}",
            shown(v.spawn_s_sid.value()),
            shown(v.hp.value()),
            shown(v.max_hp.value())
        ));
    }
    Ok(format!(
        "frame {frame}: town NPC open {actor}: no property tape"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::ue::ObjectRef;

    #[test]
    fn an_init_line_names_the_actor_and_shows_what_the_wire_carried() {
        let params = InitNpcClinetParams {
            npc: Some(ObjectRef::new(135)),
            npc_name: Some(FString::new("[Potion Merchant] Althea")),
            npc_type: Some(21),
            selling_grup: Some(253),
            npc_level: Some(70),
            npc_title: None,
            box_drop_type: None,
        };
        let mut bits = BitWriter::new();
        params.write_params(&mut bits, &mut AnyRefs).unwrap();
        let line = init_line(9, bits, |guid| (guid == 135).then_some("LuferPotion"));
        assert_eq!(
            line,
            "frame 9: town NPC init LuferPotion: name \"[Potion Merchant] Althea\" type 21 \
             selling_group 253 level 70 title - box_drop_type - (0 bits left)"
        );
    }
}
