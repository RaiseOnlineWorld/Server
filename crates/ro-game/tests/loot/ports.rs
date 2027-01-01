//! The ported loot bodies against `fpl` §5.7 and §7's vectors (K141 porting rule 8): pure
//! functions of seeded inputs.

use ro_content::{
    DropGroupId, DropLevelLimit, DropLimit, DropMember, DropRate, DropReward, DropSlotDef,
    Expiration, MonsterGroupMember, Nation, RuneLayout,
};
use ro_game::loot::box_type::{BoxTypeRoll, at_spawn};
use ro_game::loot::gold::{self, Eligible, PartyMember, gold_amount, party_coin_drop};
use ro_game::loot::group::{self, LooterTraits};
use ro_game::loot::limits::{Admission, DropLimitView};
use ro_game::loot::owner::{self, Damager, OwnerNpc, select, select_random};
use ro_game::loot::roll::{
    self, ChannelDrops, DropContent, DropLooter, DropNpc, LootStreams, SPECIAL_ITEM, slot_roll,
};
use ro_game::loot::runes::rune_slots;
use ro_game::loot::{DropEntry, DropRune, GOLD_ITEM, LootSettings, MAX_DROP_ENTRIES};
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_protocol::enums::{ERuinType, ItemFlag};
use ro_util::{ItemId, NpcId, ZoneId};

use super::{MONSTER, item_content, settings};

fn stream(seed: u32) -> FRandomStream {
    FRandomStream::with_seed(seed)
}

#[test]
fn streams_match_the_loot_vectors() {
    // fpl §7: seed before → seed after, RandRange(1, 10000), RandRange(70, 100).
    for (seed, after, roll, spread) in [
        (0x0000_0001u32, 0x41CC_E7A0u32, 2571, 77),
        (0x0000_0000, 0x3619_636B, 2114, 76),
        (0x1234_5678, 0x956D_2A43, 5837, 88),
        (0xDEAD_BEEF, 0xACA2_26E6, 6744, 90),
    ] {
        let mut s = stream(seed);
        assert_eq!(s.rand_range(1, 10_000), roll, "{seed:#x}");
        assert_eq!(s.seed, after, "{seed:#x}");
        assert_eq!(stream(seed).rand_range(70, 100), spread, "{seed:#x}");
    }
    // The chain from seed 1.
    let mut s = stream(1);
    let chain = [
        s.rand_range(1, 10_000),
        s.rand_range(70, 100),
        s.rand_range(1, 9),
        s.rand_range(1, 2),
    ];
    assert_eq!(chain, [2571, 79, 1, 1]);
}

fn members(n: usize, level: u8) -> Vec<PartyMember> {
    vec![
        PartyMember {
            level,
            distance_to_looter_m: 10.0,
            distance_to_npc_m: 10.0,
            alive: true,
            merchant: false,
            excluded: false,
            drop_percent: 0,
        };
        n
    ]
}

#[test]
fn gold_mode_3_matches_the_examples() {
    // fpl §5.7: draws 85 then 4 (seed 0x1c) and 100 then 9 (seed 0x94).
    let gold = |money, n, seed| gold_amount(3, money, &members(n, 60), 0.3, &mut stream(seed));
    assert_eq!(gold(100, 0, 0x1c), Ok(89));
    assert_eq!(gold(100, 3, 0x1c), Ok(198));
    assert_eq!(gold(100, 2, 0x1c), Ok(188));
    assert_eq!(gold(20_000, 8, 0x94), Ok(gold::GOLD_CAP));
    assert_eq!(gold::GOLD_CAP, 32_500);
}

#[test]
fn party_coin_drop_matches() {
    let eligible = Eligible {
        sum_levels: 180,
        count: 3,
    };
    assert_eq!(party_coin_drop(89, true, eligible, 0.3), Ok(169));
    assert_eq!(party_coin_drop(89, false, eligible, 0.3), Ok(89));
    assert_eq!(party_coin_drop(0, true, eligible, 0.3), Ok(0));
}

