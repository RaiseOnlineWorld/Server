//! Property tests: round trips at unaligned positions and a never-panic fuzz of the reader.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use ro_bitstream::{BitReader, BitWriter, FName};

#[derive(Debug, Clone)]
enum Item {
    Bit(bool),
    Bits(u64, u32),
    Bytes(Vec<u8>),
    U16(u16),
    U32(u32),
    F64(u64),
    IntPacked(u32),
    IntWrapped(u32, u32),
    NetGuid(u64),
    FString(String),
    FName(FName),
    Vector([u64; 3]),
    Rotator([u64; 3]),
}

fn fname() -> impl Strategy<Value = FName> {
    prop_oneof![
        any::<u32>().prop_map(FName::Hardcoded),
        (".{0,12}", any::<u32>()).prop_map(|(name, number)| FName::Text { name, number }),
    ]
}

fn item() -> impl Strategy<Value = Item> {
    prop_oneof![
        any::<bool>().prop_map(Item::Bit),
        (any::<u64>(), 1u32..=64).prop_map(|(v, n)| Item::Bits(v, n)),
        proptest::collection::vec(any::<u8>(), 0..16).prop_map(Item::Bytes),
        any::<u16>().prop_map(Item::U16),
        any::<u32>().prop_map(Item::U32),
        any::<u64>().prop_map(Item::F64),
        any::<u32>().prop_map(Item::IntPacked),
        (2u32..=u32::MAX, any::<u32>()).prop_map(|(max, v)| Item::IntWrapped(v % max, max)),
        any::<u64>().prop_map(Item::NetGuid),
        ".{0,16}".prop_map(Item::FString),
        fname().prop_map(Item::FName),
        any::<[u64; 3]>().prop_map(Item::Vector),
        any::<[u64; 3]>().prop_map(Item::Rotator),
    ]
}

fn mask(value: u64, n: u32) -> u64 {
    if n >= 64 {
        value
    } else {
        value & ((1u64 << n) - 1)
    }
}

fn f(bits: u64) -> f64 {
    f64::from_bits(bits)
}

fn write_item(w: &mut BitWriter, it: &Item) {
    match it {
        Item::Bit(b) => w.write_bit(*b),
        Item::Bits(v, n) => w.write_bits(*v, *n),
        Item::Bytes(b) => w.write_bytes(b),
        Item::U16(v) => w.write_u16_le(*v),
        Item::U32(v) => w.write_u32_le(*v),
        Item::F64(v) => w.write_f64_le(f(*v)),
        Item::IntPacked(v) => w.write_int_packed(*v),
        Item::IntWrapped(v, max) => w.write_int_wrapped(*v, *max),
        Item::NetGuid(v) => w.write_net_guid(*v),
        Item::FString(s) => w.write_fstring(s).unwrap(),
        Item::FName(n) => w.write_fname(n).unwrap(),
        Item::Vector([x, y, z]) => w.write_fvector_f64(f(*x), f(*y), f(*z)),
        Item::Rotator([x, y, z]) => w.write_frotator_f64(f(*x), f(*y), f(*z)),
    }
}

fn check_item(r: &mut BitReader<'_>, it: &Item) {
    match it {
        Item::Bit(b) => assert_eq!(r.read_bit().unwrap(), *b),
        Item::Bits(v, n) => assert_eq!(r.read_bits(*n).unwrap(), mask(*v, *n)),
        Item::Bytes(b) => assert_eq!(&r.read_bytes(b.len()).unwrap(), b),
        Item::U16(v) => assert_eq!(r.read_u16_le().unwrap(), *v),
        Item::U32(v) => assert_eq!(r.read_u32_le().unwrap(), *v),
        Item::F64(v) => assert_eq!(r.read_f64_le().unwrap().to_bits(), *v),
        Item::IntPacked(v) => assert_eq!(r.read_int_packed().unwrap(), *v),
        Item::IntWrapped(v, max) => assert_eq!(r.read_int_wrapped(*max).unwrap(), *v),
        Item::NetGuid(v) => assert_eq!(r.read_net_guid().unwrap(), *v),
        Item::FString(s) => assert_eq!(&r.read_fstring(4096).unwrap(), s),
        Item::FName(n) => assert_eq!(&r.read_fname().unwrap(), n),
        Item::Vector(v) => {
            let [x, y, z] = r.read_fvector_f64().unwrap();
            assert_eq!([x.to_bits(), y.to_bits(), z.to_bits()], *v);
        }
        Item::Rotator(v) => {
            let [x, y, z] = r.read_frotator_f64().unwrap();
            assert_eq!([x.to_bits(), y.to_bits(), z.to_bits()], *v);
        }
    }
}

