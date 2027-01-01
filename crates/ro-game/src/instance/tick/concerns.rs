//! Whose work the apply of one effect is (G-P8-30, Phase 8 Task 11 section 7): the apply loop marks
//! it with [`crate::instance::Handling`], so a panic while the effect is applied names its character
//! (the supervisor's line, World's hold-back count, `suspect.rs`).
//!
//! The rule, for every variant:
//! - an effect about one player names it (its `player`, its `unit` when that is a player, the
//!   `character` it carries);
//! - an effect between two units names the one that acts (`from`, `attacker`, `caster`, `by`,
//!   `killer`, `owner`), when that one is a player;
//! - an effect the instance made from an input names the input's character (the join, the datagram,
//!   a GM's order);
//! - a view between two players (an appear, a disappear), a trade of two, the monsters and the shared
//!   passes name nobody, so nobody is held back for them.
//!
//! The match has no wildcard: a new variant has to choose.

use crate::effect::Effect;
use crate::instance::{InputIndex, Instance};
use crate::unit::{PlayerId, UnitRef};
use ro_util::CharacterId;

/// Whose work the apply of one effect is, as the effect names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Concerned {
    /// No one character's.
    Nobody,
    /// A player of the instance.
    Player(PlayerId),
    /// A unit; a character's only when it is a player.
    Unit(UnitRef),
    /// A character by id (a leave, an item transaction's answer).
    Character(CharacterId),
    /// The character of an input of this tick (a join, a datagram, an order).
    Input(InputIndex),
}

impl Concerned {
    /// The player of an effect that may name none.
    fn player(player: Option<PlayerId>) -> Self {
        player.map_or(Self::Nobody, Self::Player)
    }
}

