//! The clan requests and calls of a player's UDP session (Phase 6 Task 10, [`crate::social::clan::wire`]).

use super::{SessionError, Stage, UdpSession, ZoneNet, params, pawn};
use crate::social::clan::bank_desk::BankRequest;
use crate::social::clan::wire::{ClanCall, ClanRequest};
use ro_net_ue::Bits;
use ro_protocol::enums::EBankaServer;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::{DecodeError, FString};

/// A parameter the engine leaves out is 0: nobody has that id.
const NOBODY: i32 = 0;

/// The text of a parameter; one that is no text becomes the empty one, which the owner judges.
fn text(value: Option<&FString>) -> String {
    value
        .and_then(|value| value.to_text().ok())
        .unwrap_or_default()
}

/// The clan request of the RPC `name` on `class`; `Ok(None)` for another RPC.
pub(super) fn decode_clan_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<ClanRequest>, DecodeError> {
    Ok(Some(match (class, name) {
        (pawn::ServerInviteClanMemberParams::CLASS, pawn::ServerInviteClanMemberParams::NAME) => {
            let p = params::<pawn::ServerInviteClanMemberParams>(payload)?;
            ClanRequest::Invite(p.target_id.unwrap_or(NOBODY))
        }
        (
            ps::ServerStatePartyInviteClanParams::CLASS,
            ps::ServerStatePartyInviteClanParams::NAME,
        ) => {
            let p = params::<ps::ServerStatePartyInviteClanParams>(payload)?;
            ClanRequest::Invite(p.user_id.unwrap_or(NOBODY))
        }
        (
            pawn::ServerClanInviteAcceptedParams::CLASS,
            pawn::ServerClanInviteAcceptedParams::NAME,
        ) => {
            let p = params::<pawn::ServerClanInviteAcceptedParams>(payload)?;
            ClanRequest::Accept(p.clan_atan_player_id.unwrap_or(NOBODY))
        }
        (
            pawn::ServerClanInviteRejectedParams::CLASS,
            pawn::ServerClanInviteRejectedParams::NAME,
        ) => {
            let p = params::<pawn::ServerClanInviteRejectedParams>(payload)?;
            ClanRequest::Decline(p.clan_atan_player_id.unwrap_or(NOBODY))
        }
        (pawn::ServerClanMemberRemovedParams::CLASS, pawn::ServerClanMemberRemovedParams::NAME) => {
            let p = params::<pawn::ServerClanMemberRemovedParams>(payload)?;
            ClanRequest::PvpRosterRemove(p.removed_player_id.unwrap_or(NOBODY))
        }
        (
            social::ServerGetGuildMemberInfoParams::CLASS,
            social::ServerGetGuildMemberInfoParams::NAME,
        ) => {
            params::<social::ServerGetGuildMemberInfoParams>(payload)?;
            ClanRequest::Members
        }
        (
            social::ServerUpdateClanNoticeParams::CLASS,
            social::ServerUpdateClanNoticeParams::NAME,
        ) => {
            let p = params::<social::ServerUpdateClanNoticeParams>(payload)?;
            ClanRequest::Notice(text(p.new_notice.as_ref()))
        }
        (
            social::ServerClanNameChangeRequestParams::CLASS,
            social::ServerClanNameChangeRequestParams::NAME,
        ) => {
            let p = params::<social::ServerClanNameChangeRequestParams>(payload)?;
            ClanRequest::Rename(text(p.new_clan_name.as_ref()))
        }
        (pawn::ServerClanBankaOpenParams::CLASS, pawn::ServerClanBankaOpenParams::NAME) => {
            params::<pawn::ServerClanBankaOpenParams>(payload)?;
            ClanRequest::Bank(BankRequest::Open)
        }
        (pawn::ServerClanBankaCloseParams::CLASS, pawn::ServerClanBankaCloseParams::NAME) => {
            params::<pawn::ServerClanBankaCloseParams>(payload)?;
            ClanRequest::Bank(BankRequest::Close)
        }
        (pawn::ServerClanBankaIslemParams::CLASS, pawn::ServerClanBankaIslemParams::NAME) => {
            let p = params::<pawn::ServerClanBankaIslemParams>(payload)?;
            ClanRequest::Bank(BankRequest::Move {
                operation: p.type_value.unwrap_or(EBankaServer::BankaToInventory),
                bank_slot: p.bank_slot_index.unwrap_or(0),
                target_slot: p.target_slot.unwrap_or(0),
                amount: p.amount.unwrap_or(0),
            })
        }
        (
            pawn::ServerClanBankaGoldIslemParams::CLASS,
            pawn::ServerClanBankaGoldIslemParams::NAME,
        ) => {
            let p = params::<pawn::ServerClanBankaGoldIslemParams>(payload)?;
            ClanRequest::Bank(BankRequest::Coins {
                kind: p.b_type.unwrap_or(0),
                amount: p.amount.unwrap_or(0),
            })
        }
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// Apply phase: queues a clan call, written in the next replicate phase; before the join is written
    /// there is nothing to write it on.
    pub(crate) fn queue_clan_call(&mut self, call: ClanCall) {
        if self.stage == Stage::Joined {
            self.clan_calls.push(call);
        }
    }

    /// Writes the queued clan calls in order.
    pub(super) fn write_clan_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for call in std::mem::take(&mut self.clan_calls) {
            match call {
                ClanCall::Invite(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::Answered(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::Donated(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::Notice(p) => self.write_social_call(&p, zone)?,
                ClanCall::NoticeError(p) => self.write_social_call(&p, zone)?,
                ClanCall::RenameRefused(p) => self.write_social_call(&p, zone)?,
                ClanCall::Renamed(p) => self.write_social_call(&p, zone)?,
                ClanCall::Cape(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::Grade(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::BankList(p) => self.write_pawn_call(p.as_ref(), zone)?,
                ClanCall::BankMoved(p) => self.write_pawn_call(p.as_ref(), zone)?,
                ClanCall::BankResult(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::BankCoins(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::BankInUse(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::BankClosed(p) => self.write_pawn_call(&p, zone)?,
                ClanCall::BankChanged(p) => self.write_pawn_call(p.as_ref(), zone)?,
                ClanCall::Members(p) => self.write_social_call(p.as_ref(), zone)?,
                ClanCall::Bonuses(p) => self.write_pawn_call(p.as_ref(), zone)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::zone::udp_join::ClientRefs;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Rpc;

    fn bits(rpc: &impl Rpc) -> Bits {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ClientRefs).unwrap();
        Bits::from_writer(w)
    }

    fn read<R: Rpc>(rpc: &R) -> Option<ClanRequest> {
        decode_clan_rpc(R::INFO.class, R::INFO.name, &bits(rpc)).unwrap()
    }

    #[test]
    fn the_clan_rpcs_become_requests() {
        let invite = pawn::ServerInviteClanMemberParams { target_id: Some(7) };
        assert_eq!(read(&invite), Some(ClanRequest::Invite(7)));
        let older = ps::ServerStatePartyInviteClanParams { user_id: Some(8) };
        assert_eq!(read(&older), Some(ClanRequest::Invite(8)));
        let accept = pawn::ServerClanInviteAcceptedParams {
            clan_atan_player_id: Some(9),
        };
        assert_eq!(read(&accept), Some(ClanRequest::Accept(9)));
        let decline = pawn::ServerClanInviteRejectedParams {
            clan_atan_player_id: None,
        };
        assert_eq!(read(&decline), Some(ClanRequest::Decline(NOBODY)));
        let kick = pawn::ServerClanMemberRemovedParams {
            removed_player_id: Some(10),
        };
        // R20: a removal from the clan PvP roster, no clan kick.
        assert_eq!(read(&kick), Some(ClanRequest::PvpRosterRemove(10)));
        let notice = social::ServerUpdateClanNoticeParams {
            new_notice: Some(FString::new("hello")),
        };
        assert_eq!(read(&notice), Some(ClanRequest::Notice("hello".to_owned())));
        let members = social::ServerGetGuildMemberInfoParams {};
        assert_eq!(read(&members), Some(ClanRequest::Members));
        let rename = social::ServerClanNameChangeRequestParams {
            new_clan_name: Some(FString::new("Bears")),
        };
        assert_eq!(read(&rename), Some(ClanRequest::Rename("Bears".to_owned())));
        // The Clan Bank; the engine sends no zero.
        assert_eq!(
            read(&pawn::ServerClanBankaOpenParams {}),
            Some(ClanRequest::Bank(BankRequest::Open))
        );
        assert_eq!(
            read(&pawn::ServerClanBankaCloseParams {}),
            Some(ClanRequest::Bank(BankRequest::Close))
        );
        let deposit = pawn::ServerClanBankaIslemParams {
            type_value: Some(EBankaServer::InventoryToBanka),
            bank_slot_index: Some(159),
            target_slot: None,
            amount: Some(4),
        };
        let expected = BankRequest::Move {
            operation: EBankaServer::InventoryToBanka,
            bank_slot: 159,
            target_slot: 0,
            amount: 4,
        };
        assert_eq!(read(&deposit), Some(ClanRequest::Bank(expected)));
        let coins = pawn::ServerClanBankaGoldIslemParams {
            b_type: Some(2),
            amount: Some(2_100_000_000),
        };
        let expected = BankRequest::Coins {
            kind: 2,
            amount: 2_100_000_000,
        };
        assert_eq!(read(&coins), Some(ClanRequest::Bank(expected)));
        // A text where an id belongs, and an RPC of somebody else.
        let (class, name) = (
            pawn::ServerInviteClanMemberParams::CLASS,
            pawn::ServerInviteClanMemberParams::NAME,
        );
        assert!(decode_clan_rpc(class, name, &bits(&notice)).is_err());
        assert_eq!(
            decode_clan_rpc("NPC_C", name, &bits(&invite)).unwrap(),
            None
        );
    }
}
