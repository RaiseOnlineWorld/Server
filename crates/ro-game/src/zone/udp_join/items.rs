//! The inventory requests and replies of a player's UDP session (Phase 3 Task 19): the parameters
//! of the client's inventory RPCs, and the inventory RPCs the server calls on the player's pawn
//! ([`ItemCall`]), queued in apply and written in the replicate phase once the join is written.

use super::{
    ActorKey, ContentObject, Flow, InboundRpc, ItemCall, ItemRpc, ItemRpcName, Outcome, PAWN_CLASS,
    Received, RpcObject, SessionError, Severity, Stage, UdpSession, ViolationKind, ZoneNet, params,
    params_into, pawn, pc, rpc_block, rpc_out, social, udp, violation,
};
use crate::character_service::CharacterRequest;
use crate::character_service::records::ServiceCall;
use crate::craft::wire::CraftCall;
use crate::daily::sign_in::SignInCall;
use crate::item::service::ServiceRpc;
use crate::item::service::protect::ProtectRequest;
use ro_net_ue::Bits;
use ro_net_ue::NetGuid;
use ro_protocol::DecodeError;
use ro_protocol::rep::Rpc;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::ObjectRef;

/// A character service request (Phase 4 Task 34).
fn service(request: CharacterRequest) -> ItemRpc {
    ItemRpc::Service(ServiceRpc::Character(request))
}

