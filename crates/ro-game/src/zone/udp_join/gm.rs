//! The GM records of a player's UDP session (Phase 3 Task 32, [`crate::gm::GmClientCall`]): queued
//! by the instance in its apply phase, written in the replicate phase once the join is written:
//! `SpawnMonsterMessage`, `ClassChangeClinet` and `ChangePlayerClass` on the own pawn,
//! `Client_CommandNpcKill`, `Client_GMForceDamageEvent`, `Client_OutputInventoryDetails` and the records
//! of Phase 8 (user info, zone list, authority, the values of a target, the added attack) on the
//! controller's `SocialSystemComponent`, and the cheat moves (`ClientCheatFly`, `ClientCheatGhost`,
//! `ClientCheatWalk`) on the GM's own pawn, and the ban notices (`Client_CommandBan`, `Client_CommandUnBan`, K377
//! (2)) on every player's `SocialSystemComponent`, each reliable as its catalog record says.
//!
//! **The skill and trigger rows GMs edited** (`Client_UpdateSkill…`, `Client_UpdateMagicTrigger`; K240 (4))
//! wait here for every client, not for the GM only: the client replaces its own row with the one it is sent.
//! One goes out in a tick, and none while the channel is short of room, so that a long list never fills the
//! reliable buffer in front of the game's own records.

use super::{ActorKey, SessionError, Stage, UdpSession, ZoneNet};
use crate::gm::{CheatMove, GmClientCall};
use ro_content::overrides::window::WindowRow;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use std::sync::Arc;

impl UdpSession {
    /// Apply phase: queues a GM record, written in the next replicate phase. Before the join is
    /// written the pawn has no channel, so the record is dropped: the queue never grows on a
    /// session that does not join.
    pub(crate) fn queue_gm_call(&mut self, call: GmClientCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "GM record before the udp join dropped"
            );
            return;
        }
        self.gm_calls.push(call);
    }

    /// Writes the queued GM records in order.
    pub(super) fn write_gm_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        let calls = std::mem::take(&mut self.gm_calls);
        for call in calls {
            match call {
                GmClientCall::SpawnMonster(p) => self.write_pawn_call(&p, zone)?,
                GmClientCall::ClassChanged(own, class) => {
                    self.write_pawn_call(&own, zone)?;
                    self.write_pawn_call(&class, zone)?;
                }
                GmClientCall::NpcKilled(p) => self.write_social_call(&p, zone)?,
                GmClientCall::ForceDamage(p) => self.write_social_call(&p, zone)?,
                GmClientCall::AddAttackDamage(p) => self.write_social_call(&p, zone)?,
                GmClientCall::TargetAttack(p) => self.write_social_call(&p, zone)?,
                GmClientCall::TargetResistances(p) => self.write_social_call(&p, zone)?,
                GmClientCall::CheatMove(mode) => match mode {
                    CheatMove::Fly => self.write_pawn_call(&pawn::ClientCheatFlyParams {}, zone)?,
                    CheatMove::Ghost => {
                        self.write_pawn_call(&pawn::ClientCheatGhostParams {}, zone)?;
                    }
                    CheatMove::Walk => {
                        self.write_pawn_call(&pawn::ClientCheatWalkParams {}, zone)?
                    }
                },
                GmClientCall::InventoryDetails(p) => self.write_social_call(p.as_ref(), zone)?,
                GmClientCall::UserInfo(p) => self.write_social_call(&p, zone)?,
                GmClientCall::ZoneList(p) => self.write_social_call(p.as_ref(), zone)?,
                GmClientCall::ItemPage(p) => self.write_social_call(p.as_ref(), zone)?,
                GmClientCall::SetPage(p) => self.write_social_call(p.as_ref(), zone)?,
                GmClientCall::DropPage(p) => self.write_social_call(p.as_ref(), zone)?,
                // The teleport block is the instance's punishment look's (K365 (4)).
                GmClientCall::Jailed(p) => self.write_pawn_call(p.as_ref(), zone)?,
                // K377 (2): the ban notice of every player in the game.
                GmClientCall::Banned(p) => self.write_social_call(&p, zone)?,
                GmClientCall::Unbanned(p) => self.write_social_call(&p, zone)?,
                GmClientCall::AuthorityChanged(authority) => {
                    let own = social::ClientUpdatePlayerAuthorityParams {
                        new_authority: Some(authority),
                    };
                    let twin = social::ClientUpdatePlayerAuthorityBpParams {
                        new_authority: Some(u8::from(authority)),
                    };
                    self.write_social_call(&own, zone)?;
                    self.write_social_call(&twin, zone)?;
                }
            }
        }
        Ok(())
    }

    /// Apply phase: the client is to be told of `row`. Also before the join is written: it waits. A row that
    /// waits already is replaced, so the queue holds each row once.
    pub(crate) fn queue_client_row(&mut self, row: &Arc<WindowRow>) {
        self.client_rows
            .retain(|waiting| (waiting.table(), waiting.key()) != (row.table(), row.key()));
        self.client_rows.push_back(Arc::clone(row));
    }

    /// How many rows the client has not been told of yet.
    pub fn waiting_client_rows(&self) -> usize {
        self.client_rows.len()
    }

    /// Writes the oldest waiting row, if there is room for it.
    pub(super) fn write_client_row(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        // The component exists from the authorised entry on; before that a call to it is dropped.
        let is_there = self.actors.as_ref().is_some_and(|a| a.social.is_some());
        let has_room = self
            .channels
            .get(&ActorKey::Controller)
            .is_some_and(|c| self.conn.is_net_ready(c.channel));
        if !is_there || !has_room {
            return Ok(());
        }
        let Some(row) = self.client_rows.pop_front() else {
            return Ok(());
        };
        macro_rules! send {
            ($params:ident, $member:ident, $row:expr) => {
                self.write_social_call(
                    &social::$params {
                        $member: Some($row.as_ref().clone()),
                    },
                    zone,
                )
            };
        }
        match row.as_ref() {
            WindowRow::Magic(r) => send!(ClientUpdateSkillMainParams, p_skill_info, r),
            WindowRow::Trigger(r) => send!(ClientUpdateMagicTriggerParams, p_magic_trigger, r),
            WindowRow::Type1(r) => send!(ClientUpdateSkillType1Params, p_type1_info, r),
            WindowRow::Type2(r) => send!(ClientUpdateSkillType2Params, p_type2_info, r),
            WindowRow::Type3(r) => send!(ClientUpdateSkillType3Params, p_type3_info, r),
            WindowRow::Type4(r) => send!(ClientUpdateSkillType4Params, p_type4_info, r),
            WindowRow::Type5(r) => send!(ClientUpdateSkillType5Params, p_type5_info, r),
            WindowRow::Type6(r) => send!(ClientUpdateSkillType6Params, p_type6_info, r),
            WindowRow::Type7(r) => send!(ClientUpdateSkillType7Params, p_type7_info, r),
            WindowRow::Type8(r) => send!(ClientUpdateSkillType8Params, p_type8_info, r),
            WindowRow::Type9(r) => send!(ClientUpdateSkillType9Params, p_type9_info, r),
            WindowRow::Type18(r) => send!(ClientUpdateSkillType18Params, p_type18_info, r),
            // A player's client has no message for these.
            WindowRow::Item(_) | WindowRow::Set(_) | WindowRow::SetExtra(_) => Ok(()),
        }
    }
}
