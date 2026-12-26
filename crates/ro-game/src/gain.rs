//! What a player gains, with everything that raises it: **the one place where all rates meet** (Phase 7
//! Task 24). Whoever gives monster experience, loot gold or battle points of a kill calls the function here
//! with the receiver's own share, and nobody adds a bonus elsewhere. So a bonus is never counted twice and
//! never forgotten for a party member, a pet's pick-up or the ROW Assistant: they all end here.
//!
//! **The rule.** Every bonus is its own percent of the *share*, truncated, and all are added; none is a
//! percent of an amount already raised. For gold this is the client's own body (`0x1457CAC60`: premium,
//! gear, event, clan, then the external bonus 22). That an event adds to the premium instead of multiplying it is
//! proven by the official recording of 2026-12-22 (1 + 5 + 3 = 9); for the rest it is guessed. The order below
//! is the order of that body and changes no amount.
//!
//! | # | Source | Experience of a monster | Gold of a box | Battle points of a kill |
//! |---|---|---|---|---|
//! | 0 | the share | after the split between the damagers, then the party | the receiver's part of the box | `loyalty_source` of the zone |
//! | 1 | premium | percent of the level | percent | points |
//! | 2 | worn runes and sets | percent | percent | points |
//! | 3 | bonus event ([`AreaRates`]) | percent | percent | percent |
//! | 4 | running boost or food (Phase 4 Tasks 37 and 38c, [`crate::buff::gains`]) | percent | percent | points |
//! | 5 | clan (Phase 6 Task 12b) | percent | percent | points |
//! | 6 | titles (`ext`, kinds 23, 22, 21) | percent or a number | percent | points |
//!
//! The experience of professions has bodies of its own, which add in the same way: the event joins in
//! `Player::craft_experience` and [`crate::craft::fishing::catch_experience`], before their roll for the
//! double.
//!
//! **When a bonus counts** is when the gain is given, not when the fight began: experience and battle
//! points at the moment of the death, gold at the pick-up (the body reads the event there), a craft when
//! it is exchanged, a fish when it is caught.
//!
//! **Not raised by anything:** the rewards of quests (the user's rule K299 (3): an experience event does not
//! raise them), events, the sign-in and coupons (fixed amounts the client shows before), the experience a
//! revive gives back, what a game master gives, and gold from trades and sales (guessed: no source names a
//! bonus for them). The chance of a drop is not a gain of this kind ([`crate::loot::roll::chance`]); no
//! bonus event raises it yet. K299 (3) allows an own drop event, an operator raising the drop rate: not
//! built.

use ro_content::Content;
use ro_protocol::enums::EExternalBonusTypes;
use ro_util::{Exp, Gold};

use crate::player::Player;
use crate::premium::raised_by;

/// What the bonus events add at the place where a player stands, percent of the share; 0 = nothing. The
/// instance keeps it right on each of its players ([`crate::event::bonus`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AreaRates {
    /// The experience of monsters.
    pub experience: u16,
    /// The gold of loot boxes.
    pub gold: u16,
    /// The battle points of a kill.
    pub battle_points: u16,
    /// The experience of gathering professions.
    pub gathering: u16,
    /// The experience of crafting professions.
    pub crafting: u16,
}

impl Player {
    /// The experience the player gets for its `share` of a monster.
    pub fn monster_experience(&self, share: Exp, content: &Content) -> Exp {
        if share.0 <= 0 {
            return Exp(0);
        }
        let premium = self
            .premiums
            .modifiers(&content.premiums)
            .experience_percent(self.level);
        let raised = raised_by(
            share.0,
            [
                premium,
                u16::from(self.derived.gear.experience_gain),
                self.area_rates.experience,
                self.boosted_experience_percent(content),
                self.clan_bonuses.experience_percent,
            ],
        );
        let title = self.title_bonus(EExternalBonusTypes::MonsterXp, share.0);
        Exp(raised.saturating_add(title).max(0))
    }

    /// The gold the player gets for its `share` of a loot box, in pieces.
    pub fn loot_gold(&self, share: i64, content: &Content) -> Gold {
        if share <= 0 {
            return Gold(0);
        }
        let premium = self.premiums.modifiers(&content.premiums).gold_percent();
        let raised = raised_by(
            share,
            [
                premium,
                u16::from(self.derived.gear.coin_gain),
                self.area_rates.gold,
                self.boosted_gold_percent(content),
                self.clan_bonuses.gold_percent,
            ],
        );
        let title = self.title_bonus(EExternalBonusTypes::EarnedDropGold, share);
        Gold(raised.saturating_add(title).max(0))
    }

    /// The battle points the player gets for a kill the zone rewards with `zone_points`. A kill without a
    /// reward stays without one, whatever the player wears.
    pub fn kill_battle_points(&self, zone_points: i64, content: &Content) -> i64 {
        if zone_points <= 0 {
            return zone_points;
        }
        raised_by(zone_points, [self.area_rates.battle_points])
            .saturating_add(self.premiums.modifiers(&content.premiums).kill_loyalty())
            .saturating_add(i64::from(self.derived.gear.battle_points))
            .saturating_add(self.boosted_battle_points(content))
            .saturating_add(i64::from(self.clan_bonuses.battle_points))
            .saturating_add(self.title_bonus(EExternalBonusTypes::BattlePoint, zone_points))
            .max(0)
    }
}
