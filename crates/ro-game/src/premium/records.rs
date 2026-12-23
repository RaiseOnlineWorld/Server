//! The premium records the player writes (R-PROTO-6) and the RPCs the instance queues on a UDP
//! session ([`PremiumCall`]). The login state rides s2c 0x31 (`Player::inventory_sync`): the client
//! builds its premium panel from it (`PremiumWidgetCheck` reads `GetPlayerPremium`), so a login
//! needs no RPC.
//!
//! | Record | When | Why |
//! |---|---|---|
//! | `Client_PremiumStateChange` | every change of the active premium or the list: an end, a switch, a GM | the server's body `0x1457C55D0` sends it on each change; the client stores every value on its player and shows "… is applied until …", or "Your premium is expired." for kind 0 |
//! | `ClientUpdatePremiumInfoNotice` | after the state of a GM's reload | when the official server sends it is not known (`guessed`) |
//! | `Client_SwitchPremiumResult` | the answer to every switch request | the client stores the kind and the list whatever the code is (`0x145678AA0`), so a refusal carries the state as it is; it does not store the new end on its player, so a done switch is followed by `Client_PremiumStateChange` |

use ro_protocol::FString;
use ro_protocol::enums::ESwitchPremiumResultCode;
use ro_protocol::facts;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{PremiumInfoex, PremiumMaininfo};
use ro_protocol::tcp::InventoryFullSyncPremiumInfos;
use ro_protocol::ue::DateTime;

use super::{PremiumEntry, Premiums};
use crate::server_zone::ServerZone;

/// `bPremiumType` without an active premium (`tcp.player.premium_type_none`).
const KIND_NONE: u8 = crate::player::tcp_out::PREMIUM_TYPE_NONE;
/// `iPremiumTime` without an active premium (`tcp.player.premium_time_none`).
const END_NONE: i32 = crate::player::tcp_out::PREMIUM_TIME_NONE;
/// `FDateTime` ticks in a second.
const TICKS_PER_S: i64 = facts::UDP_DATE_TIME_TICKS_PER_MS * 1000;

/// A premium RPC queued on a player's UDP session in apply, written in the replicate phase once the
/// join is written; each is reliable as its catalog record says.
#[derive(Debug, Clone, PartialEq)]
pub enum PremiumCall {
    /// `Client_SwitchPremiumResult` on the controller.
    SwitchResult(pc::ClientSwitchPremiumResultParams),
    /// `Client_PremiumStateChange` on the controller's `SocialSystemComponent`.
    StateChange(Box<social::ClientPremiumStateChangeParams>),
    /// `ClientUpdatePremiumInfoNotice()` on the controller: the client shows the premium it holds again
    /// (`0x145678720` passes the stored kind, end and list to its component).
    ShowAgain,
}

impl PremiumCall {
    /// The RPC's name, for logs.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::SwitchResult(_) => pc::ClientSwitchPremiumResultParams::NAME,
            Self::StateChange(_) => social::ClientPremiumStateChangeParams::NAME,
            Self::ShowAgain => pc::ClientUpdatePremiumInfoNoticeParams::NAME,
        }
    }
}

impl PremiumEntry {
    /// `ExpirationDate`: the end as `FDateTime` ticks of the server's local time ([`crate::server_zone`]).
    fn expiration_ticks(&self, zone: ServerZone) -> i64 {
        zone.wire_s(i64::from(self.ends_at_s()))
            .saturating_mul(TICKS_PER_S)
            .saturating_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
    }
}

impl Premiums {
    /// The active kind as the wire carries it.
    pub fn wire_kind(&self) -> u8 {
        self.active().map_or(KIND_NONE, |active| active.kind.0)
    }

    /// The active premium's end as the wire carries it: seconds of the server's local time, the field's
    /// maximum when it lies beyond it.
    pub fn wire_end(&self, zone: ServerZone) -> i32 {
        self.active().map_or(END_NONE, |active| {
            zone.wire_end(i64::from(active.ends_at_s()))
        })
    }

    /// `PremiumInfoAll` of the two RPCs.
    fn infos(&self, zone: ServerZone) -> Vec<PremiumMaininfo> {
        self.entries()
            .iter()
            .map(|entry| PremiumMaininfo {
                type_value: entry.kind.0,
                active_server: entry.server,
                expiration_date: DateTime {
                    ticks: entry.expiration_ticks(zone),
                },
            })
            .collect()
    }

    /// `PremiumInfoAllDB` of s2c 0x31.
    pub fn login_infos(&self, zone: ServerZone) -> Vec<InventoryFullSyncPremiumInfos> {
        self.entries()
            .iter()
            .map(|entry| InventoryFullSyncPremiumInfos {
                premium_type: entry.kind.0,
                active_server: entry.server,
                align_hole_after_active_server: [0; 6],
                expiration_date_ticks: entry.expiration_ticks(zone),
            })
            .collect()
    }

    /// `Client_SwitchPremiumResult(ResultCode, PremiumType, PremiumTime, PremiumInfoAll)`: how a
    /// switch ended, with the premiums as they are now.
    pub fn switch_result(
        &self,
        code: ESwitchPremiumResultCode,
        zone: ServerZone,
    ) -> pc::ClientSwitchPremiumResultParams {
        pc::ClientSwitchPremiumResultParams {
            result_code: Some(code),
            premium_type: Some(self.wire_kind()),
            premium_time: Some(self.wire_end(zone)),
            premium_info_all: Some(self.infos(zone)),
        }
    }

    /// `Client_PremiumStateChange(bPremiumType, iPremiumTime, PremiumInfoAll, PremiumInfoEx)`: the
    /// premiums as they are now. No extra premium exists, so `PremiumInfoEx` is inactive and empty
    /// (K85).
    pub fn state_change(&self, zone: ServerZone) -> social::ClientPremiumStateChangeParams {
        social::ClientPremiumStateChangeParams {
            b_premium_type: Some(self.wire_kind()),
            i_premium_time: Some(self.wire_end(zone)),
            premium_info_all: Some(self.infos(zone)),
            premium_info_ex: Some(PremiumInfoex {
                b_is_active: false,
                type_value: 0,
                ip_address: FString::default(),
                premium_type: 0,
                premium_tag: FString::default(),
                expiration_date: DateTime { ticks: 0 },
            }),
        }
    }
}