/// The parameters of an inventory request (Phase 3 Task 19); an absent integer parameter is 0
/// (the engine does not send a zero parameter).
pub(super) fn decode_item_rpc(which: ItemRpcName, payload: &Bits) -> Result<ItemRpc, DecodeError> {
    Ok(match which {
        ItemRpcName::Destroy => ItemRpc::Destroy {
            slot: params::<pawn::DestroyInventoryStackParams>(payload)?
                .slot
                .unwrap_or(0),
        },
        ItemRpcName::Sort => {
            params::<pawn::InventorySortServerParams>(payload)?;
            ItemRpc::Sort
        }
        ItemRpcName::Refresh => {
            params::<pawn::InventoryYenileServerParams>(payload)?;
            ItemRpc::Refresh
        }
        ItemRpcName::DeleteLog => ItemRpc::DeleteLog(Box::new(params::<
            pawn::AddDeleteItemLogCppParams,
        >(payload)?)),
        ItemRpcName::Bag => ItemRpc::Bag(params::<pawn::ServerBagProcessParams>(payload)?),
        ItemRpcName::WebShop => ItemRpc::WebShop(params::<pc::ServerSendWebShopParams>(payload)?),
        ItemRpcName::Bank => ItemRpc::Bank(params::<pawn::ServerBankaIslemParams>(payload)?),
        ItemRpcName::BankGold => {
            ItemRpc::BankGold(params::<pawn::BankaGoldIslemServerParams>(payload)?)
        }
        ItemRpcName::Protect => {
            // Its password is wiped, refused or not.
            let request: ProtectRequest =
                params_into::<pc::ServerProtectItemParams, _>(payload, ProtectRequest::of)?;
            ItemRpc::Service(ServiceRpc::Protect(request))
        }
        ItemRpcName::Recover => ItemRpc::Service(ServiceRpc::Recover(params::<
            pc::ServerRecoverItemParams,
        >(payload)?)),
        ItemRpcName::CrossExchange => {
            ItemRpc::Service(ServiceRpc::CrossExchange(params::<
                social::ServerCrossExchangeParams,
            >(payload)?))
        }
        ItemRpcName::Combine => ItemRpc::Service(ServiceRpc::Combine(params::<
            pawn::ServerChangeItemV2Params,
        >(payload)?)),
        ItemRpcName::CostumeRune => ItemRpc::Service(ServiceRpc::CostumeRune(params::<
            pc::ServerKostumRuneItemParams,
        >(payload)?)),
        ItemRpcName::ShowItem => ItemRpc::ShowItem(Box::new(params::<
            social::ServerUserItemShowWithRegionParams,
        >(payload)?)),
        ItemRpcName::ReportChat => {
            ItemRpc::ReportChat(Box::new(params::<social::ReportPmChatParams>(payload)?))
        }
        ItemRpcName::JoinChannel => {
            let p = params::<social::ServerJoinChannelIdParams>(payload)?;
            ItemRpc::JoinChannel {
                // An absent type is the first one.
                kind: p.channel_type.map_or(0, u8::from),
                channel: p.channel_id.unwrap_or(0),
            }
        }
        ItemRpcName::AwakeWindow => {
            params::<pc::ServerCanAwakeLevelChangeParams>(payload)?;
            ItemRpc::Service(ServiceRpc::AwakeWindow)
        }
        ItemRpcName::AwakeUpgrade => {
            params::<pc::ServerUpgradeAwakeLevelParams>(payload)?;
            ItemRpc::Service(ServiceRpc::AwakeUpgrade)
        }
        ItemRpcName::OpenSkill => ItemRpc::Service(ServiceRpc::OpenSkill(params::<
            pc::NativeServerPlayerSkillQuestParams,
        >(payload)?)),
        ItemRpcName::NameChange => {
            let p = params::<social::ServerCharacterNameChangeRequestParams>(payload)?;
            service(CharacterRequest::Name(
                p.new_character_name.unwrap_or_default().to_text().ok(),
            ))
        }
        ItemRpcName::NationChange => {
            let p = params::<social::ServerCharacterNationChangeRequestParams>(payload)?;
            service(CharacterRequest::Nation(p))
        }
        ItemRpcName::RaceChange => {
            let p = params::<social::ServerCharacterRaceChangeRequestParams>(payload)?;
            service(CharacterRequest::Race(p))
        }
        ItemRpcName::JobButton => {
            let p = params::<social::JobChangeRequestParams>(payload)?;
            service(CharacterRequest::JobIndex(p.i_job_index.unwrap_or(0)))
        }
        ItemRpcName::JobChange => {
            let p = params::<social::ServerCharacterJobChangeRequestParams>(payload)?;
            service(CharacterRequest::JobClass(p))
        }
        ItemRpcName::SkillTransfer => {
            params::<social::ServerCharacterSkillTransferRequestParams>(payload)?;
            service(CharacterRequest::SkillTransfer)
        }
        ItemRpcName::BattlePoints => {
            let p = params::<social::ServerBuyBattlePointsParams>(payload)?;
            service(CharacterRequest::BuyBattlePoints {
                package: p.bp_index.unwrap_or(0),
                target: p.p_target,
            })
        }
        ItemRpcName::PremiumReload => {
            let p = params::<social::ServerReloadPremiumFromDbParams>(payload)?;
            service(CharacterRequest::ReloadPremium(p.p_user))
        }
        ItemRpcName::PremiumCoupon => {
            let p = params::<pc::ServerExchangePremiumCouponParams>(payload)?;
            service(CharacterRequest::Coupon(p))
        }
        ItemRpcName::CraftingStart => {
            params::<social::ServerCraftingStartParams>(payload)?;
            ItemRpc::Service(ServiceRpc::CraftingStart)
        }
        ItemRpcName::CraftingCancel => {
            params::<social::ServerCraftingCancelParams>(payload)?;
            ItemRpc::Service(ServiceRpc::CraftingCancel)
        }
        ItemRpcName::CraftExchange => {
            ItemRpc::Service(ServiceRpc::CraftExchange(params::<
                social::ServerRunCraftingExchangeParams,
            >(payload)?))
        }
        ItemRpcName::CraftExperience => {
            ItemRpc::Service(ServiceRpc::CraftExperience(params::<
                social::ServerCraftingXpManupulationParams,
            >(payload)?))
        }
        ItemRpcName::Dismantle => ItemRpc::Service(ServiceRpc::Dismantle(params::<
            social::ServerRunDismantleParams,
        >(payload)?)),
        ItemRpcName::FishSlot => ItemRpc::Service(ServiceRpc::FishSlot(params::<
            social::ServerPossesFishSlotParams,
        >(payload)?)),
        ItemRpcName::GatherObject => ItemRpc::Service(ServiceRpc::GatherObject(params::<
            social::ServerPossesObjectParams,
        >(payload)?)),
        ItemRpcName::ClearMyInventory => {
            params::<social::ServerClearMyInventoryRequestParams>(payload)?;
            ItemRpc::ClearMyInventory
        }
        ItemRpcName::EquipRepair => {
            let p = params::<pawn::EquipItemRepairParams>(payload)?;
            ItemRpc::EquipRepair {
                slot: p.equip_slot_index,
                npc: p.npc.unwrap_or_else(|| ObjectRef::new(NetGuid::NULL.0)),
            }
        }
        ItemRpcName::AnimalExchange => {
            let p = params::<pc::ServerPlayerAnimalExchangeParams>(payload)?;
            ItemRpc::AnimalExchange {
                slot: p.itemslot.unwrap_or(0),
                item: p.item_num.unwrap_or(0),
            }
        }
        ItemRpcName::InventoryRepair => {
            let p = params::<pawn::InventoryRepairParams>(payload)?;
            ItemRpc::InventoryRepair {
                slot: p.slot_index.unwrap_or(0),
                npc: p.npc.unwrap_or_else(|| ObjectRef::new(NetGuid::NULL.0)),
            }
        }
    })
}

