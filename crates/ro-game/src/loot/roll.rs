//! The drop generator, a port of `GiveNpcHaveItem(HiggerPlayer, DropList)` (thunk `0x14553E2C0` →
//! body `0x1457921B0`; `fpl` §5.3, K141), in the body's order: the gates, the gold, the 12 slots
//! with one draw each, `direct_item` and `group_pick` with the drop caps, the rune slots and the
//! special item 800654000. A pure function of its seeded inputs (R-ARCH-8): the instance calls it
//! in the apply of the kill credit and keeps what it drew.
//!
//! **The one record.** The body keeps one mutable `NpcItemDropList` `cur`, zero at the start, and
//! pushes copies of it. A field a later slot does not set keeps the earlier value: a direct slot
//! after a group pick inherits its duration, expiry and flag, and a slot whose rune step the rune
//! cap skips inherits the earlier rune block. The port keeps that record as it is.
//!
//! **Inputs without a source yet** (porting rule 7, neutral values): the monster's premium list
//! (spawner data, no monster row carries one), the party (Phase 6), the looter's
//! `m_IncreaseDropRateItem` and rune drop bonus `+0xB9C` (sets and runes, Phase 4), the two looter
//! fields of gate 3 without a reflected name (`OPEN(+0x2C80)`, `OPEN(+0x2C85)`, `fpl` O9).

use ro_content::{DropLevelLimit, DropReward, DropTables, ItemDropLimits, RuneLayout};
use ro_util::{ItemId, NpcId};

use super::gold::{self, PartyMember};
use super::group::{self, LooterTraits};
use super::limits::{Admission, DropLimitView};
use super::runes::rune_slots;
use super::settings::LootSettings;
use super::{DropEntry, GOLD_ITEM, MAX_DROP_ENTRIES};
use crate::random_stream::{FRandomStream, UnitStreams, fraction_of, truncate};

/// The looter more than this many levels above the monster gets no gold (an unsigned compare of
/// the two level bytes, `looter.L <= npc.L + 30`).
pub const GOLD_LEVEL_GAP: u16 = 30;
/// The roll's scale (`trunc(frac × 10000.0f) + 1`).
const ROLL_SCALE: f32 = 10_000.0;
/// The roll's offset (`+ 1`: 1 ..= 10000).
const ROLL_OFFSET: i32 = 1;
/// The divisor of the chance bonuses (`/ 100`).
const PERCENT: i64 = 100;
/// The arrows of 391,010,000 ..= 392,009,999 drop 15 pieces (`(item + 0xE8B1A930) < 1000000`).
const ARROW_FIRST: i32 = 391_010_000;
/// One past the last arrow number.
const ARROW_END: i32 = 392_010_000;
/// The pieces of an arrow drop.
const ARROW_PIECES: i32 = 15;
/// The pieces of every other direct drop.
const SINGLE_PIECE: i32 = 1;
/// The special item (`0x2FB902B0`).
pub const SPECIAL_ITEM: ItemId = ItemId(800_654_000);
/// Its duration's scale (`trunc(frac × 95.0f)`).
const SPECIAL_DURATION_SCALE: f32 = 95.0;
/// Its duration's lower clamp.
const SPECIAL_DURATION_MIN: i32 = 1;
/// Its duration's upper clamp.
const SPECIAL_DURATION_MAX: i32 = 90;
/// Its expiry after `now`, seconds (60 days).
const SPECIAL_EXPIRY_S: i32 = 5_184_000;
/// `CurrentRomType` of no room (`None`, 5), the room of gate 3.
const ROOM_TYPE_NONE: u8 = 5;
/// The value of the looter's gate-3 flag that arms the gate (`looter.byte[+0x2C85] == 1`).
const COUNTER_GATE_ARMED: u8 = 1;

/// The monster as the generator reads it (`InitMonsterInfo`, `fpl` §9.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropNpc<'a> {
    /// `m_sSid`: the drop table is the one numbered as the monster.
    pub npc: NpcId,
    /// `m_bLevel`.
    pub level: u8,
    /// `trunc_i32(m_iMoney)` (`+0xF28`); 0 without a value.
    pub money: i32,
    /// `m_sMaxGoldDropLevel` (`+0x1394`).
    pub maximum_gold_drop_level: DropLevelLimit,
    /// `DropPremiumLimit` (`+0xFA8`): the premium types the monster drops for; empty in Phase 3.
    pub premium_limit: &'a [u8],
    /// `CurrentRomType` (`+0xFA4`).
    pub room_type: u8,
}

