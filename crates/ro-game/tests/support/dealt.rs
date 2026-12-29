//! The deterministic checks of §8.3 check 1 on the hits the observation priest dealt (the HP
//! bookkeeping and the MP cost), shared by the routine deterministic damage test
//! (`parity/deterministic_damage.rs`) and the registered P-DMG test (`parity/damage.rs`).

use ro_content::{Content, MagicId};
use ro_game::magic::costs::{ReleaseInputs, release_costs};
use ro_game::regen::{self, RegenSettings};
use ro_pcap::Fixture;
use ro_protocol::{Dir, TcpMessage, decode_tcp};

use crate::samples::{self, Hit};

/// Mountain Harpie's maximum HP in the recording of 2026-12-12 (client build 2026-12-04): its HP
/// records cap at it (`docs/phase-3/parity.md` §3). The stored row holds the 21,200 of client build
/// 2026-12-17 since K362 (content migration 9009), so the bookkeeping of that session uses the
/// session's own value.
pub const M1_MAX_HEALTH_2026_12_12: i32 = 16_480;

/// §8.3 check 1, the HP bookkeeping of the 2026-12-12 hits on Mountain Harpie: within a fight, the
/// target's HP after a hit is its HP after the previous one, raised by the whole regeneration ticks
/// of the port that fell between them (K160: `trunc(5 % × max HP)` up to the maximum,
/// `regen::monster_tick`; they reach observers on UDP only), minus the hit. Returns the number of
/// compared pairs.
pub fn check_bookkeeping(content: &Content, hits: &[Hit]) -> usize {
    let settings = RegenSettings::new(&content.mechanics, false);
    let mut unit = crate::common::player(&crate::common::warrior_row(), 1).unit;
    unit.max_health = M1_MAX_HEALTH_2026_12_12;
    let max = i64::from(M1_MAX_HEALTH_2026_12_12);
    let mut compared = 0;
    let mut sorted: Vec<&Hit> = hits.iter().collect();
    sorted.sort_by_key(|h| h.frame);
    for pair in sorted.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.kill != b.kill || a.is_lethal() {
            continue;
        }
        let mut before = a.hp_after;
        loop {
            if before - b.value == b.hp_after {
                break;
            }
            unit.health = i32::try_from(before).unwrap();
            let tick = i64::from(regen::monster_tick(&unit, &settings).unwrap());
            assert!(
                tick > 0 && before < max,
                "frame {}: no number of regeneration ticks from {} gives {} + {}",
                b.frame,
                a.hp_after,
                b.hp_after,
                b.value
            );
            before = (before + tick).min(max);
        }
        compared += 1;
    }
    compared
}

/// §8.3 check 1, the MP cost: each `Superior Impact` cast's own MP record is the MP record before it
/// less the port's cost of the release (`FlySkillConsume`, `magic::costs::release_costs`). Returns
/// the number of compared casts.
pub fn check_mp_cost(content: &Content, fx: &Fixture) -> usize {
    let id = MagicId(crate::rows::SUPERIOR_IMPACT);
    let def = content.magic.get(id).expect("Superior Impact's rows");
    let inputs = ReleaseInputs {
        cooldown_stamp_on: false,
        instant_cast: false,
    };
    let cost = release_costs(&def.base, content.magic.type2_row_of(id), inputs).mana;
    let mut compared = 0;
    for (kill, records) in samples::combat_kills(fx) {
        let mut before: Option<u32> = None;
        let mut cast = false;
        for (dir, frame, bytes) in &records {
            match decode_tcp(*dir, bytes) {
                Ok(TcpMessage::SkillCastPhaseBroadcast(c)) if *dir == Dir::S2C => {
                    cast = c.skill_id == u32::try_from(id.0).unwrap();
                }
                Ok(TcpMessage::PartyMemberMpUpdate(m)) => {
                    if cast {
                        let was = before.unwrap_or_else(|| {
                            panic!("{kill}: no MP record before the cast of frame {frame}")
                        });
                        assert_eq!(
                            i64::from(was) - i64::from(m.mp),
                            i64::from(cost),
                            "{kill}: the MP drop of the cast of frame {frame}"
                        );
                        compared += 1;
                        cast = false;
                    }
                    before = Some(m.mp);
                }
                _ => {}
            }
        }
    }
    compared
}
