//! Phase 3 UDP catalog records (plan Phase 3 Task 17): the parameter codec of every Phase 3 RPC
//! (round trip and malformed input, R-PROTO-8; the Phase 5 RPCs too, `phase_five.rs`), the two classes Task 17 added, `BP_NPC_Base_C`
//! (the spawned NPCs) and `DropBox_C` (the loot box), with an initial state and a property update
//! each, and the relevancy facts of the spawned NPCs (R3-05).
//!
//! A case is the parameters' wire form written bit by bit from the catalog types (a `bool` is its
//! bit; any other parameter is a send bit and its value; a structure is its members without send
//! bits; an array is a `u16` count and its elements). Each decodes with the generated codec to the
//! last bit and encodes back to the same bits; every shorter prefix and every enum value outside the
//! enum is refused, never a panic. Values are constructed (R-PROTO-9); the captured opens of both
//! classes are compared in `udp_phase3_golden.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeSet;

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::{FieldMask, RepContext, Replicated, ReplicatedClass};
use ro_protocol::rpcs::{
    RPCS, character_helper_component_c, mmo_player_controller_c, mmo_player_state_c,
    modular_player_character_c, npc_c, social_system_component_c,
};
use ro_protocol::udp::{BpNpcBaseCRep, DropBoxCRep, NpcCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, FString, facts, matrix};

/// The Phase 3 RPCs whose parameter type stays unresolved (an `FText`, G-X-01, G-P3-35): no
/// codec. `OpenLootContainer` has one since Task 30 (its title is an `ftext_source` that is never sent, P9-278); `LootError`, the
/// last one, moved to phase 8 pending evidence at the final review (K171 (5), G-P3-120).
const WITHOUT_CODEC: [&str; 0] = [];

/// One `InventorySlotInfo` (572 bits): six `int32`, four rune slots, the serial, the flag.
fn slot_info_spec(item: u64, amount: u64, slot: u64) -> Vec<W> {
    let mut spec: Vec<W> = [item, amount, slot, 0, 0, 0]
        .iter()
        .map(|v| W::Int(*v, 32))
        .collect();
    for _ in 0..4 {
        spec.extend([
            W::Bool(false),
            W::Bool(false),
            W::Enum(0, 6, None),
            W::Int(0, 32),
            W::Enum(0, 3, None),
            W::Enum(0, 2, None),
            W::Int(0, 32),
        ]);
    }
    spec.extend([W::Int(0, 64), W::Int(0, 8)]);
    spec
}

/// `OpenLootContainer` as the official server sends it: no title, the entries, the location.
fn open_loot_spec(name_sent: bool) -> Vec<W> {
    let mut spec = vec![W::Bool(name_sent), W::Send, W::Int(1, 16)];
    spec.extend(slot_info_spec(900_000_000, 1265, 0xFFFF_FFFF));
    spec.extend([
        W::Send,
        W::F64(-9116.38),
        W::F64(-18971.07),
        W::F64(261.51),
        W::Bool(false),
    ]);
    spec
}

/// One piece of a parameter block's wire form.
#[derive(Debug, Clone, Copy)]
enum W {
    /// The send bit of a parameter that is not a `bool`, set.
    Send,
    /// A `bool` parameter or member: its bit.
    Bool(bool),
    /// An integer of the given width.
    Int(u64, u32),
    /// An enum code of the given width, and a value of that width outside the enum if one exists.
    Enum(u64, u32, Option<u64>),
    /// An ANSI `FString`.
    Str(&'static str),
    /// An object reference: its NetGUID, packed.
    Obj(u64),
    /// A float.
    F32(f32),
    /// A double.
    F64(f64),
}

fn write(spec: &[W]) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    for piece in spec {
        match *piece {
            W::Send => w.write_bit(true),
            W::Bool(b) => w.write_bit(b),
            W::Int(v, n) | W::Enum(v, n, _) => w.write_bits(v, n),
            W::Str(s) => FString::new(s).write_bits(&mut w, "test").unwrap(),
            W::Obj(guid) => w.write_int_packed64(guid),
            W::F32(f) => w.write_bits(u64::from(f.to_bits()), 32),
            W::F64(f) => w.write_bits(f.to_bits(), 64),
        }
    }
    let n = w.num_bits();
    (w.finish(false), n)
}

/// Decodes a parameter block with an RPC's generated codec and encodes the value again.
type RoundTrip = fn(&mut BitReader<'_>) -> Result<BitWriter, DecodeError>;

struct Case {
    class: &'static str,
    name: &'static str,
    spec: Vec<W>,
    roundtrip: RoundTrip,
}

macro_rules! case {
    ($t:ty, [$($w:expr),* $(,)?]) => {
        Case {
            class: <$t>::CLASS,
            name: <$t>::NAME,
            spec: vec![$($w),*],
            roundtrip: |r| {
                let value = <$t>::decode(r)?;
                let mut w = BitWriter::new();
                value.encode(&mut w).expect("a decoded value encodes");
                Ok(w)
            },
        }
    };
}

#[path = "udp_phase3/bank.rs"]
mod bank;
#[path = "udp_phase3/cases.rs"]
mod cases;
#[path = "udp_phase3/duel.rs"]
mod duel;
#[path = "udp_phase3/item_services.rs"]
mod item_services;
#[path = "udp_phase3/level_info.rs"]
mod level_info;
#[path = "udp_phase3/moved.rs"]
mod moved;
#[path = "udp_phase3/party.rs"]
mod party;
#[path = "udp_phase3/phase_five.rs"]
mod phase_five;
#[path = "udp_phase3/player_helper.rs"]
mod player_helper;
#[path = "udp_phase3/round_trips.rs"]
mod round_trips;
#[path = "udp_phase3/tape.rs"]
mod tape;
#[path = "udp_phase3/trade.rs"]
mod trade;
#[path = "udp_phase3/upgrade.rs"]
mod upgrade;

use cases::cases;
use moved::{moved_cases, moved_to_four_cases};

fn bits_of(bytes: &[u8], n: usize) -> Vec<bool> {
    let mut r = BitReader::new(bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}
