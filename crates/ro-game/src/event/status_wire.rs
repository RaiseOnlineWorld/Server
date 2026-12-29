//! What the client is told of the state of the castle war and of Sevenfold (RE: `docs/phase-4/re-rpc-enums.md`
//! item 12, `docs/phase-7/re-events.md` 7-17 and 7-18, `docs/phase-7/re-daily.md`): the state, when it changes
//! next and who owns the castle or the zone. The state machines write their own pushes (R-PROTO-6).
//!
//! **Sent:** both, by the director's machines (K390 (3), `world/event/service/world_events.rs`), to every player at
//! each change and with its request for the event map.
//!
//! The dates are `FDateTime` ticks of the server's local time, as every date of the client
//! ([`crate::server_zone`]); 0 ticks when nothing is planned or the type cannot hold the moment.

use jiff::Timestamp;
use ro_protocol::FString;
use ro_protocol::facts;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::DateTime;

use super::castle_war::war::WarStatus;
use super::sevenfold::SevenfoldStatus;
use crate::server_zone::ServerZone;

/// `OwnerNation` without an owner (`guessed`: no source gives the value the official server sends then).
const NO_OWNER_NATION: i32 = 0;

fn date_time(at: Option<Timestamp>, zone: ServerZone) -> DateTime {
    let ticks = at.and_then(|at| {
        zone.wire_ms(at.as_millisecond())
            .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)?
            .checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
    });
    DateTime {
        ticks: ticks.unwrap_or(0),
    }
}

impl WarStatus {
    /// `Client_CastleDefenseWarStatusUpdate`; `owner_clan_name` = the name of the clan that owns the castle, empty
    /// for none.
    pub fn to_rpc(
        &self,
        owner_clan_name: &str,
        zone: ServerZone,
    ) -> pc::ClientCastleDefenseWarStatusUpdateParams {
        pc::ClientCastleDefenseWarStatusUpdateParams {
            new_statement: Some(self.statement),
            next_date: Some(date_time(self.next_change, zone)),
            owner_clan_name: Some(FString::new(owner_clan_name)),
        }
    }
}

impl SevenfoldStatus {
    /// `Client_SevenFoldStatusUpdate`; `owner_clan_name` = the name of the clan of the owner, empty for none.
    pub fn to_rpc(
        &self,
        owner_clan_name: &str,
        zone: ServerZone,
    ) -> pc::ClientSevenFoldStatusUpdateParams {
        pc::ClientSevenFoldStatusUpdateParams {
            new_statement: Some(self.state),
            next_date: Some(date_time(self.next_change, zone)),
            owner_clan_name: Some(FString::new(owner_clan_name)),
            owner_nation: Some(
                self.owner
                    .map_or(NO_OWNER_NATION, |owner| i32::from(u8::from(owner.nation))),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use ro_bitstream::{BitReader, BitWriter};
    use ro_content::Nation;
    use ro_protocol::enums::{ECastleDefenseWarStatement, ESevenFoldState};
    use ro_util::ClanId;

    use super::*;
    use crate::event::sevenfold::Owner;

    /// 2026-12-22 19:00 UTC, 22:00 on the official server's clock.
    fn evening() -> Timestamp {
        "2026-12-22T19:00:00Z".parse().unwrap()
    }

    /// 2026-12-22 22:00 as `FDateTime` ticks.
    fn evening_ticks() -> i64 {
        let local: Timestamp = "2026-12-22T22:00:00Z".parse().unwrap();
        local.as_millisecond() * 10_000 + 621_355_968_000_000_000
    }

    fn bytes(write: impl FnOnce(&mut BitWriter)) -> (Vec<u8>, usize) {
        let mut w = BitWriter::new();
        write(&mut w);
        let bits = w.num_bits();
        (w.finish(false), bits)
    }

    // covers: rpc:MMOPlayerController_C.Client_CastleDefenseWarStatusUpdate
    #[test]
    fn the_war_status_carries_its_state_next_change_and_owner() {
        let status = WarStatus {
            statement: ECastleDefenseWarStatement::Running,
            next_change: Some(evening()),
            holder: Some(ClanId(7)),
        };
        let call = status.to_rpc("Wolves", ServerZone::default());
        assert_eq!(
            call,
            pc::ClientCastleDefenseWarStatusUpdateParams {
                new_statement: Some(ECastleDefenseWarStatement::Running),
                next_date: Some(DateTime {
                    ticks: evening_ticks()
                }),
                owner_clan_name: Some(FString::new("Wolves")),
            }
        );
        // Round trip, and a cut message is an error, not a panic.
        let (data, bits) = bytes(|w| call.encode(w).unwrap());
        let mut r = BitReader::new(&data, bits);
        assert_eq!(
            pc::ClientCastleDefenseWarStatusUpdateParams::decode(&mut r).unwrap(),
            call
        );
        let mut short = BitReader::new(&data, bits.saturating_sub(9));
        assert!(pc::ClientCastleDefenseWarStatusUpdateParams::decode(&mut short).is_err());
        // An ended war plans nothing.
        let over = WarStatus {
            statement: ECastleDefenseWarStatement::Finished,
            next_change: None,
            holder: None,
        };
        assert_eq!(
            over.to_rpc("", ServerZone::default()).next_date,
            Some(DateTime { ticks: 0 })
        );
    }

    // covers: rpc:MMOPlayerController_C.Client_SevenFoldStatusUpdate
    #[test]
    fn the_sevenfold_status_carries_its_owner_and_nation() {
        let status = SevenfoldStatus {
            state: ESevenFoldState::JoinableOnlyOwnerClan,
            next_change: Some(evening()),
            owner: Some(Owner {
                clan: Some(ClanId(7)),
                nation: Nation::Elmorad,
            }),
        };
        let call = status.to_rpc("Lions", ServerZone::default());
        assert_eq!(
            call,
            pc::ClientSevenFoldStatusUpdateParams {
                new_statement: Some(ESevenFoldState::JoinableOnlyOwnerClan),
                next_date: Some(DateTime {
                    ticks: evening_ticks()
                }),
                owner_clan_name: Some(FString::new("Lions")),
                owner_nation: Some(2),
            }
        );
        let (data, bits) = bytes(|w| call.encode(w).unwrap());
        let mut r = BitReader::new(&data, bits);
        assert_eq!(
            pc::ClientSevenFoldStatusUpdateParams::decode(&mut r).unwrap(),
            call
        );
        let mut short = BitReader::new(&data, bits.saturating_sub(9));
        assert!(pc::ClientSevenFoldStatusUpdateParams::decode(&mut short).is_err());
        let open = SevenfoldStatus {
            state: ESevenFoldState::WaitingDestroy,
            next_change: None,
            owner: None,
        };
        let call = open.to_rpc("", ServerZone::default());
        assert_eq!(
            (call.owner_nation, call.next_date),
            (Some(NO_OWNER_NATION), Some(DateTime { ticks: 0 }))
        );
    }
}
