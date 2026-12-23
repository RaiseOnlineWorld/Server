//! The in-zone channel list `SocialGameState_C.zoneChannelInfo` and the instance's own
//! `CurrentChannelSpesificRules` (R-06; Phase 2 Task 17).
//!
//! `zoneChannelInfo` is a `TArray<ZoneNetworkChannel {m_nZoneNumber, ZoneName,
//! ZoneSpesificParameters: ChannelSpesificRulesData}>` with no load or user count. World sends the
//! zone's channel list ([`ChannelEntry`]) to every instance of the zone when a channel opens or
//! closes; the instance sets the property in its apply phase and replicates it like any game-state
//! change.
//!
//! **The official form** (official session 2, `docs/phase-2/blockers.md` R-06 #2): the rows list
//! only the zone's **other** open channels (Dorion 1 listed only "7001 Dorion 2", Dorion 2 only
//! "7000 Dorion 1"), so a single-channel zone lists nothing; and every `ChannelId`, in the rows and
//! in `CurrentChannelSpesificRules`, is 1 whatever the channel ([`CHANNEL_ID`]).

use ro_protocol::FString;
use ro_protocol::facts;
use ro_protocol::structs::{ChannelSpesificRulesData, ZoneNetworkChannel};

use crate::world::{ChannelEntry, ChannelNo, ChannelRules};

/// `ChannelSpesificRulesData.ChannelId` as the official server sends it: 1 on every channel, in
/// every `zoneChannelInfo` row and in `CurrentChannelSpesificRules` (fact
/// `udp.channel_rules.channel_id`, observed; it is not the channel's index and its meaning is
/// open).
pub const CHANNEL_ID: i32 = fact_i32(facts::UDP_CHANNEL_RULES_CHANNEL_ID);

/// A cataloged integer fact as an `i32`; a value out of range fails the build.
pub(crate) const fn fact_i32(value: i64) -> i32 {
    assert!(
        value >= i32::MIN as i64 && value <= i32::MAX as i64,
        "fact out of i32 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked by the assert above"
    )]
    let v = value as i32;
    v
}

/// [`fact_i32`] as a `u32`: a negative value fails the build too.
pub(crate) const fn fact_u32(value: i64) -> u32 {
    assert!(
        value >= 0 && value <= u32::MAX as i64,
        "fact out of u32 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u32;
    v
}

/// [`fact_i32`] as a `u16`: a value out of range fails the build too.
pub(crate) const fn fact_u16(value: i64) -> u16 {
    assert!(
        value >= 0 && value <= u16::MAX as i64,
        "fact out of u16 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u16;
    v
}

/// [`fact_i32`] as a `u8`: a value out of range fails the build too.
pub(crate) const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// The `zoneChannelInfo` value of channel `own` of a zone whose open channels are `list`
/// (channel-number order): one row per **other** channel, in list order; nothing when `own` is the
/// zone's only channel.
pub fn zone_channel_info(list: &[ChannelEntry], own: ChannelNo) -> Vec<ZoneNetworkChannel> {
    list.iter()
        .filter(|entry| entry.key.channel != own)
        .map(|entry| ZoneNetworkChannel {
            m_n_zone_number: entry.wire_zone.0,
            zone_name: FString::new(&entry.name),
            zone_spesific_parameters: rules_data(entry.rules),
        })
        .collect()
}

/// `ChannelSpesificRulesData` of a channel with `rules` (`ChannelId` = [`CHANNEL_ID`]).
pub fn rules_data(rules: ChannelRules) -> ChannelSpesificRulesData {
    ChannelSpesificRulesData {
        channel_id: CHANNEL_ID,
        is_row_enable: rules.is_row_enable,
        is_crafting_disabled: rules.is_crafting_disabled,
        is_fishing_disabled: rules.is_fishing_disabled,
        is_all_drop_disabled: rules.is_all_drop_disabled,
        is_item_drop_disabled: rules.is_item_drop_disabled,
        is_gold_drop_disabled: rules.is_gold_drop_disabled,
    }
}
