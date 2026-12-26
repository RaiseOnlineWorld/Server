//! A look at another player's equipment, `/playerinfo <name>` (new in client 17.0.0; Phase 8 Task 35): the
//! requests in the instance, apply phase. The setting that forbids it: [`crate::options`]; what is shown:
//! `player::equipment_info`.
//!
//! **Known:** the requests and the answers with their fields, and the reasons of a refusal (the client's types);
//! only on the same map, one scroll for a look, and a player may refuse it (patch notes of 2026-12-17). The
//! scroll is "Watcher" of client 17.0.0 ([`EQUIPMENT_VIEW_COUPON`]); it is not used up when nothing is shown
//! (K258 (3)).
//!
//! **Guessed:** how far a look reaches, how long the client waits between two, and which reason tells what
//! (`docs/phase-8/guessed-values.md`).
//!
//! Whoever is in stealth or in the GM mode is told as a name that is not there, so nobody is found with it.
//! The player looked at hears nothing.
//!
//! **Reach (Q23, P8-PINFO-1; decided K373 (3), own channel only; still guessed, the official reach is not
//! known):** a look finds only the players of the asker's own instance, so a player of another map, or of
//! another channel of the same map, is a name nobody has.
//!
//! **The scroll's transaction** is a write-behind Consume like a potion's: carried out in memory when the
//! queue takes it, and the record is sent then. A transaction the instance refuses at its start shows nothing
//! and takes nothing; one the database refuses later disconnects the player like every refused write-behind
//! change (`instance::items`), after the record was shown.

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use ro_protocol::enums::EPlayerEquipmentInfoReason as Reason;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::ItemId;

use super::{Instance, InstancePlayer};
use crate::item::service::may_act;
use crate::item::{TxnNotice, cast_item};
use crate::options::{LookTarget, OptionCall};
use crate::unit::{PlayerId, UnitRef};

/// The item one look uses up: "Watcher", sold by the web shop as product 548 (ten pieces). Client build
/// 2026-12-17 (17.0.0), table `dump_ram_ITEMEXT_22`, row `Num` 508220001: strName "Watcher", strDesc "Inspects
/// the items of a player.", `Kind` 100, `Slot` 17, `Countable` 1 (G-P8-71). Build 2026-12-04 has no such item:
/// on its content nobody holds one, and every look ends with "a scroll is needed".
pub const EQUIPMENT_VIEW_COUPON: ItemId = ItemId(508_220_001);

/// The pieces one look uses up.
const COUPONS_PER_LOOK: u32 = 1;

/// The least time between two looks of one player, whatever came of the first: without it the command would
/// tell quickly who is on the map. Guessed.
const LOOK_GAP: Duration = Duration::from_secs(1);

/// Whether `placed` can be found by a look: not leaving, not invisible as the clients are told it (a stealth,
/// or the display's own invisibility, [`crate::player::Player::invisibility_type`]) and not a GM in the GM mode.
/// Whoever cannot be found is answered like a name nobody has (guessed).
fn can_be_found(placed: &InstancePlayer) -> bool {
    !placed.is_leaving() && placed.player.invisibility_type() == 0 && !placed.player.in_gm_mode()
}