/// Whose work the apply of `effect` is (module documentation).
pub(super) fn concerned(effect: &Effect) -> Concerned {
    match effect {
        Effect::Titles(update) => Concerned::Character(update.character),
        Effect::Violation(violation) => violation
            .context
            .character
            .map_or(Concerned::Nobody, Concerned::Character),
        Effect::ChannelList(_)
        | Effect::Bonuses(_)
        | Effect::Party(_)
        | Effect::Event(_)
        | Effect::GmNotice(_)
        | Effect::BanNotice(_)
        | Effect::CastLanding(_)
        | Effect::LeaveAll { .. }
        | Effect::Appear { .. }
        | Effect::Disappear { .. }
        | Effect::OutsideSince { .. }
        | Effect::DeferAppears { .. }
        | Effect::SpawnNpc { .. }
        | Effect::RespawnNpc { .. }
        | Effect::NpcCorpseEnd { .. }
        | Effect::DespawnNpc { .. }
        | Effect::NpcMove { .. }
        | Effect::NpcSetState { .. }
        | Effect::NpcAssist { .. }
        | Effect::NpcCast { .. }
        | Effect::NpcTurnCast { .. }
        | Effect::NpcSkillShown { .. }
        | Effect::NpcThrow { .. }
        | Effect::NpcAttack { .. }
        | Effect::NpcAnimation { .. }
        | Effect::PetStep { .. }
        | Effect::EndTrade { .. }
        | Effect::TradeDone { .. }
        | Effect::LootBoxExpired { .. }
        | Effect::DropLimitCounts { .. }
        | Effect::PlaceNpc { .. }
        | Effect::SkillActorPulse { .. }
        | Effect::RemoveSkillActor { .. } => Concerned::Nobody,
        Effect::Clan { player, .. }
        | Effect::Quest { player, .. }
        | Effect::RuneRequest { player, .. }
        | Effect::RequestChannelChange { player, .. }
        | Effect::TransferUnanswered { player }
        | Effect::PunishedNotice { player, .. }
        | Effect::SetShortcuts { player, .. }
        | Effect::StartSpawnProtection { player, .. }
        | Effect::EndSpawnProtection { player }
        | Effect::GearExpired { player }
        | Effect::BindingEnded { player }
        | Effect::RunesEnded { player }
        | Effect::EquipmentChanged { player, .. }
        | Effect::RefuseActorRequest { player, .. }
        | Effect::ViewReady { viewer: player }
        | Effect::SpeedLimitOverride { player, .. }
        | Effect::ItemTxn { player, .. }
        | Effect::WearItems { player, .. }
        | Effect::RepairWorn { player, .. }
        | Effect::InventoryChanged { player, .. }
        | Effect::ItemTxnRefused { player, .. }
        | Effect::BasicSwing {
            attacker: player, ..
        }
        | Effect::EchoStateFlag { player, .. }
        | Effect::EchoSkillLockRemoval { player, .. }
        | Effect::GainExp { player, .. }
        | Effect::LoseExp { player, .. }
        | Effect::LowHpTriggers { player, .. }
        | Effect::ItemTxnNoticed { player, .. }
        | Effect::SendItemRpc { player, .. }
        | Effect::BagUse { player, .. }
        | Effect::Revive { player, .. }
        | Effect::MarkTarget { caster: player, .. }
        | Effect::SendOwnMana { player }
        | Effect::Progression { player, .. }
        | Effect::PremiumEnded { player }
        | Effect::SetMount { player, .. }
        | Effect::AnimalsEnded { player }
        | Effect::SetPet { player, .. }
        | Effect::SwitchPremium { player, .. }
        | Effect::HelperRan { player }
        | Effect::Recalled { player }
        | Effect::SetAutoLoot { player, .. }
        | Effect::ChangeWalkStyle { player, .. }
        | Effect::BuffsRestored { player }
        | Effect::RestoreBuff { player, .. }
        | Effect::SetPosture { player, .. }
        | Effect::PlacePlayer { player, .. } => Concerned::Player(*player),
        Effect::KillCredit { owner, .. } => Concerned::player(*owner),
        Effect::MoveTo { unit, .. }
        | Effect::ClientMove { unit, .. }
        | Effect::Turn { unit, .. }
        | Effect::MovementState { unit, .. }
        | Effect::SpeedAnchor { unit, .. }
        | Effect::RecordMove { unit, .. }
        | Effect::UnjudgedMove { unit, .. }
        | Effect::OffNavMesh { unit, .. }
        | Effect::Placing { unit, .. }
        | Effect::Teleported { unit, .. }
        | Effect::TownReturn { unit, .. }
        | Effect::SetSpeedModifiers { unit, .. }
        | Effect::SpeedChanged { unit }
        | Effect::GateTeleport { unit, .. }
        | Effect::StartTransfer { unit, .. }
        | Effect::CorrectPosition { unit, .. }
        | Effect::RejectMove { unit, .. }
        | Effect::MovementBroadcast { unit, .. }
        | Effect::SendTcp { unit, .. }
        | Effect::Regenerate { unit, .. }
        | Effect::OpenCast { unit, .. }
        | Effect::CloseCast { unit, .. }
        | Effect::StartCooldown { unit, .. }
        | Effect::ArrowsReleased { unit, .. }
        | Effect::ReplayStreams { unit, .. }
        | Effect::RemoveBuff { unit, .. }
        | Effect::EndFreeze { unit }
        | Effect::Stealth { unit, .. }
        | Effect::EndStealth { unit, .. }
        | Effect::Detect { unit, .. }
        | Effect::EndDetection { unit }
        | Effect::ManaChange { to: unit, .. }
        | Effect::ApplyDot { to: unit, .. }
        | Effect::ApplyBuff { to: unit, .. }
        | Effect::SkillLanded { from: unit, .. }
        | Effect::Damage { from: unit, .. }
        | Effect::Heal { from: unit, .. }
        | Effect::Cure { from: unit, .. }
        | Effect::CastItemMagic { caster: unit, .. }
        | Effect::AnnounceCast { caster: unit, .. }
        | Effect::CastResult { caster: unit, .. }
        | Effect::AnnounceArrow { caster: unit, .. }
        | Effect::Sacrifice { caster: unit, .. }
        | Effect::SkillHit { attacker: unit, .. }
        | Effect::OverTimeTick { owner: unit, .. }
        | Effect::SkillRevive { by: unit, .. }
        | Effect::OfferRevive { by: unit, .. }
        | Effect::Taunt { by: unit, .. }
        | Effect::PlaceSkillActor { owner: unit, .. } => Concerned::Unit(*unit),
        // A death without a killer is the dead unit's own.
        Effect::Kill { unit, killer } => match killer {
            Some(killer) => Concerned::Unit(*killer),
            None => Concerned::Unit(*unit),
        },
        Effect::Leave { character, .. }
        | Effect::ClanNationChanged { character, .. }
        | Effect::KickNotice { character, .. }
        | Effect::DetachUdp { character, .. }
        | Effect::ItemTxnDone { character, .. } => Concerned::Character(*character),
        Effect::TransferAnswered { input }
        | Effect::Admit { input, .. }
        | Effect::AttachUdp { input }
        | Effect::UdpDatagram { input, .. }
        | Effect::DevReply { input }
        | Effect::GmReply { input, .. }
        | Effect::GmReplyOnTransfer { input, .. }
        | Effect::GmReplyOnStart { input, .. }
        | Effect::ObserversReply { input }
        | Effect::ShopPurchase { input }
        | Effect::ItemRecoveryClaim { input }
        | Effect::GmOrder { input, .. } => Concerned::Input(*input),
        // A GM's placement names the GM's order; one World ordered names nobody.
        Effect::GmPlace { input, .. } => input.map_or(Concerned::Nobody, Concerned::Input),
    }
}