fn npc(money: i32, level: u8) -> DropNpc<'static> {
    DropNpc {
        npc: MONSTER,
        level,
        money,
        maximum_gold_drop_level: DropLevelLimit::Unlimited,
        premium_limit: &[],
        room_type: 5,
    }
}

fn looter(level: u8) -> DropLooter<'static> {
    DropLooter {
        traits: LooterTraits {
            level,
            zone: ZoneId(21),
            nation: Nation::Karus,
            gear_score: 0,
            action_points: 0,
            party_size: 0,
        },
        premium: None,
        party: &[],
        increase_drop_rate: 0,
        rune_drop_bonus: 0,
        counter_gate_flag: 0,
        counter_gate_value: 0,
    }
}

/// The generator over `content` with the monster's streams seeded from `seed`.
fn generate_with(
    content: &ro_content::Content,
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    limits: &mut DropLimitView,
    streams: &mut UnitStreams,
) -> Vec<DropEntry> {
    let mut looter_a = FRandomStream::default();
    let mut loot = LootStreams {
        npc: streams,
        looter_a: &mut looter_a,
        reseed: 7,
    };
    roll::generate(
        npc,
        looter,
        DropContent {
            tables: &content.drops,
            limits: &content.drop_limits,
        },
        limits,
        &mut loot,
        &settings(content),
        ChannelDrops::default(),
        1_800_000_000,
    )
    .unwrap()
}

fn gold_of(entries: &[DropEntry]) -> Option<i32> {
    entries
        .iter()
        .find(|e| e.item == GOLD_ITEM)
        .map(|e| e.count)
}

