//! The loot settings the ported bodies read (`content.mechanic_setting`, D-7; migration
//! `content/0033`): the compiled tunables and runtime globals of the client (K141 porting rule 6,
//! K151) and the two windows of the box (K146). Read once from the content, never a literal.

use std::time::Duration;

use ro_content::{CountKey, FactorKey, MechanicSettings, MsKey, PercentKey};

/// Bit 18 of the generator's flag word `0x14C48DF38`: no drop at all (`fpl` §5.3 gate 1).
const STOP_ALL_BIT: u32 = 1 << 18;
/// Bit 29: no gold.
const STOP_GOLD_BIT: u32 = 1 << 29;
/// Bit 30: no items.
const STOP_ITEMS_BIT: u32 = 1 << 30;

/// What the loot bodies read from the settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootSettings {
    /// `LootOwnershipMs`: the owner's exclusive right (K146, guessed).
    pub ownership: Duration,
    /// `LootBoxLifeMs`: the life of a box whose template has no `box_life` (K146, observed).
    pub box_life: Duration,
    /// `LootSoloGroupKeyBase` (`0x14BEEB510`).
    pub solo_group_key_base: i64,
    /// `LootPartyCoinFactor` (`0x14BEEB57C`), as the body's `f32`.
    pub party_coin_factor: f32,
    /// `LootDropRateBonusOn` (`0x14BEEB698`).
    pub drop_rate_bonus_on: bool,
    /// `LootGoldMode` (`0x14BEEB6B8`).
    pub gold_mode: i64,
    /// `LootBoxTypeLowRollMax` (`0x14BEEB7EC`).
    pub box_type_low_roll_max: i32,
    /// `LootBoxTypeMiddleRollSpan` (`0x14BEEB7F0`).
    pub box_type_middle_roll_span: i32,
    /// `LootPremiumOnlyGateOn` (`0x14BEEB7FD`).
    pub premium_only_gate_on: bool,
    /// `LootPlayerCounterGate` (`0x14BEEC41C`).
    pub player_counter_gate: i64,
    /// `LootBoxDropTypeOn` (runtime `0x14C48DF4C`).
    pub box_drop_type_on: bool,
    /// `LootPartyDropAverageOn` (runtime `0x14C48DFDA`).
    pub party_drop_average_on: bool,
    /// `LootDropEventPercent` (runtime `0x14C48DEF1`, a byte).
    pub drop_event_percent: u8,
    /// `LootStopFlags` (runtime `0x14C48DF38`).
    pub stop_flags: u32,
}

impl LootSettings {
    /// The loot settings of the content's mechanic settings (every key is present: the loader
    /// refuses a missing one; a value beyond its type saturates to the type's edge, which the keys'
    /// ranges already exclude).
    pub fn from_mechanics(m: &MechanicSettings) -> Self {
        let count = |key| m.count(key);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the body's f32 tunable; the stored factor is a short decimal"
        )]
        let party_coin_factor = m.factor(FactorKey::LootPartyCoinFactor) as f32;
        Self {
            ownership: Duration::from_millis(u64::from(m.ms(MsKey::LootOwnershipMs))),
            box_life: Duration::from_millis(u64::from(m.ms(MsKey::LootBoxLifeMs))),
            solo_group_key_base: count(CountKey::LootSoloGroupKeyBase),
            party_coin_factor,
            drop_rate_bonus_on: count(CountKey::LootDropRateBonusOn) != 0,
            gold_mode: count(CountKey::LootGoldMode),
            box_type_low_roll_max: i32::try_from(count(CountKey::LootBoxTypeLowRollMax))
                .unwrap_or(i32::MAX),
            box_type_middle_roll_span: i32::try_from(count(CountKey::LootBoxTypeMiddleRollSpan))
                .unwrap_or(i32::MAX),
            premium_only_gate_on: count(CountKey::LootPremiumOnlyGateOn) != 0,
            player_counter_gate: count(CountKey::LootPlayerCounterGate),
            box_drop_type_on: count(CountKey::LootBoxDropTypeOn) != 0,
            party_drop_average_on: count(CountKey::LootPartyDropAverageOn) != 0,
            drop_event_percent: u8::try_from(m.percent(PercentKey::LootDropEventPercent))
                .unwrap_or(u8::MAX),
            stop_flags: u32::try_from(count(CountKey::LootStopFlags)).unwrap_or(u32::MAX),
        }
    }

    /// Bit 18 of the flag word: the generator returns at once.
    pub fn stops_all(&self) -> bool {
        self.stop_flags & STOP_ALL_BIT != 0
    }

    /// Bit 29: the gold part is skipped.
    pub fn stops_gold(&self) -> bool {
        self.stop_flags & STOP_GOLD_BIT != 0
    }

    /// Bit 30: the item part is skipped.
    pub fn stops_items(&self) -> bool {
        self.stop_flags & STOP_ITEMS_BIT != 0
    }
}
