//! The production ports as the models of the parity tests (Phase 3 Task 34; K141): each function
//! runs a body on the session's inputs through `support/model.rs`'s draw enumeration.
//!
//! - P-DMG, P-LB: `GetDamage` with the recalc's fields (Task 24, `combat::get_damage`), the type-1
//!   leg of `Superior Impact` (Task 25, `magic::type1::hit`), each landed hit's distribution over
//!   the spread `RandRange(0, trunc(0.2 × hitB))`.
//! - P-HIT: a monster's hit on a player (no client body: HDKO F7, `guessed (HDKO)`,
//!   `combat::monster_hit`) and the HP change's class passive (`combat::hp_change::apply_damage`).
//! - P-GOLD: the gold of gold mode 3 (Task 30, `loot::gold::gold_amount`): `money × RandRange(70,
//!   100) / 100`, then `+ RandRange(1, 9)` above 10, capped at 32,500.

#![allow(dead_code, reason = "each parity test uses its part of the module")]

use std::time::Instant;

use ro_content::Content;
use ro_game::combat::hp_change::apply_damage;
use ro_game::combat::monster_hit::monster_hit;
use ro_game::combat::{CombatFields, CombatSettings, DamageKind, HitBand, HpSource, get_damage};
use ro_game::loot::gold::gold_amount;
use ro_game::loot::settings::LootSettings;
use ro_game::magic::type1::{hit, skill_rows};
use ro_game::random_stream::{FRandomStream, UnitStreams};

use crate::model::{self, Lcg, Pmf};

/// The attack kinds of the tested groups (§8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The basic attack R.
    Basic,
    /// `Superior Impact` (S1, protocol §4.4).
    SuperiorImpact,
}

/// The landed damage of one `Kind` hit of `a` on `t` with the given streams, `None` for a miss.
fn landed(
    content: &Content,
    settings: &CombatSettings,
    kind: Kind,
    a: &CombatFields,
    t: &CombatFields,
    streams: &mut UnitStreams,
) -> Option<i64> {
    let now = Instant::now();
    let out = match kind {
        Kind::Basic => get_damage(a, t, None, streams, settings, now).unwrap(),
        Kind::SuperiorImpact => {
            let id = ro_content::MagicId(crate::rows::SUPERIOR_IMPACT);
            let def = content.magic.get(id).expect("Superior Impact's rows");
            let rows = skill_rows(def, &content.magic);
            hit(a, t, &rows, streams, settings, now).unwrap()
        }
    };
    assert_eq!(out.refusal, None, "the body refused the hit");
    out.band
        .filter(|b| b.lands())
        .map(|_| i64::from(out.damage))
}

/// The distribution of a landed `kind` hit of `a` on `t` (§8.3 check 3: the port's spread).
pub fn damage_pmf(
    lcg: &Lcg,
    content: &Content,
    settings: &CombatSettings,
    kind: Kind,
    a: &CombatFields,
    t: &CombatFields,
) -> Pmf {
    model::landed_pmf(lcg, |s| landed(content, settings, kind, a, t, s))
}

/// The least and the largest landed `kind` hit of `a` on `t` (§8.3 check 2, §8.9).
pub fn damage_range(
    lcg: &Lcg,
    content: &Content,
    settings: &CombatSettings,
    kind: Kind,
    a: &CombatFields,
    t: &CombatFields,
) -> (i64, i64) {
    model::landed_range(lcg, |s| landed(content, settings, kind, a, t, s))
}

/// The share of `kind` hits of `a` on `t` that miss (the band 4 of the hit roll; §8.2: reported,
/// not tested): the hit roll's draw is the first of stream A, one draw.
pub fn miss_share(
    lcg: &Lcg,
    content: &Content,
    settings: &CombatSettings,
    kind: Kind,
    a: &CombatFields,
    t: &CombatFields,
) -> f64 {
    let pmf = model::by_fraction(|j| {
        let mut streams = UnitStreams {
            a: lcg.stream_drawing(j, 0),
            b: FRandomStream::with_seed(1),
        };
        i64::from(landed(content, settings, kind, a, t, &mut streams).is_none())
    });
    pmf.index_of(1).map_or(0.0, |i| pmf.probs[i])
}

/// The band number of a monster's hit roll (stream B's first draw at fraction `j`).
fn band_at(
    lcg: &Lcg,
    settings: &CombatSettings,
    m: &CombatFields,
    p: &CombatFields,
    j: u32,
) -> HitBand {
    let mut streams = UnitStreams {
        a: FRandomStream::with_seed(1),
        b: lcg.stream_drawing(j, 0),
    };
    let (_, band) = monster_hit(m, p, &mut streams, &settings.monster_hit).unwrap();
    assert_eq!(
        streams.b.seed,
        model::Lcg::state_of(j, 0),
        "one draw of stream B"
    );
    band
}