impl Instance {
    /// `Server_StatusChangePlayerEquipmentEnabled`: the setting is kept and, as officially, answered with its
    /// value every time.
    pub(super) fn show_equipment_info(&mut self, id: PlayerId, is_shown: bool) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.equipment_info.set_hidden(!is_shown);
        let answer = pc::ClientStatusChangePlayerEquipmentEnabledParams { b_val: is_shown };
        if let Some(session) = self.udp_session_mut(id) {
            session.queue_option_call(OptionCall::ShowEquipmentInfo(answer));
        }
    }

    /// `Server_GetPlayerEquipmentInformation` and its form by name: the record, or why there is none.
    pub(super) fn on_look_at(&mut self, id: PlayerId, target: &LookTarget) {
        let call = match self.look_at_equipment(id, target) {
            Ok(shown) => OptionCall::EquipmentInfo(shown),
            Err(reason) => {
                tracing::debug!(player = ?id, ?reason, "a look at a player's equipment refused");
                OptionCall::EquipmentInfoRefused(
                    pc::ClientGetPlayerEquipmentInformationErrorParams {
                        reason: Some(reason),
                    },
                )
            }
        };
        if let Some(session) = self.udp_session_mut(id) {
            session.queue_option_call(call);
        }
    }

    /// The look of player `id`: every check, then the record is built, then the scroll is used up. So a scroll is
    /// never taken for nothing, and nothing is shown without one.
    ///
    /// Public for the tests: client build 2026-12-04 has no number for the requests, so no client of it can send
    /// one.
    ///
    /// # Errors
    /// The reason the client is told; nothing was taken.
    #[doc(hidden)]
    pub fn look_at_equipment(
        &mut self,
        id: PlayerId,
        target: &LookTarget,
    ) -> Result<Box<pc::ClientGetPlayerEquipmentInformationParams>, Reason> {
        let now = self.tick_at;
        let asker = self.players.get_mut(id).ok_or(Reason::AuthorityError)?;
        let is_too_soon = asker
            .last_equipment_look_at
            .is_some_and(|at| now.saturating_duration_since(at) < LOOK_GAP);
        if is_too_soon {
            return Err(Reason::Cooldown);
        }
        asker.last_equipment_look_at = Some(now);
        if !may_act(asker, now) {
            return Err(Reason::AuthorityError);
        }
        let other = self.look_target(target).ok_or(Reason::InvalidPlayer)?;
        if other == id {
            return Err(Reason::SelfTarget);
        }
        let shown = self
            .players
            .get(other)
            .filter(|placed| can_be_found(placed))
            .ok_or(Reason::InvalidPlayer)?;
        // A client holds the pawns of the players it sees. A typed name reaches over the whole map.
        let is_picked = matches!(target, LookTarget::Pawn(_));
        if is_picked && !self.observers_of(UnitRef::Player(other)).contains(&id) {
            return Err(Reason::DistanceError);
        }
        if shown.player.equipment_info.is_hidden() {
            return Err(Reason::DisabledEquipmentRequests);
        }
        let looked_at = shown.player.character;
        let record = shown.player.equipment_info().map_err(|error| {
            tracing::error!(character_id = looked_at.0, %error, "equipment record not written");
            Reason::InvalidPlayer
        })?;
        let looker = self.use_up_coupon(id)?;
        tracing::debug!(
            character_id = looker.0,
            looked_at = looked_at.0,
            "a player looked at another one's equipment"
        );
        Ok(Box::new(record))
    }

    fn look_target(&self, target: &LookTarget) -> Option<PlayerId> {
        match target {
            LookTarget::Pawn(pawn) => self.player_of_pawn(pawn.as_ref()?),
            LookTarget::Name(name) => {
                let name = name.as_deref()?;
                self.players
                    .iter()
                    .find(|(_, placed)| placed.player.name.eq_ignore_ascii_case(name))
                    .map(|(other, _)| other)
            }
        }
    }

    /// One scroll of player `id` is used up, like a potion: in memory at once, written behind.
    fn use_up_coupon(&mut self, id: PlayerId) -> Result<ro_util::CharacterId, Reason> {
        let missing = Reason::NeedEquipmentViewCoupon;
        let content = Arc::clone(&self.session.content);
        let at = Timestamp::from_millisecond(self.clock.unix_millis()).map_err(|_| missing)?;
        let player = &self.players.get(id).ok_or(missing)?.player;
        let character = player.character;
        let txn = cast_item(
            player,
            EQUIPMENT_VIEW_COUPON,
            COUPONS_PER_LOOK,
            None,
            &content.items,
            at,
        )
        .map_err(|_| missing)?;
        if self.start_noticed_txn(id, txn, TxnNotice::Rob) {
            Ok(character)
        } else {
            Err(missing)
        }
    }
}