impl Instance {
    /// The character whose work the apply of `effect` is, if it is one's ([`concerned`]).
    pub(super) fn concerned_character(&self, effect: &Effect) -> Option<CharacterId> {
        let player = |id: PlayerId| self.players.get(id).map(|p| p.character());
        match concerned(effect) {
            Concerned::Nobody => None,
            Concerned::Player(id) | Concerned::Unit(UnitRef::Player(id)) => player(id),
            Concerned::Unit(_) => None,
            Concerned::Character(character) => Some(character),
            Concerned::Input(input) => self
                .inputs
                .get(input.get())
                .and_then(Option::as_ref)
                .and_then(crate::instance::InstanceInput::character),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::LeaveReason;
    use crate::item::{ItemTxnFailure, TxnId};
    use crate::npc::NpcKey;
    use crate::world::AdmissionId;
    use slotmap::KeyData;

    fn player(n: u64) -> PlayerId {
        PlayerId::from(KeyData::from_ffi(n))
    }

    fn npc() -> UnitRef {
        UnitRef::Npc(NpcKey::from(KeyData::from_ffi(7)))
    }

    #[test]
    fn an_effect_about_one_player_names_it() {
        let ali = player(1);
        let set = Effect::SetShortcuts {
            player: ali,
            shortcuts: Vec::new(),
        };
        assert_eq!(concerned(&set), Concerned::Player(ali));
        assert_eq!(
            concerned(&Effect::SpeedChanged {
                unit: UnitRef::Player(ali)
            }),
            Concerned::Unit(UnitRef::Player(ali))
        );
        assert_eq!(
            concerned(&Effect::ViewReady { viewer: ali }),
            Concerned::Player(ali)
        );
    }

    #[test]
    fn an_effect_between_two_units_names_the_one_that_acts() {
        let (ali, kaan) = (player(1), player(2));
        let hit = Effect::Kill {
            unit: UnitRef::Player(kaan),
            killer: Some(UnitRef::Player(ali)),
        };
        assert_eq!(concerned(&hit), Concerned::Unit(UnitRef::Player(ali)));
        let by_monster = Effect::Kill {
            unit: UnitRef::Player(kaan),
            killer: Some(npc()),
        };
        assert_eq!(concerned(&by_monster), Concerned::Unit(npc()));
        let alone = Effect::Kill {
            unit: UnitRef::Player(kaan),
            killer: None,
        };
        assert_eq!(concerned(&alone), Concerned::Unit(UnitRef::Player(kaan)));
    }

    #[test]
    fn a_view_a_trade_and_the_shared_passes_name_nobody() {
        let (ali, kaan) = (player(1), player(2));
        let appear = Effect::Appear {
            viewer: ali,
            subject: UnitRef::Player(kaan),
        };
        assert_eq!(concerned(&appear), Concerned::Nobody);
        assert_eq!(concerned(&Effect::EndTrade { trade: 1 }), Concerned::Nobody);
        assert_eq!(
            concerned(&Effect::LeaveAll {
                reason: LeaveReason::InstanceShutdown
            }),
            Concerned::Nobody
        );
        assert_eq!(
            concerned(&Effect::DespawnNpc {
                npc: NpcKey::from(KeyData::from_ffi(7))
            }),
            Concerned::Nobody
        );
    }

    #[test]
    fn a_leave_an_answer_and_an_input_name_their_character() {
        let ali = CharacterId(11);
        let leave = Effect::Leave {
            character: ali,
            admission: AdmissionId::new(1),
            reason: LeaveReason::Logout,
        };
        assert_eq!(concerned(&leave), Concerned::Character(ali));
        let answer = Effect::ItemTxnDone {
            character: ali,
            txn: TxnId(5),
            result: Err(ItemTxnFailure::Conflict),
        };
        assert_eq!(concerned(&answer), Concerned::Character(ali));
        let input = InputIndex::new(3);
        assert_eq!(
            concerned(&Effect::DevReply { input }),
            Concerned::Input(input)
        );
        assert_eq!(
            concerned(&Effect::GmPlace {
                input: None,
                player: player(1),
                position: glam::Vec3::ZERO,
                at: std::time::Instant::now(),
            }),
            Concerned::Nobody,
            "a placement World ordered"
        );
    }
}