/// The HP a player loses to a monster's hit of `pre` (the HP change's class passive; nothing else
/// of the change applies to a living player at full HP). The change must not draw.
fn hp_loss(settings: &CombatSettings, p: &CombatFields, pre: i64) -> i64 {
    let mut stream = FRandomStream::with_seed(7);
    let before = stream;
    let source = HpSource {
        is_player: false,
        is_self: false,
    };
    let amount = i32::try_from(-pre).unwrap();
    let change = apply_damage(
        p,
        amount,
        Some(source),
        DamageKind::Basic,
        &mut stream,
        settings,
    )
    .unwrap();
    assert_eq!(stream, before, "the HP change drew nothing");
    -i64::from(change.shown)
}

/// The distribution of the HP a landed hit of the monster `m` takes from the player `p` (§8.4):
/// the bands of the hit roll (stream B) weigh the spread of each landing band (stream A), then
/// the class passive.
pub fn monster_hit_pmf(
    lcg: &Lcg,
    settings: &CombatSettings,
    m: &CombatFields,
    p: &CombatFields,
) -> Pmf {
    let band_value = |j| i64::from(band_at(lcg, settings, m, p, j).number());
    let bands = model::by_fraction(band_value);
    let mut parts = Vec::new();
    for (value, prob) in bands.values.iter().zip(&bands.probs) {
        let band_j = model::fraction_of_value(band_value, *value);
        let band = band_at(lcg, settings, m, p, band_j);
        if !band.lands() {
            continue;
        }
        let pre = model::by_fraction(|j| {
            let mut streams = UnitStreams {
                a: lcg.stream_drawing(j, 0),
                b: lcg.stream_drawing(band_j, 0),
            };
            let (damage, got) = monster_hit(m, p, &mut streams, &settings.monster_hit).unwrap();
            assert_eq!(got, band, "the band of stream B's fixed draw");
            assert_eq!(
                streams.a.seed,
                model::Lcg::state_of(j, 0),
                "one draw of stream A"
            );
            i64::from(damage)
        });
        parts.push((*prob, pre.map(|d| hp_loss(settings, p, d))));
    }
    Pmf::mixture(&parts)
}

/// The least and the largest HP a landed hit of `m` takes from `p`: over the landing bands, the
/// spread's first and last fraction, then the class passive.
pub fn monster_hit_range(
    lcg: &Lcg,
    settings: &CombatSettings,
    m: &CombatFields,
    p: &CombatFields,
) -> (i64, i64) {
    let band_value = |j| i64::from(band_at(lcg, settings, m, p, j).number());
    let bands = model::by_fraction(band_value);
    let mut range: Option<(i64, i64)> = None;
    for value in &bands.values {
        let band_j = model::fraction_of_value(band_value, *value);
        if !band_at(lcg, settings, m, p, band_j).lands() {
            continue;
        }
        let at = |j: u32| {
            let mut streams = UnitStreams {
                a: lcg.stream_drawing(j, 0),
                b: lcg.stream_drawing(band_j, 0),
            };
            let (damage, _) = monster_hit(m, p, &mut streams, &settings.monster_hit).unwrap();
            hp_loss(settings, p, i64::from(damage))
        };
        let (low, high) = (at(0), at(model::FRACTIONS - 1));
        range = Some(range.map_or((low, high), |(l, h)| (l.min(low), h.max(high))));
    }
    range.expect("a landing band")
}

/// The distribution of the gold of a monster of `money` for a looter without a party (§8.8): the
/// two draws of stream B (the model of gold mode 3 named in the module documentation), each a
/// distribution of the port's `RandRange`, combined through `gold_amount` itself.
pub fn gold_pmf(lcg: &Lcg, content: &Content, money: i32) -> Pmf {
    let settings = LootSettings::from_mechanics(&content.mechanics);
    // fpl §5.3: the spread 70 … 100 percent and the extra 1 … 9.
    let spread = model::one_draw_pmf(lcg, |s| i64::from(s.rand_range(70, 100)));
    let extra = model::one_draw_pmf(lcg, |s| i64::from(s.rand_range(1, 9)));
    let spread_at = |j: u32| i64::from(lcg.stream_drawing(j, 0).rand_range(70, 100));
    let mut parts = Vec::new();
    for (r1, p1) in spread.values.iter().zip(&spread.probs) {
        let j1 = model::fraction_of_value(spread_at, *r1);
        for (r2, p2) in extra.values.iter().zip(&extra.probs) {
            // The second draw follows the first on the same stream: search the first state's low
            // bits for one whose next draw gives r2.
            let (first, second) = (0..512u32)
                .find_map(|low| {
                    let first = model::Lcg::state_of(j1, low);
                    let mut next = FRandomStream {
                        initial_seed: 0,
                        seed: first,
                    };
                    (i64::from(next.rand_range(1, 9)) == *r2).then_some((first, next.seed))
                })
                .expect("a state for both draws");
            let mut stream = FRandomStream {
                initial_seed: 0,
                seed: lcg.previous(first),
            };
            let gold = gold_amount(
                settings.gold_mode,
                money,
                &[],
                settings.party_coin_factor,
                &mut stream,
            )
            .unwrap();
            assert_eq!(stream.seed, second, "gold mode 3 took its two draws");
            parts.push((i64::from(gold), p1 * p2));
        }
    }
    Pmf::from_weighted(parts)
}
