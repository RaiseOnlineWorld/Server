//! What shortens, cheapens and improves a craft: the formulas of the craft body's helpers on the player's
//! class, premium, runes, sets and titles.

use ro_content::Content;
use ro_content::profession::CraftingRecipe;
use ro_protocol::enums::{CraftSytemType, EExternalBonusTypes};
use ro_util::Gold;

use crate::buff::profession::Raised;
use crate::player::Player;
use crate::player::stats::class_category;
use crate::random_stream::FRandomStream;

const PERCENT: i64 = 100;
/// The highest number of the roll for double experience (`RandRange(0, 10000)`).
pub(super) const DOUBLE_ROLL_MAXIMUM: i32 = 10_000;

/// `value × percent / 100`, saturated.
fn share(value: i64, percent: i64) -> i64 {
    value.saturating_mul(percent) / PERCENT
}

impl Player {
    /// The title bonus `kind` for `value` (`0x1457C84D0`).
    pub(crate) fn title_bonus(&self, kind: EExternalBonusTypes, value: i64) -> i64 {
        let value = i32::try_from(value).unwrap_or(i32::MAX);
        i64::from(self.external.ext(u8::from(kind), value))
    }

    /// `getFinalSuccessTimeByCrafting` (`0x1457CA440`): the seconds the craft of `recipe` takes, never
    /// below 1. The process speed byte of the body (`+0xACA`, above 100) is taken as the crafting speed
    /// potions' (kind 225, `AttackSpeed` 105 and 110; `guessed`, G-P4-111): its percent of the base, at most
    /// [`crate::buff::profession::PROCESS_SPEED_MOST`]; the client is told the same byte
    /// (`Client_CraftingProcessSpeedChange`, `Instance::tell_process_speed`).
    pub fn craft_seconds(&self, recipe: &CraftingRecipe, content: &Content) -> f32 {
        /// Below 2^24 (percents and seconds), so the conversion is exact.
        #[expect(clippy::cast_precision_loss, reason = "small percents and seconds")]
        fn float(value: i32) -> f32 {
            value as f32
        }
        #[expect(clippy::cast_possible_truncation, reason = "cvttss2si of the body")]
        let whole = recipe.success_time_s as i64;
        let base = recipe.success_time_s;
        let category = class_category(u8::from(self.class));
        let by_class = content
            .professions
            .class_speed(recipe.crafting_type, category);
        let premium = self
            .premiums
            .modifiers(&content.premiums)
            .crafting_speed_percent();
        let title = self.title_bonus(EExternalBonusTypes::CraftingProcessTime, whole);
        let runes = self.derived.gear.rune.crafting_speed;
        let process = self
            .profession_buff_percent(recipe.crafting_type, Raised::Speed, content)
            .clamp(0, crate::buff::profession::PROCESS_SPEED_MOST);
        let percent =
            float(by_class.max(0)) + f32::from(premium) + float(runes.max(0)) + float(process);
        let time =
            base - base * percent * 0.01 - float(i32::try_from(title.max(0)).unwrap_or(i32::MAX));
        time.max(1.0)
    }

    /// The minutes of the cooldown after `recipe` (`0x1457C9F30`).
    pub(super) fn craft_cooldown_minutes(&self, recipe: &CraftingRecipe, content: &Content) -> i64 {
        let minutes = i64::from(recipe.cooldown_minutes);
        let premium = self
            .premiums
            .modifiers(&content.premiums)
            .crafting_cooldown_percent();
        let title = self.title_bonus(EExternalBonusTypes::CraftingCooldownReduce, minutes);
        minutes
            .saturating_sub(share(minutes, i64::from(premium)))
            .saturating_sub(title.max(0))
            .max(0)
    }

    /// The gold a craft of `price` costs (`0x1457CA2C0`): the premium's, the clan's and the titles'
    /// shares are taken off the same base.
    pub(super) fn craft_cost(&self, price: Gold, content: &Content) -> Gold {
        let premium = self
            .premiums
            .modifiers(&content.premiums)
            .crafting_discount_percent();
        let title = self.title_bonus(EExternalBonusTypes::CraftingCostpriceReduce, price.0);
        Gold(
            price
                .0
                .saturating_sub(share(price.0, i64::from(premium)))
                .saturating_sub(share(
                    price.0,
                    i64::from(self.clan_bonuses.discount_percent),
                ))
                .saturating_sub(title)
                .max(0),
        )
    }

    /// The experience a craft of `base` experience of `kind` gives (`0x1457CA030`, then the roll for the
    /// double). The body's percentage `+0x12AA` (above 100) is taken as the crafting experience foods' (kind
    /// 209, `ExpPct` 110 and 115; `guessed`, G-P4-111); the clan's is neutral. A bonus event adds its own
    /// share ([`crate::gain`]).
    pub(super) fn craft_experience(
        &self,
        kind: CraftSytemType,
        base: i64,
        content: &Content,
        stream: &mut FRandomStream,
    ) -> i64 {
        let premium = self.premiums.modifiers(&content.premiums);
        let gained = base
            .saturating_add(share(
                base,
                i64::from(premium.crafting_experience_percent()),
            ))
            .saturating_add(share(
                base,
                i64::from(self.derived.gear.rune.crafting_experience.max(0)),
            ))
            .saturating_add(share(
                base,
                i64::from(self.profession_buff_percent(kind, Raised::Experience, content)),
            ))
            .saturating_add(share(base, i64::from(self.area_rates.crafting)))
            .saturating_add(self.title_bonus(EExternalBonusTypes::CraftingXp, base));
        if gained == 0 {
            return 0;
        }
        let rolled = i64::from(stream.rand_range(0, DOUBLE_ROLL_MAXIMUM));
        let chance = i64::from(premium.crafting_double_experience_percent())
            .saturating_mul(PERCENT)
            .saturating_add(i64::from(
                self.derived.gear.set.crafting_double_experience_rate,
            ));
        let title = self.title_bonus(EExternalBonusTypes::CraftingDoubleXpRateBonus, chance);
        if rolled <= title.saturating_mul(PERCENT).saturating_add(chance) {
            gained.saturating_mul(2)
        } else {
            gained
        }
    }
}