/// The premium of a looter that has an active one, as gate 2 and gate 5 read it (`HasActivePremium`,
/// `PremiumRow`; Phase 4 Task 14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LooterPremium<'a> {
    /// The `Type` of each entry of `PremiumInfoAll`.
    pub types: &'a [u8],
    /// `PremiumRow(looter).DropPercent`.
    pub drop_percent: u16,
}

/// The looter as the generator reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropLooter<'a> {
    /// What the group lottery reads (level, zone, nation, gear score, action points, party size).
    pub traits: LooterTraits,
    /// `None` without an active premium.
    pub premium: Option<LooterPremium<'a>>,
    /// The members of the looter's party here, the looter among them (`looter.PartID >= 0`); empty
    /// without a party (Phase 6 Task 6).
    pub party: &'a [PartyMember],
    /// `m_IncreaseDropRateItem` (`+0x13A4`), from the worn set rows.
    pub increase_drop_rate: i32,
    /// The rune drop-rate bonus `+0xB9C` (`ERuinType::BOOSTDROPRATE`), from the worn runes.
    pub rune_drop_bonus: i32,
    /// `+0x2C85`: the flag that arms gate 3. The player's helper runs (Phase 4 Task 33; inferred: the
    /// gate's 36000 is the "10:00:00" of the helper window's drop time, `fpl` O9).
    pub counter_gate_flag: u8,
    /// `+0x2C80`: the counter gate 3 compares: the seconds the helper ran today (inferred, as above).
    pub counter_gate_value: i32,
}

/// The channel's drop switches (`ChannelSpesificRulesData`, `content.zone_channel_rule`; read from
/// their names, guessed): all drops, the items, the gold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelDrops {
    /// `IsAllDropDisabled`.
    pub all_disabled: bool,
    /// `IsItemDropDisabled`.
    pub items_disabled: bool,
    /// `IsGoldDropDisabled`.
    pub gold_disabled: bool,
}

/// The streams the generator draws from.
#[derive(Debug)]
pub struct LootStreams<'a> {
    /// The monster's two streams: B for the gold, the slots, the lottery and the special duration;
    /// A for the rune slots.
    pub npc: &'a mut UnitStreams,
    /// The looter's stream A, reseeded at every call (gate 4).
    pub looter_a: &'a mut FRandomStream,
    /// The seed of the reseed, drawn from the instance's injected RNG (the body uses a new GUID).
    pub reseed: u32,
}

/// The content the generator reads.
#[derive(Debug, Clone, Copy)]
pub struct DropContent<'a> {
    /// The drop tables and groups.
    pub tables: &'a DropTables,
    /// The drop caps.
    pub limits: &'a ItemDropLimits,
}

/// Why the generator gave nothing at all (the gates of `fpl` §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// Bit 18 of the flag word, or the channel rule `IsAllDropDisabled`.
    Stopped,
    /// A premium-only monster and a looter without one of its premium types (gate 2).
    PremiumOnly,
    /// The per-player gate 3.
    CounterGate,
}

/// The drop list of the monster `npc` for `looter` (at most [`MAX_DROP_ENTRIES`] entries, gold
/// included), in the body's order; `now_unix_s` is the expiry base of the special item. `limits`
/// is the instance's view of the drop caps; the generator increments it.
///
/// # Errors
/// [`Closed`] when a gate stops the generator; [`gold::GoldOverflow`] is logged by the caller and
/// is not an error here: such a monster gets no gold entry.
#[allow(
    clippy::too_many_arguments,
    reason = "the body's inputs, each its own source"
)]
pub fn generate(
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    content: DropContent<'_>,
    limits: &mut DropLimitView,
    streams: &mut LootStreams<'_>,
    settings: &LootSettings,
    channel: ChannelDrops,
    now_unix_s: i32,
) -> Result<Vec<DropEntry>, Closed> {
    // Gate 1.
    if settings.stops_all() || channel.all_disabled {
        return Err(Closed::Stopped);
    }
    // Gate 2.
    if settings.premium_only_gate_on && !npc.premium_limit.is_empty() {
        let allowed = looter
            .premium
            .is_some_and(|p| p.types.iter().any(|t| npc.premium_limit.contains(t)));
        if !allowed {
            return Err(Closed::PremiumOnly);
        }
    }
    // Gate 3.
    if settings.player_counter_gate > 0
        && npc.room_type == ROOM_TYPE_NONE
        && looter.counter_gate_flag == COUNTER_GATE_ARMED
        && i64::from(looter.counter_gate_value) > settings.player_counter_gate
    {
        return Err(Closed::CounterGate);
    }
    // Gate 4: the looter's stream A is reseeded.
    *streams.looter_a = FRandomStream::with_seed(streams.reseed);
    // Gate 5 and 6: the drop percent.
    let drop_pct = drop_percent(looter, settings);

    let mut out: Vec<DropEntry> = Vec::with_capacity(MAX_DROP_ENTRIES);
    let mut cur = DropEntry::EMPTY;

    if !settings.stops_gold() && !channel.gold_disabled {
        gold_part(npc, looter, settings, streams, &mut cur, &mut out);
    }
    if !settings.stops_items() && !channel.items_disabled {
        items_part(
            npc, looter, content, limits, streams, settings, drop_pct, now_unix_s, &mut cur,
            &mut out,
        );
    }
    Ok(out)
}

