//! The external title bonuses in the recalc (`fad` §1.8; Phase 4 Task 12): `ext(kind, value)` over the
//! titles a character holds.
//!
//! **Sources:** the battle-point ranking (the place in the primary, else the secondary ranking,
//! `0x145777FF0`) and the grandmaster title (`0x145778A90`), both read from `content.specific_title_bonus`;
//! no grandmaster value is of a kind the stat recalc reads (its kinds are 24 … 50, gathering and crafting), but
//! the gathering and crafting readers of `ext` do. The grade is the character's own
//! (`crate::craft::grandmaster`, Phase 11), added by `Player::refresh_stats`. The
//! clan ranking comes from the same table and the king's title from `content.king_title_bonus`; the writers
//! of these two were not read, they are filled in the same way (guessed, Phase 7 Task 26). Who holds what
//! comes from World ([`crate::player::titles`]). The achievement and nation-wide sources have no data.

use ro_content::TitleBonus;
use ro_protocol::enums::{EExternalBonusTypes, EPlayerRankingGroups};

use super::arith::Bounds;
use super::items::Sums;
use super::terms::RecalcInput;
use super::{ext, kind};
use crate::combat::stats::{ExternalBonuses, ExtraBonus};

/// The external title bonuses of the ranks a character holds, `(ranking, grade)`
/// (`0x145777FF0`, `0x145778A90`, `0x145742A60`; `ExternalTitleBonuses`).
///
/// Each title fills the members of one source; a later value of the same title overwrites an earlier
/// one. `AllStat` fills the five stat members. `ext` reads the strength member for both
/// `AllStat` and `StrStat` (`fad` §1.8), so a value there is listed under both kinds.
pub fn title_bonuses(
    table: &ro_content::TitleBonusTable,
    titles: &[(EPlayerRankingGroups, i32)],
) -> ExternalBonuses {
    ExternalBonuses {
        entries: titles
            .iter()
            .flat_map(|(ranking, place)| title_members(table.title(*ranking, *place)))
            .collect(),
    }
}

/// The members one title fills, `(kind, bonus)`.
pub fn title_members(bonuses: &[TitleBonus]) -> Vec<(u8, ExtraBonus)> {
    use EExternalBonusTypes as Kind;
    let mut members = std::collections::BTreeMap::new();
    for bonus in bonuses {
        let kinds: &[Kind] = match bonus.kind {
            Kind::AllStat => &[
                Kind::AllStat,
                Kind::StrStat,
                Kind::HpStat,
                Kind::DexStat,
                Kind::IntStat,
                Kind::MpStat,
            ],
            Kind::StrStat => &[Kind::AllStat, Kind::StrStat],
            _ => std::slice::from_ref(&bonus.kind),
        };
        for kind in kinds {
            members.insert(
                u8::from(*kind),
                ExtraBonus {
                    value: bonus.value,
                    is_percent: bonus.is_percent,
                },
            );
        }
    }
    members.into_iter().collect()
}

/// The six resistances' title bonuses (`fad` §1.6; the kinds 11 … 16 in the fields' order
/// `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sMagicR`, `m_sDiseaseR`, `m_sPoisonR`, read at
/// `0x1457C1D4B` …): added after the limits.
pub(super) fn resistances(bounds: &Bounds, input: &RecalcInput<'_>, sums: &mut Sums) {
    let r = &mut sums.resistances;
    for (field, kind) in [
        (&mut r.fire, kind::FIRE_RESISTANCE),
        (&mut r.cold, kind::COLD_RESISTANCE),
        (&mut r.lightning, kind::LIGHTNING_RESISTANCE),
        (&mut r.magic, kind::MAGIC_RESISTANCE),
        (&mut r.disease, kind::DISEASE_RESISTANCE),
        (&mut r.poison, kind::POISON_RESISTANCE),
    ] {
        *field = bounds.add(*field, ext(input, kind, *field), "resistance");
    }
}