impl UdpSession {
    /// An inventory call on a sub-object (`Server_ClearMyInventoryRequest` on the controller's
    /// `SocialSystemComponent`): served once the join is written; malformed parameters are a
    /// client violation (R-PROTO-7).
    pub(super) fn on_item_sub_call(
        &self,
        which: ItemRpcName,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        params: &Bits,
        received: &mut Received,
    ) {
        let outcome = match decode_item_rpc(which, params) {
            Ok(request) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Item(request));
                Outcome::Handled
            }
            Ok(_) => {
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "client call before the join",
                ));
                Outcome::Refused
            }
            Err(error) => {
                tracing::debug!(rpc = name, %error, "inventory call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "inventory call parameters",
                ));
                Outcome::Refused
            }
        };
        self.wire.rpc(
            Flow::In,
            class.name,
            name,
            Some(index),
            RpcObject::SubObject,
            outcome,
            params.as_bytes(),
            params.len(),
        );
    }

    /// Apply phase (Phase 3 Task 19): queues an inventory RPC on the player's pawn, written in the
    /// next replicate phase. Before the join is written the pawn has no channel, so the call is
    /// dropped (as for a player without a session): the queue never grows on a session that does
    /// not join.
    pub(crate) fn queue_item_call(&mut self, call: ItemCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "inventory rpc before the udp join dropped"
            );
            return;
        }
        let picked_up = matches!(call, ItemCall::LootTaken(_));
        self.item_calls.push(call);
        if picked_up {
            self.note_localized_message();
        }
    }

    /// Writes one inventory RPC: on the pawn, reliable as its catalog record says; the inventory
    /// clear on the controller's `SocialSystemComponent` (Phase 3 Task 19).
    pub(super) fn write_item_call(
        &mut self,
        call: ItemCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            ItemCall::UpdateInventory(p) => self.write_pawn_call(&p, zone),
            ItemCall::DestroyResult(p) => self.write_pawn_call(&p, zone),
            ItemCall::SortResult(p) => self.write_pawn_call(&p, zone),
            ItemCall::InventoryFull(p) => self.write_pawn_call(&p, zone),
            ItemCall::UseItemError(p) => self.write_pawn_call(&p, zone),
            ItemCall::GiveItem(p) => self.write_pawn_call(&p, zone),
            ItemCall::RobItem(p) => self.write_pawn_call(&p, zone),
            ItemCall::ChangeGold(p) => self.write_pawn_call(&p, zone),
            ItemCall::ReceiveLoot(p) => self.write_pawn_call(&p, zone),
            ItemCall::LootError(p) => self.write_pawn_call(&p, zone),
            ItemCall::PartyLoot(p) => self.write_pawn_call(&p, zone),
            ItemCall::BuyingError(p) => self.write_pawn_call(&p, zone),
            ItemCall::SellingError(p) => self.write_pawn_call(&p, zone),
            ItemCall::NpcDistanceError => {
                self.write_pawn_call(&pawn::NpcMesafeErrorParams {}, zone)
            }
            ItemCall::GateCostError(p) => self.write_pawn_call(&p, zone),
            ItemCall::FreeShop(p) => self.write_social_call(&p, zone),
            ItemCall::OpenLoot(p) => self.write_pawn_call(p.as_ref(), zone),
            ItemCall::LootTaken(p) => self.write_pawn_call(&p, zone),
            ItemCall::BagProcess(p) => self.write_pawn_call(p.as_ref(), zone),
            ItemCall::Upgrade(call) => self.write_upgrade_call(*call, zone),
            ItemCall::BankMoved(p) => self.write_pawn_call(p.as_ref(), zone),
            ItemCall::GlobalMessage(p) => self.write_pawn_call(p.as_ref(), zone),
            ItemCall::BankMoveRecord(crate::item::bank::BankMoveRecord::BankToBank(p)) => {
                self.write_pawn_call(p.as_ref(), zone)
            }
            ItemCall::BankMoveRecord(crate::item::bank::BankMoveRecord::BankAndBag(p)) => {
                self.write_pawn_call(p.as_ref(), zone)
            }
            ItemCall::BankGold(p) => self.write_pawn_call(&p, zone),
            ItemCall::Protection(p) => self.write_controller_call(&p, zone),
            ItemCall::AwakeWindow(p) => self.write_controller_call(&p, zone),
            ItemCall::OpenedSkills(p) => self.write_pawn_call(&p, zone),
            ItemCall::Quest(call) => self.write_quest_call(*call, zone),
            ItemCall::CostumeRuneEnd => {
                self.write_controller_call(&pc::ClinetKostumRuneItemParams {}, zone)
            }
            ItemCall::ActionPoints(p) => self.write_pawn_call(&p, zone),
            ItemCall::Dungeon(call) => self.write_dungeon_call(*call, zone),
            ItemCall::PointReset(p) => self.write_pawn_call(&p, zone),
            ItemCall::TeleportBlock(p) => self.write_pawn_call(&p, zone),
            ItemCall::CrossExchange(p) => self.write_social_call(&p, zone),
            ItemCall::SignIn(call) => match *call {
                SignInCall::Details(p) => self.write_social_call(&p, zone),
                SignInCall::Result(p) => self.write_social_call(&p, zone),
            },
            ItemCall::ChestResult(p) => self.write_social_call(p.as_ref(), zone),
            ItemCall::ClanRenamed(p) => self.write_social_call(p.as_ref(), zone),
            ItemCall::Bingo(p) => self.write_social_call(p.as_ref(), zone),
            ItemCall::Craft(call) => match *call {
                CraftCall::Status(p) => self.write_social_call(&p, zone),
                CraftCall::Result(p) => self.write_social_call(&p, zone),
                CraftCall::Experience(p) => self.write_social_call(&p, zone),
                CraftCall::Cooldown(p) => self.write_social_call(&p, zone),
                CraftCall::Dismantled(p) => self.write_social_call(&p, zone),
                CraftCall::FishMessage(p) => self.write_social_call(&p, zone),
                CraftCall::WatchFish(p) => self.write_social_call(&p, zone),
                CraftCall::Gathering(p) => self.write_social_call(&p, zone),
                CraftCall::ProcessSpeed(p) => self.write_pawn_call(&p, zone),
            },
            ItemCall::AnimalsInfo(p) => self.write_pawn_call(&p, zone),
            ItemCall::AnimalAdded(p) => self.write_controller_call(&p, zone),
            ItemCall::WebShopAnswer(p) => self.write_controller_call(&p, zone),
            ItemCall::Trade(call) => self.write_trade_call(*call, zone),
            ItemCall::Duel(call) => self.write_duel_call(*call, zone),
            ItemCall::Event(call) => self.write_event_call(*call, zone),
            ItemCall::Stall(call) => self.write_stall_call(*call, zone),
            ItemCall::CharacterService(call) => match *call {
                ServiceCall::Name(p) => self.write_social_call(&p, zone),
                ServiceCall::Nation(p) => self.write_social_call(&p, zone),
                ServiceCall::Race(p) => self.write_social_call(&p, zone),
                ServiceCall::Job(p) => self.write_social_call(&p, zone),
                ServiceCall::SkillTransfer(p) => self.write_social_call(&p, zone),
                ServiceCall::BattlePoints(p) => self.write_social_call(&p, zone),
            },
            ItemCall::Appearance(call) => self.write_appearance_call(*call, zone),
            ItemCall::ClearInventoryUser => {
                let Some((ids, Some(social))) = self.actors.as_ref().map(|a| (a.ids, a.social))
                else {
                    return Ok(());
                };
                let call = rpc_out::clear_inventory_user(ids.pawn);
                let social = ContentObject::StablyNamed(social);
                let wire = self.wire.clone();
                self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                    rpc_block(
                        &wire,
                        &call,
                        &social,
                        &udp::SOCIAL_SYSTEM_COMPONENT_C,
                        ctx,
                        w,
                    )
                })
            }
        }
    }

    /// One RPC on the controller's `SocialSystemComponent` (reliable); nothing before the
    /// component exists.
    pub(super) fn write_social_call<R: Rpc>(
        &mut self,
        rpc: &R,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let Some(social) = self.actors.as_ref().and_then(|a| a.social) else {
            return Ok(());
        };
        let social = ContentObject::StablyNamed(social);
        let wire = self.wire.clone();
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            rpc_block(&wire, rpc, &social, &udp::SOCIAL_SYSTEM_COMPONENT_C, ctx, w)
        })
    }

    /// One RPC on the player's own pawn, reliable as its catalog record says.
    pub(super) fn write_pawn_call<R: Rpc>(
        &mut self,
        rpc: &R,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let wire = self.wire.clone();
        self.write_calls(ActorKey::Pawn, reliable, zone, |ctx, w| {
            rpc_block(&wire, rpc, &ContentObject::Actor, PAWN_CLASS, ctx, w)
        })
    }

    /// Development only (K278): one send of `call` on the player's own pawn channel, unreliable as its
    /// catalog record says. A multicast goes this way too, so only the player's own client gets it.
    pub(super) fn write_debug_call(
        &mut self,
        call: crate::gm::DebugCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        use crate::gm::DebugCall;
        use ro_protocol::rpcs::modular_player_character_c as pawn;
        match call {
            DebugCall::PlayerMultiSetRotation { value, yaw_bits } => self.write_pawn_call(
                &pawn::PlayerMultiSetRotationParams {
                    value: Some(value),
                    yaw: Some(f64::from_bits(yaw_bits)),
                },
                zone,
            ),
            DebugCall::SkillRangeDebugClient {
                skill_id,
                range_bits,
                damage,
            } => self.write_pawn_call(
                &pawn::SkillRangeDebugClientParams {
                    skill_id: Some(skill_id),
                    range: Some(f32::from_bits(range_bits)),
                    damage: Some(damage),
                },
                zone,
            ),
            DebugCall::Ahmedtest { type_value } => self.write_pawn_call(
                &pawn::AhmedtestParams {
                    type_value: Some(type_value),
                },
                zone,
            ),
            DebugCall::MultiCast => self.write_pawn_call(&pawn::BpfMultiCastPfParams {}, zone),
            DebugCall::RunOnOwnerClient => {
                self.write_pawn_call(&pawn::BpfRunOnOwnerClinetPfParams {}, zone)
            }
        }
    }
}