/// Gates 5 and 6: the premium drop percent, or the party's average while the runtime flag is on.
fn drop_percent(looter: &DropLooter<'_>, settings: &LootSettings) -> u16 {
    let mut drop_pct = looter.premium.map_or(0, |p| p.drop_percent);
    if settings.party_drop_average_on && !looter.party.is_empty() {
        let mut sum: u32 = 0;
        let mut n: u32 = 0;
        for m in looter.party {
            if m.alive && m.distance_to_npc_m <= gold::PARTY_RANGE_M {
                sum = sum.saturating_add(u32::from(m.drop_percent));
                n = n.saturating_add(1);
            }
        }
        if n > 1 {
            drop_pct = u16::try_from(sum / n).unwrap_or(u16::MAX);
        }
    }
    drop_pct
}

/// The gold part: one entry [`GOLD_ITEM`] with `max(gold, 0)` pieces, pushed even when it is 0.
fn gold_part(
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    settings: &LootSettings,
    streams: &mut LootStreams<'_>,
    cur: &mut DropEntry,
    out: &mut Vec<DropEntry>,
) {
    let level = looter.traits.level;
    if npc.money <= 0
        || !npc.maximum_gold_drop_level.allows(i32::from(level))
        || u16::from(level) > u16::from(npc.level) + GOLD_LEVEL_GAP
    {
        return;
    }
    let gold = match gold::gold_amount(
        settings.gold_mode,
        npc.money,
        looter.party,
        settings.party_coin_factor,
        &mut streams.npc.b,
    ) {
        Ok(gold) => gold,
        Err(error) => {
            tracing::error!(npc_id = npc.npc.0, %error, "no gold entry");
            return;
        }
    };
    cur.item = GOLD_ITEM;
    cur.count = gold.max(0);
    out.push(*cur);
}

/// The chance of a slot whose table chance is `pct` (`fpl` §5.3) for a looter of drop percent
/// `drop_pct`, `m_IncreaseDropRateItem` `increase_drop_rate` and rune bonus `rune_drop_bonus`:
/// every bonus is a percentage of the table chance, added; computed in `i64`.
pub fn chance(
    pct: u16,
    drop_pct: u16,
    increase_drop_rate: i32,
    rune_drop_bonus: i32,
    settings: &LootSettings,
) -> i64 {
    let pct = i64::from(pct);
    let mut chance = pct;
    if settings.drop_event_percent != 0 {
        chance = (i64::from(settings.drop_event_percent) * pct) / PERCENT + pct;
    }
    if drop_pct != 0 {
        chance += (i64::from(drop_pct) * pct) / PERCENT;
    }
    if increase_drop_rate > 0 && settings.drop_rate_bonus_on {
        chance += (i64::from(increase_drop_rate) * pct) / PERCENT;
    }
    if rune_drop_bonus > 0 {
        chance += (pct * i64::from(rune_drop_bonus)) / PERCENT;
    }
    chance
}

/// The roll of one slot from its draw: `trunc(frac(s) × 10000.0f) + 1`, 1 ..= 10000.
pub fn slot_roll(step: u32) -> i32 {
    truncate(fraction_of(step) * ROLL_SCALE) + ROLL_OFFSET
}