proptest! {
    #[test]
    fn writer_reader_round_trip_at_unaligned_positions(
        prefix in 0u32..8,
        items in proptest::collection::vec(item(), 0..24),
    ) {
        let mut w = BitWriter::new();
        w.write_bits(0b1010_1010, prefix);
        for it in &items { write_item(&mut w, it); }
        let written = w.num_bits();
        let bytes = w.finish(true);
        let mut r = BitReader::from_terminated(&bytes).unwrap();
        prop_assert_eq!(r.remaining(), written);
        prop_assert_eq!(r.read_bits(prefix).unwrap(), mask(0b1010_1010, prefix));
        for it in &items { check_item(&mut r, it); }
        prop_assert_eq!(r.remaining(), 0);
        prop_assert_eq!(r.position(), written);
    }
}

#[derive(Debug, Clone)]
enum ReadOp {
    Bit,
    Bits(u32),
    Bytes(usize),
    U16,
    U32,
    F64,
    IntPacked,
    IntPacked64,
    IntWrapped(u32),
    NetGuid,
    FString(usize),
    FName,
    Vector,
    Rotator,
}

fn read_op() -> impl Strategy<Value = ReadOp> {
    prop_oneof![
        Just(ReadOp::Bit),
        (0u32..=80).prop_map(ReadOp::Bits),
        prop_oneof![0usize..64, Just(usize::MAX), Just(usize::MAX / 8 + 1)].prop_map(ReadOp::Bytes),
        Just(ReadOp::U16),
        Just(ReadOp::U32),
        Just(ReadOp::F64),
        Just(ReadOp::IntPacked),
        Just(ReadOp::IntPacked64),
        any::<u32>().prop_map(ReadOp::IntWrapped),
        Just(ReadOp::NetGuid),
        prop_oneof![0usize..64, Just(2048usize), Just(usize::MAX)].prop_map(ReadOp::FString),
        Just(ReadOp::FName),
        Just(ReadOp::Vector),
        Just(ReadOp::Rotator),
    ]
}

fn run(r: &mut BitReader<'_>, op: &ReadOp) {
    match op {
        ReadOp::Bit => drop(r.read_bit()),
        ReadOp::Bits(n) => drop(r.read_bits(*n)),
        ReadOp::Bytes(n) => drop(r.read_bytes(*n)),
        ReadOp::U16 => drop(r.read_u16_le()),
        ReadOp::U32 => drop(r.read_u32_le()),
        ReadOp::F64 => drop(r.read_f64_le()),
        ReadOp::IntPacked => drop(r.read_int_packed()),
        ReadOp::IntPacked64 => drop(r.read_int_packed64()),
        ReadOp::IntWrapped(max) => drop(r.read_int_wrapped(*max)),
        ReadOp::NetGuid => drop(r.read_net_guid()),
        ReadOp::FString(max) => drop(r.read_fstring(*max)),
        ReadOp::FName => drop(r.read_fname()),
        ReadOp::Vector => drop(r.read_fvector_f64()),
        ReadOp::Rotator => drop(r.read_frotator_f64()),
    }
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic_and_never_pass_the_end(
        bytes in proptest::collection::vec(any::<u8>(), 0..64),
        claimed_bits in prop_oneof![0usize..600, Just(usize::MAX)],
        ops in proptest::collection::vec(read_op(), 0..32),
        terminated in any::<bool>(),
    ) {
        let reader = if terminated {
            BitReader::from_terminated(&bytes)
        } else {
            Ok(BitReader::new(&bytes, claimed_bits))
        };
        if let Ok(mut r) = reader {
            let total = r.remaining();
            prop_assert!(total <= bytes.len() * 8);
            for op in &ops {
                run(&mut r, op);
                prop_assert!(r.position() <= total);
                prop_assert_eq!(r.position() + r.remaining(), total);
            }
        }
    }
}
