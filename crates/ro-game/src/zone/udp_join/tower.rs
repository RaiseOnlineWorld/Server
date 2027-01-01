//! A guard tower's `InitNpcClinet` on a player's UDP session (Phase 11 BATCH21-M, RE 924a958e6): the client's
//! `isGuardTower()` reads the NPC's `+0xF14`, which only `InitNpcClinet` writes (its `NpcType`, the third parameter of
//! `InitNpcClinet(NPC, NpcName, NpcType, SellingGrup, NpcLevel, NpcTitle, BoxDropType)`). A spawned body's client never
//! asks for it (`ServerGetNpcClinet` names the placed NPCs), so the server writes it on the controller's channel right
//! after the body's open, as the official server's replies came after the NPCs' opens (`guessed`: when the official
//! server sends a tower's, and whether it sends it unasked, is not recorded). Every other actor gets none.

use ro_protocol::FString;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::ObjectRef;

use super::{SessionError, UdpSession, ZoneNet};
use crate::unit::UnitRef;

impl UdpSession {
    /// Writes the `InitNpcClinet` of the dynamic actor `unit` when it has one (a guard tower's body); nothing for any
    /// other actor, or without the controller's channel.
    pub(super) fn write_npc_init(
        &mut self,
        unit: UnitRef,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let Some(actor) = zone.dynamic.get(unit) else {
            return Ok(());
        };
        let Some(init) = &actor.init else {
            return Ok(());
        };
        let call = pc::InitNpcClinetParams {
            npc: Some(ObjectRef::new(actor.guid.0)),
            npc_name: Some(FString::new(&init.name)),
            npc_type: Some(init.npc_type),
            selling_grup: Some(init.selling_group),
            npc_level: Some(init.level),
            npc_title: Some(init.title),
            box_drop_type: Some(init.box_drop_type),
        };
        self.write_controller_call(&call, zone)
    }
}