/// The item part: the 12 slots of the monster's table.
#[allow(clippy::too_many_arguments, reason = "the body's state, passed whole")]
fn items_part(
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    content: DropContent<'_>,
    limits: &mut DropLimitView,
    streams: &mut LootStreams<'_>,
    settings: &LootSettings,
    drop_pct: u16,
    now_unix_s: i32,
    cur: &mut DropEntry,
    out: &mut Vec<DropEntry>,
) {
    let Some(table) = content.tables.table_for(npc.npc) else {
        return;
    };
    for slot in &table.slots {
        let Some(rate) = slot.rate else {
            continue;
        };
        if rate.0 == 0 {
            continue;
        }
        // Exactly one draw per live slot, before anything else.
        let step = streams.npc.b.step();
        let chance = chance(
            rate.0,
            drop_pct,
            looter.increase_drop_rate,
            looter.rune_drop_bonus,
            settings,
        );
        if i64::from(slot_roll(step)) > chance {
            continue;
        }
        match slot.reward {
            DropReward::Group(group) => {
                group_pick(
                    group, looter, content, limits, streams, now_unix_s, cur, out,
                );
            }
            DropReward::Item(item) => direct_item(
                item,
                slot.rune_layout,
                content,
                limits,
                streams,
                now_unix_s,
                cur,
                out,
            ),
        }
    }
}

/// `direct_item(item, slot)`.
#[allow(clippy::too_many_arguments, reason = "the body's state, passed whole")]
fn direct_item(
    item: ItemId,
    rune_layout: RuneLayout,
    content: DropContent<'_>,
    limits: &mut DropLimitView,
    streams: &mut LootStreams<'_>,
    now_unix_s: i32,
    cur: &mut DropEntry,
    out: &mut Vec<DropEntry>,
) {
    cur.item = item;
    let mut runes = true;
    if let Some(lim) = content.limits.get(item) {
        match limits.admit(item, lim) {
            Admission::Refused => return,
            Admission::Admitted { runes: ok } => runes = ok,
        }
    }
    if runes {
        cur.runes = rune_slots(rune_layout, &mut streams.npc.a);
    }
    cur.count = if (ARROW_FIRST..ARROW_END).contains(&item.0) {
        ARROW_PIECES
    } else {
        SINGLE_PIECE
    };
    special(cur, &mut streams.npc.b, now_unix_s);
    if out.len() < MAX_DROP_ENTRIES {
        out.push(*cur);
    }
}

/// `group_pick(group_id)`.
#[allow(clippy::too_many_arguments, reason = "the body's state, passed whole")]
fn group_pick(
    group: ro_content::DropGroupId,
    looter: &DropLooter<'_>,
    content: DropContent<'_>,
    limits: &mut DropLimitView,
    streams: &mut LootStreams<'_>,
    now_unix_s: i32,
    cur: &mut DropEntry,
    out: &mut Vec<DropEntry>,
) {
    let Some(members) = content.tables.group(group).filter(|m| !m.is_empty()) else {
        return;
    };
    let Some(pick) = group::draw(members, &looter.traits, &mut streams.npc.b) else {
        return;
    };
    let Some(e) = members.get(pick) else {
        return;
    };
    let item = e.member.item;
    if item.0 <= 0 {
        return;
    }
    let mut runes = true;
    if let Some(lim) = content.limits.get(item) {
        match limits.admit(item, lim) {
            Admission::Refused => return,
            Admission::Admitted { runes: ok } => runes = ok,
        }
    }
    cur.item = item;
    cur.count = i32::try_from(e.member.amount).unwrap_or(i32::MAX);
    if item == SPECIAL_ITEM {
        special(cur, &mut streams.npc.b, now_unix_s);
    } else {
        cur.duration = e.member.duration;
        cur.expiration = stored_expiration(e.member.expiration);
    }
    cur.flag = e.item_flag;
    if runes {
        cur.runes = rune_slots(e.rune_layout, &mut streams.npc.a);
    }
    if out.len() < MAX_DROP_ENTRIES {
        out.push(*cur);
    }
}

/// The stored number of an expiry (`e.i32[+0x38]`).
fn stored_expiration(expiration: ro_content::Expiration) -> i32 {
    let value = match expiration {
        ro_content::Expiration::Never => 0,
        ro_content::Expiration::Minutes(m) => m,
        ro_content::Expiration::UnixSeconds(s) => s,
    };
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// `special_800654000(cur)`: only for [`SPECIAL_ITEM`], a duration of 1 ..= 90 from one draw of
/// stream B and an expiry 60 days after `now`.
fn special(cur: &mut DropEntry, stream_b: &mut FRandomStream, now_unix_s: i32) {
    if cur.item != SPECIAL_ITEM {
        return;
    }
    let duration = truncate(fraction_of(stream_b.step()) * SPECIAL_DURATION_SCALE);
    cur.duration = duration.clamp(SPECIAL_DURATION_MIN, SPECIAL_DURATION_MAX);
    cur.expiration = now_unix_s.saturating_add(SPECIAL_EXPIRY_S);
}