#[test]
fn no_gold_entry_for_a_looter_more_than_30_levels_above() {
    let content = item_content(|b| b);
    let mut s = UnitStreams::seeded(9);
    let entries = generate_with(
        &content,
        &npc(100, 4),
        &looter(57),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(gold_of(&entries), None);
    // 34 = 4 + 30 still gets gold, 35 does not.
    let entries = generate_with(
        &content,
        &npc(100, 4),
        &looter(34),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert!(gold_of(&entries).is_some());
    let entries = generate_with(
        &content,
        &npc(100, 4),
        &looter(35),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(gold_of(&entries), None);
}

#[test]
fn gold_level_column_gates_the_gold() {
    let content = item_content(|b| b);
    let mut s = UnitStreams::seeded(9);
    let mut gated = npc(100, 60);
    gated.maximum_gold_drop_level = DropLevelLimit::UpTo(50);
    assert_eq!(
        gold_of(&generate_with(
            &content,
            &gated,
            &looter(51),
            &mut DropLimitView::default(),
            &mut s
        )),
        None
    );
    assert!(
        gold_of(&generate_with(
            &content,
            &gated,
            &looter(50),
            &mut DropLimitView::default(),
            &mut s
        ))
        .is_some()
    );
}

#[test]
fn gold_entry_is_pushed_even_when_it_is_zero() {
    let content = item_content(|b| b);
    let mut s = UnitStreams::seeded(9);
    // money 1: (70..=100 × 1) / 100 = 0.
    let entries = generate_with(
        &content,
        &npc(1, 10),
        &looter(10),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(entries.len(), 1);
    assert_eq!(gold_of(&entries), Some(0));
}

#[test]
fn drop_chance_adds_percentages_of_the_table_chance() {
    let content = item_content(|b| b);
    let mut s = settings(&content);
    assert_eq!(roll::chance(1500, 5, 0, 0, &s), 1575);
    s.drop_event_percent = 50;
    assert_eq!(roll::chance(1500, 100, 0, 0, &s), 3750);
}

#[test]
fn drop_roll_is_one_to_ten_thousand() {
    assert_eq!(slot_roll(stream(0x1234_5678).step()), 5837);
    assert_eq!(slot_roll(0), 1);
    assert_eq!(slot_roll(u32::MAX), 10_000);
}

const SWORD: ItemId = ItemId(120_010_041);
const POTION: ItemId = ItemId(389_010_000);
const ARROW: ItemId = ItemId(391_010_000);

fn slot(item: ItemId, rate: Option<u16>) -> DropSlotDef {
    DropSlotDef {
        reward: DropReward::Item(item),
        rate: rate.map(DropRate),
        rune_layout: RuneLayout::None,
    }
}

#[test]
fn every_live_slot_takes_exactly_one_draw_first() {
    // Three slots: one without a chance (no draw), two that never fire at chance 0 ... 1.
    let content = item_content(|b| {
        b.drop_link(MONSTER, MONSTER.0)
            .drop_slot(MONSTER.0, slot(SWORD, Some(1)))
            .drop_slot(MONSTER.0, slot(POTION, None))
            .drop_slot(MONSTER.0, slot(ARROW, Some(1)))
    });
    let mut s = UnitStreams::seeded(3);
    let before = s.b;
    let entries = generate_with(
        &content,
        &npc(0, 10),
        &looter(10),
        &mut DropLimitView::default(),
        &mut s,
    );
    let mut expected = before;
    let mut fired = 0;
    for _ in 0..2 {
        if slot_roll(expected.step()) <= 1 {
            fired += 1;
        }
    }
    assert_eq!(s.b, expected, "two draws of stream B");
    assert_eq!(entries.len(), fired);
}

fn member(n: u16, item: ItemId, weight: u32) -> MonsterGroupMember {
    MonsterGroupMember::unconditional(
        n,
        DropMember {
            item,
            amount: 2,
            duration: 77,
            expiration: Expiration::Minutes(60),
            weight,
        },
    )
}

/// The lottery as `fpl` §5.3 writes it, for comparison.
fn reference_lottery(weights: &[u32], s: &mut FRandomStream) -> Option<usize> {
    let mut cells = vec![0u8; 10_000];
    let mut pos = 0usize;
    for (i, w) in weights.iter().enumerate().take(251) {
        if pos > 9_999 {
            break;
        }
        let w = (*w as usize).min(10_000 - pos);
        for c in &mut cells[pos..pos + w] {
            *c = (i + 1) as u8;
        }
        pos += w;
    }
    let mut remaining = 10_000i32;
    for k in 0..10_000usize {
        let j = k + ro_game::random_stream::truncate(
            ro_game::random_stream::fraction_of(s.step()) * remaining as f32,
        ) as usize;
        if j != k {
            cells.swap(k, j);
        }
        remaining -= 1;
    }
    let at =
        ro_game::random_stream::truncate(ro_game::random_stream::fraction_of(s.step()) * 10_000.0)
            as usize;
    (cells[at] as usize).checked_sub(1)
}

fn traits() -> LooterTraits {
    looter(10).traits
}

#[test]
fn group_lottery_fills_cells_by_weight_and_leaves_the_rest_empty() {
    let members = vec![member(1, SWORD, 2_500), member(2, POTION, 2_500)];
    let (mut picks, mut empty) = ([0usize; 2], 0usize);
    for seed in 0..200u32 {
        let (mut a, mut b) = (stream(seed), stream(seed));
        let ours = group::draw(&members, &traits(), &mut a);
        assert_eq!(
            ours,
            reference_lottery(&[2_500, 2_500], &mut b),
            "seed {seed}"
        );
        match ours {
            Some(i) => picks[i] += 1,
            None => empty += 1,
        }
    }
    // Half the cells are empty: some draws give nothing, both members drop.
    assert!(empty > 0 && picks[0] > 0 && picks[1] > 0);
}

#[test]
fn group_lottery_cuts_at_251_members_and_10000_cells() {
    // 300 members of 40 cells: the first 250 fill the 10,000 cells, the rest never drop.
    let members: Vec<MonsterGroupMember> = (0..300).map(|i| member(i, SWORD, 40)).collect();
    for seed in 0..50u32 {
        let pick = group::draw(&members, &traits(), &mut stream(seed));
        assert!(pick.is_some_and(|p| p < 250), "seed {seed}: {pick:?}");
    }
}

#[test]
fn group_lottery_takes_10001_draws() {
    let members = vec![member(1, SWORD, 10_000)];
    let mut ours = stream(5);
    let mut expected = stream(5);
    assert_eq!(group::draw(&members, &traits(), &mut ours), Some(0));
    for _ in 0..10_001 {
        expected.step();
    }
    assert_eq!(ours, expected);
}

fn limit(maximum: u32, rune: u32) -> DropLimit {
    DropLimit {
        maximum_drop: maximum,
        reset_minutes: 60,
        rune_maximum_drop: rune,
        rune_reset_minutes: 60,
    }
}

#[test]
fn drop_cap_stops_the_item_and_zero_means_no_cap() {
    let mut view = DropLimitView::default();
    assert_eq!(
        view.admit(SWORD, &limit(0, 0)),
        Admission::Admitted { runes: true }
    );
    assert_eq!(view.pending(), None, "no cap, no pending item");
    assert_eq!(
        view.admit(SWORD, &limit(1, 0)),
        Admission::Admitted { runes: true }
    );
    view.apply_world(SWORD, view.counts(SWORD), true);
    assert_eq!(
        view.admit(SWORD, &limit(1, 0)),
        Admission::Refused,
        "cap of 1 reached"
    );
    // The rune cap lets the item drop without its rune step.
    let mut view = DropLimitView::default();
    assert_eq!(
        view.admit(POTION, &limit(0, 1)),
        Admission::Admitted { runes: true }
    );
    view.apply_world(POTION, view.counts(POTION), true);
    assert_eq!(
        view.admit(POTION, &limit(0, 1)),
        Admission::Admitted { runes: false }
    );
}

#[test]
fn pending_capped_item_stops_every_capped_drop_until_cleared() {
    let mut view = DropLimitView::default();
    assert_eq!(
        view.admit(SWORD, &limit(5, 0)),
        Admission::Admitted { runes: true }
    );
    assert_eq!(view.pending(), Some(SWORD));
    // Any item with a cap row, even with no cap, waits.
    assert_eq!(view.admit(POTION, &limit(0, 0)), Admission::Refused);
    assert_eq!(view.take_increments().len(), 1);
    view.apply_world(POTION, view.counts(POTION), true);
    assert_eq!(
        view.pending(),
        Some(SWORD),
        "another item's answer does not clear it"
    );
    view.apply_world(SWORD, view.counts(SWORD), true);
    assert_eq!(view.pending(), None);
    assert_eq!(
        view.admit(POTION, &limit(0, 0)),
        Admission::Admitted { runes: true }
    );
}

#[test]
fn record_is_not_cleared_between_slots() {
    // A group pick (duration 77, expiry 60 minutes, flag) then a direct slot: the direct entry
    // inherits the duration, the expiry and the flag; its count is its own.
    let mut flagged = member(1, POTION, 10_000);
    flagged.item_flag = ItemFlag::ItemFlagBound;
    let content = item_content(|b| {
        b.drop_link(MONSTER, MONSTER.0)
            .drop_slot(
                MONSTER.0,
                DropSlotDef {
                    reward: DropReward::Group(DropGroupId(7)),
                    rate: Some(DropRate(10_000)),
                    rune_layout: RuneLayout::None,
                },
            )
            .drop_slot(MONSTER.0, slot(SWORD, Some(10_000)))
            .drop_group(DropGroupId(7), vec![flagged])
    });
    let mut s = UnitStreams::seeded(11);
    let entries = generate_with(
        &content,
        &npc(0, 10),
        &looter(10),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(entries.len(), 2);
    assert_eq!((entries[0].item, entries[0].count), (POTION, 2));
    assert_eq!((entries[1].item, entries[1].count), (SWORD, 1));
    assert_eq!(
        (entries[1].duration, entries[1].expiration, entries[1].flag),
        (77, 60, ItemFlag::ItemFlagBound)
    );
    // A rune block the rune cap skips is inherited too.
    let content = item_content(|b| {
        b.drop_link(MONSTER, MONSTER.0)
            .drop_slot(
                MONSTER.0,
                DropSlotDef {
                    reward: DropReward::Item(POTION),
                    rate: Some(DropRate(10_000)),
                    rune_layout: RuneLayout::from_code(8),
                },
            )
            .drop_slot(
                MONSTER.0,
                DropSlotDef {
                    reward: DropReward::Item(SWORD),
                    rate: Some(DropRate(10_000)),
                    rune_layout: RuneLayout::None,
                },
            )
            .drop_limit(SWORD, limit(0, 1))
    });
    let mut view = DropLimitView::default();
    view.apply_world(
        SWORD,
        ro_game::loot::limits::DropCounts {
            drops: 0,
            rune_drops: 1,
        },
        false,
    );
    let entries = generate_with(&content, &npc(0, 10), &looter(10), &mut view, &mut s);
    assert_eq!(entries[1].runes, [DropRune::open(ERuinType::Unlock); 4]);
}

#[test]
fn arrows_drop_15_pieces() {
    let content = item_content(|b| {
        b.drop_link(MONSTER, MONSTER.0)
            .drop_slot(MONSTER.0, slot(ARROW, Some(10_000)))
            .drop_slot(MONSTER.0, slot(SWORD, Some(10_000)))
    });
    let mut s = UnitStreams::seeded(1);
    let entries = generate_with(
        &content,
        &npc(0, 10),
        &looter(10),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(entries.iter().map(|e| e.count).collect::<Vec<_>>(), [15, 1]);
}

#[test]
fn special_item_800654000_gets_its_duration_and_expiry() {
    let content = item_content(|b| {
        b.drop_link(MONSTER, MONSTER.0)
            .drop_slot(MONSTER.0, slot(SPECIAL_ITEM, Some(10_000)))
    });
    let mut s = UnitStreams::seeded(2);
    let mut expected = s.b;
    expected.step(); // the slot's draw
    let duration = ro_game::random_stream::truncate(
        ro_game::random_stream::fraction_of(expected.step()) * 95.0,
    )
    .clamp(1, 90);
    let entries = generate_with(
        &content,
        &npc(0, 10),
        &looter(10),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(entries[0].duration, duration);
    assert_eq!(entries[0].expiration, 1_800_000_000 + 5_184_000);
    assert_eq!(s.b, expected);
}

#[test]
fn rune_layouts_follow_the_client_table() {
    let u = DropRune::open(ERuinType::Unlock);
    let l = DropRune::open(ERuinType::Lock);
    let c = DropRune::CLOSED;
    let fixed = |code| rune_slots(RuneLayout::from_code(code), &mut stream(1));
    assert_eq!(fixed(0), [c; 4]);
    assert_eq!(fixed(6), [u, u, c, c]);
    assert_eq!(fixed(30), [l, l, l, c]);
    assert_eq!(fixed(22), [l, l, u, u]);
    assert_eq!(fixed(53), [u, u, u, l]);
    // Random counts use the monster's stream A: RandRange(1, 4) of seed 1 is 2.
    assert_eq!(stream(1).rand_range(1, 4), 2);
    assert_eq!(fixed(3), [u, u, c, c]);
    assert_eq!(fixed(31), [l, l, c, c]);
    // Layout 41: r = 2 opens U, L, U, U.
    assert_eq!(fixed(41), [u, l, u, u]);
}

#[test]
fn result_list_holds_at_most_12_entries_with_gold() {
    let content = item_content(|b| {
        let mut b = b.drop_link(MONSTER, MONSTER.0);
        for _ in 0..12 {
            b = b.drop_slot(MONSTER.0, slot(SWORD, Some(10_000)));
        }
        b
    });
    let mut s = UnitStreams::seeded(4);
    let entries = generate_with(
        &content,
        &npc(100, 10),
        &looter(10),
        &mut DropLimitView::default(),
        &mut s,
    );
    assert_eq!(entries.len(), MAX_DROP_ENTRIES);
    assert_eq!(entries[0].item, GOLD_ITEM);
}

fn damager(player: ro_game::unit::PlayerId, id: i64, damage: i64, distance_m: f32) -> Damager {
    Damager {
        player,
        id,
        damage,
        party: None,
        clan: None,
        nation: Nation::Karus,
        distance_m,
        valid: true,
    }
}

fn ids() -> (
    ro_game::unit::PlayerId,
    ro_game::unit::PlayerId,
    ro_game::unit::PlayerId,
) {
    let mut map: slotmap::SlotMap<ro_game::unit::PlayerId, ()> = slotmap::SlotMap::with_key();
    (map.insert(()), map.insert(()), map.insert(()))
}

fn owner_npc(mode: u8) -> OwnerNpc {
    OwnerNpc {
        box_drop_type: mode,
        mode_switch: 1,
        ai_hp_turn_max: 0,
        max_health: 1000,
    }
}

#[test]
fn owner_mode_0_is_the_largest_sum_with_ties_to_the_later_entry() {
    let (a, b, c) = ids();
    // A solo damager counts without a range test.
    let list = [
        damager(a, 1, 300, 10.0),
        damager(b, 2, 500, 900.0),
        damager(c, 3, 500, 1.0),
    ];
    assert_eq!(
        select(&list, &owner_npc(0), true, 255, Some(a), &mut stream(1)),
        Some(c)
    );
    // The flag off forces mode 0 whatever the box drop type.
    assert_eq!(
        select(&list, &owner_npc(6), false, 255, Some(a), &mut stream(1)),
        Some(c)
    );
    assert_eq!(owner::effective_mode(&owner_npc(6), false), 0);
}

#[test]
fn owner_modes_1_2_6_8_follow_the_body() {
    let (a, b, c) = ids();
    let list = [
        damager(a, 1, 10, 10.0),
        damager(b, 2, 900, 10.0),
        damager(c, 3, 900, 60.0),
    ];
    // Mode 1: uniform among the damagers within 50 m, index trunc(frac × 2) of stream A.
    let mut s = stream(1);
    let index = ro_game::random_stream::truncate(
        ro_game::random_stream::fraction_of(stream(1).step()) * 2.0,
    ) as usize;
    assert_eq!(
        select(&list, &owner_npc(1), true, 255, None, &mut s),
        Some([a, b][index])
    );
    // Mode 2: a damager below 5 % of the maximum HP (50) is out: only b.
    assert_eq!(
        select(&list, &owner_npc(2), true, 255, None, &mut stream(1)),
        Some(b)
    );
    // Mode 6: the last attacker.
    assert_eq!(
        select(&list, &owner_npc(6), true, 255, Some(c), &mut stream(1)),
        Some(c)
    );
    // Mode 8, as written: the first candidate's cells (10 × 1000 × 0.01 = 100) … a draws a or b,
    // both in range; with nobody in range the last attacker.
    let owner8 = select(&list, &owner_npc(8), true, 255, Some(c), &mut stream(1));
    assert!(owner8 == Some(a) || owner8 == Some(b));
    let far = [damager(a, 1, 10, 80.0)];
    assert_eq!(
        select(&far, &owner_npc(8), true, 255, Some(c), &mut stream(1)),
        Some(c)
    );
}

/// K411 (22): Thunderbreath's loot goes to a random attacker or party (official guide F 16931): the draw of mode 1
/// whatever the box drop type and the flag; the top damager is not preferred.
#[test]
fn a_time_boss_draws_its_owner_among_the_attackers_in_range() {
    let (a, b, c) = ids();
    let list = [
        damager(a, 1, 10, 10.0),
        damager(b, 2, 900, 10.0),
        damager(c, 3, 900, 60.0),
    ];
    let index = ro_game::random_stream::truncate(
        ro_game::random_stream::fraction_of(stream(1).step()) * 2.0,
    ) as usize;
    assert_eq!(
        select_random(&list, 255, &mut stream(1)),
        Some([a, b][index])
    );
    assert_eq!(
        select_random(&list, 255, &mut stream(1)),
        select(&list, &owner_npc(1), true, 255, None, &mut stream(1)),
        "the same draw as mode 1"
    );
    // Over many monsters the smallest attacker wins too, and the one out of range never.
    let mut s = stream(7);
    let owners: Vec<_> = (0..64).map(|_| select_random(&list, 255, &mut s)).collect();
    assert!(owners.contains(&Some(a)) && owners.contains(&Some(b)));
    assert!(!owners.contains(&Some(c)));
    assert_eq!(
        select_random(&[damager(a, 1, 10, 80.0)], 255, &mut stream(1)),
        None
    );
}

#[test]
fn owner_modes_3_and_7_give_no_owner() {
    let (a, ..) = ids();
    let list = [damager(a, 1, 10, 10.0)];
    for mode in [3, 7] {
        assert_eq!(
            select(&list, &owner_npc(mode), true, 255, Some(a), &mut stream(1)),
            None
        );
    }
    // Modes 4 and 5 by clan: no clan, no owner.
    assert_eq!(
        select(&list, &owner_npc(4), true, 255, Some(a), &mut stream(1)),
        None
    );
}

const ROLL: BoxTypeRoll = BoxTypeRoll {
    low_max: 2000,
    middle_span: 4000,
};

#[test]
fn box_type_follows_the_title_when_the_flag_is_on() {
    for title in [0, 1, 2, 4, 5, 6, 8] {
        assert_eq!(
            at_spawn(title, true, &mut stream(1), ROLL),
            u8::try_from(title).unwrap()
        );
    }
    // Title 3: RandRange(1, 10000) of seed 1 is 2571: above 2000, not above 6000 → 1.
    assert_eq!(at_spawn(3, true, &mut stream(1), ROLL), 1);
    // 0x12345678 → 5837 → 1; 0xDEADBEEF → 6744 → 2; seed 0 → 2114 → 1.
    assert_eq!(at_spawn(3, true, &mut stream(0xDEAD_BEEF), ROLL), 2);
    // Title 7: RandRange(1, 2).
    assert_eq!(at_spawn(7, true, &mut stream(1), ROLL), 1);
    assert_eq!(at_spawn(9, true, &mut stream(1), ROLL), 0);
}

#[test]
fn box_type_is_0_while_the_flag_is_off() {
    let mut s = stream(1);
    assert_eq!(at_spawn(3, false, &mut s, ROLL), 0);
    assert_eq!(at_spawn(8, false, &mut s, ROLL), 0);
    assert_eq!(s, stream(1), "no draw while the flag is off");
}

#[test]
fn loot_settings_read_the_seeded_keys() {
    let content = item_content(|b| b);
    let s: LootSettings = settings(&content);
    assert_eq!(s.gold_mode, gold::mode::THREE);
    assert_eq!(s.ownership, std::time::Duration::from_secs(30));
    assert_eq!(s.box_life, std::time::Duration::from_secs(30));
    assert!(!s.box_drop_type_on && !s.stops_all() && !s.stops_gold() && !s.stops_items());
    let _ = NpcId(0);
}
