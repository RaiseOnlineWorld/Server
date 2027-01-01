//! The requests a player sends: moves, equips, the item transaction core, purchases, sales,
//! kills, loot, leaves and saves.

use super::*;
use ro_game::item::service::SealVerdict;

impl AntiDupeSim {
    // ------------------------------------------------------------ requests

    fn tcp(&mut self, who: usize, msg: TcpMessage) {
        let Some((channel, _)) = self.placed(who) else {
            return;
        };
        let c = &self.chars[who];
        self.channels[channel]
            .inbound
            .try_send(InstanceInput::Tcp {
                character: c.id,
                admission: c.admission,
                msg,
            })
            .unwrap();
    }

    /// A zone TCP request of `who`, read at the next tick.
    pub fn tcp_input(&mut self, who: usize, msg: TcpMessage) {
        self.tcp(who, msg);
    }

    /// `ServerBagProcess` of `who` through its handler as the inbound seam calls it (Phase 4 Task 7):
    /// read-only planning, then the apply phase. Whether a Rearrange was planned: never while an
    /// exchange of the player waits for its commit.
    pub fn bag(&mut self, who: usize, request: ro_game::item::bag::BagRequest) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let Ok(now) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return false;
        };
        let instance = &mut self.channels[channel].instance;
        let Some(limits) = instance.txn_limits(player) else {
            return false;
        };
        let Some(placed) = instance.player(player) else {
            return false;
        };
        let pending = placed.player.has_pending_txn();
        let mut effects = ro_game::item::bag::bag_process(
            &placed.player,
            player,
            &request,
            &self.content.items,
            &limits,
            now,
        );
        let planned = effects
            .iter()
            .any(|effect| matches!(effect, Effect::ItemTxnNoticed { .. }));
        if pending {
            self.stub.stats.bag_while_pending += 1;
            assert!(
                effects.is_empty(),
                "{request:?} beside a pending exchange: {effects:?}"
            );
        }
        if planned {
            self.stub.stats.bag_ops += 1;
        }
        instance.apply(&mut effects);
        self.settle_requests();
        planned
    }

    /// An item service request of `who` as the inbound seam hands it on (Phase 4 Task 11c). Whether its
    /// Exchange started: never while another one of the player waits for its commit.
    pub fn service(&mut self, who: usize, rpc: ro_game::item::service::ServiceRpc) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let instance = &mut self.channels[channel].instance;
        let pending = |instance: &Instance| {
            instance
                .player(player)
                .map_or(0, |p| p.player.pending_txns().len())
        };
        let before = pending(instance);
        instance.service_request(player, rpc);
        let started = pending(instance) > before;
        if before > 0 {
            self.stub.stats.service_while_pending += 1;
            assert!(!started, "an item service beside a pending exchange");
        }
        self.settle_requests();
        started
    }
    /// `ServerPlayerAnimalExchange(slot, ItemNum)` of `who` for the item in `slot` through the inbound
    /// seam (Phase 4 Task 13, `Instance::item_request`): its gate (`item::service::may_act`: a pending
    /// exchange keeps the player busy), the read-only planning, then the apply phase. Whether the
    /// registration's Exchange started: never while another exchange of the player waits for its commit.
    pub fn register_animal(&mut self, who: usize, slot: u16) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let Ok(byte) = u8::try_from(slot) else {
            return false;
        };
        let instance = &mut self.channels[channel].instance;
        let Some(placed) = instance.player(player) else {
            return false;
        };
        let item = placed
            .player
            .inventory
            .get(inv(slot))
            .map_or(0, |held| held.item.0);
        let before = placed.player.pending_txns().len();
        instance.item_request(
            player,
            ro_game::item::ItemRpc::AnimalExchange { slot: byte, item },
        );
        let after = instance
            .player(player)
            .map_or(0, |p| p.player.pending_txns().len());
        let started = after > before;
        if before > 0 {
            self.stub.stats.service_while_pending += 1;
            assert!(!started, "a registration beside a pending exchange");
        }
        self.settle_requests();
        started
    }
    /// An upgrade request of `who` as the inbound seam hands it on (Phase 4 Task 11b). Whether an
    /// attempt started: never while an exchange of the player waits for its commit.
    pub fn upgrade(&mut self, who: usize, request: &ro_game::upgrade::UpgradeRpc) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let instance = &mut self.channels[channel].instance;
        let pending = |instance: &Instance| {
            instance
                .player(player)
                .map_or(0, |p| p.player.pending_txns().len())
        };
        let before = pending(instance);
        instance.upgrade_request(player, request);
        let started = pending(instance) > before;
        if before > 0 {
            self.stub.stats.upgrade_while_pending += 1;
            assert!(!started, "{request:?} beside a pending exchange");
        }
        self.settle_requests();
        started
    }

    /// `Server_ProtectItem` of `who` for the item in `slot`, with the password 1234. The account gets a
    /// premium first (locking needs one: F 17945, K411). The desk answers at once (a hash for the first one,
    /// else that it is right) and the next tick takes its answer. Whether the desk was asked.
    pub fn protect(&mut self, who: usize, slot: u16) -> bool {
        self.give_premium(who);
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let item = self.player(who).and_then(|p| p.inventory.get(inv(slot)));
        let params = ro_protocol::rpcs::mmo_player_controller_c::ServerProtectItemParams {
            itemslot: Some(i32::from(slot)),
            required_item_id: item.map(|item| item.item.0),
            protection_password: Some(ro_protocol::FString::new("1234")),
        };
        let request = ro_game::item::service::protect::ProtectRequest::of(params);
        let channel = &mut self.channels[channel];
        channel
            .instance
            .service_request(player, ro_game::item::service::ServiceRpc::Protect(request));
        let Ok(check) = channel.checks.try_recv() else {
            return false;
        };
        let verdict = match (check.stored, check.purpose) {
            (Some(_), _) => SealVerdict::Correct,
            // As the desk: an unlock without a password makes none (K412 (2)).
            (None, ro_game::item::service::SealPurpose::Unlock) => SealVerdict::NoPassword,
            // A fixture, not a credential.
            (None, _) => SealVerdict::New(
                ro_db::PasswordHash::new("$argon2id$v=19$m=8,t=1,p=1$c2Vh$bG9j").unwrap(),
            ),
        };
        check.reply.send(verdict).unwrap();
        self.settle_requests();
        true
    }

    /// Makes `who` a full GM, whom alone the recovery serves.
    pub fn make_gm(&mut self, who: usize) {
        if let Some((channel, player)) = self.placed(who)
            && let Some(player) = self.channels[channel].instance.player_mut(player)
        {
            player.authority = ro_protocol::enums::AuthorityTypes::AuthorityGameMaster;
        }
    }

    /// c2s 0x30 (the client's drag and drop): read at the next tick.
    pub fn move_item(&mut self, who: usize, from: u16, to: u16) {
        self.tcp(
            who,
            TcpMessage::ServerMoveInventoryStack(ServerMoveInventoryStack {
                new_slot_index: i32::from(to),
                old_slot_index: i32::from(from),
            }),
        );
    }

    /// c2s 0x29/0x01: wear the item of inventory slot `slot` in the right hand (the permissive
    /// equip switch is on: every range-checked slot is accepted, K102).
    pub fn equip(&mut self, who: usize, slot: u16) {
        self.tcp(
            who,
            TcpMessage::SendEquipItem(SendEquipItem {
                inv_index: i32::from(slot),
                equip_type: EquipmentType::WeaponRight,
            }),
        );
    }

    /// c2s 0x29/0x00: take the right hand's item off.
    pub fn unequip(&mut self, who: usize) {
        let item = self.player(who).and_then(|p| {
            p.inventory
                .iter(Container::Equipment)
                .next()
                .map(|(_, i)| i.item.0)
        });
        self.tcp(
            who,
            TcpMessage::SendUnequipItem(SendUnequipItem {
                item_id: item.unwrap_or(SWORD.0),
                equip_slot_type: EquipmentType::WeaponRight,
            }),
        );
    }

    /// Plans `action` for `who` against its state now and hands it to the apply phase
    /// (`Effect::ItemTxn`: the item core's own seam, for the requests that only a UDP session
    /// carries). Whether it was planned.
    pub fn core(&mut self, who: usize, action: TxnAction) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let instance = &mut self.channels[channel].instance;
        let Some(limits) = instance.txn_limits(player) else {
            return false;
        };
        let Some(placed) = instance.player(player) else {
            return false;
        };
        let planned: Result<ItemTxn, _> = plan(
            &placed.player.inventory,
            placed.player.gold,
            &self.content.items,
            &limits,
            TxnRequest {
                id: TxnId::DRAFT,
                character: placed.player.character,
                action,
            },
        );
        let Ok(txn) = planned else {
            return false;
        };
        instance.apply(&mut vec![Effect::ItemTxn { player, txn }]);
        self.settle_requests();
        true
    }

    /// The landing of a cast whose item is `count` pieces of `item` from the stack `slot` (a
    /// potion's bag use) or the lowest free stacks (`None`: an arrow release), as the instance
    /// applies a landing: the pieces are kept in memory (K173 (1)). Whether pieces were taken.
    pub fn land_item(&mut self, who: usize, item: ItemId, count: u32, slot: Option<u16>) -> bool {
        self.land_at(who, item, count, slot.map(inv))
    }

    /// [`Self::land_item`] from any slot, also a stack in a bag (which no client request names).
    pub fn land_at(&mut self, who: usize, item: ItemId, count: u32, slot: Option<SlotRef>) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let pieces = |sim: &Self| -> u64 {
            sim.player(who).map_or(0, |p| {
                p.inventory
                    .all()
                    .filter(|e| e.item.item == item)
                    .map(|e| packs::uses(e.item))
                    .sum()
            })
        };
        let before = pieces(self);
        let packs_of = |sim: &Self| sim.player(who).map_or(0, |p| packs::of_memory(p).len());
        let held = packs_of(self);
        let landing = ro_game::magic::Landing {
            caster: UnitRef::Player(player),
            magic: NO_MAGIC,
            at: self.clock.now(),
            mana_cost: 0,
            item: Some(ro_game::magic::landing::LandingItem {
                player,
                item,
                count,
                slot,
                records_at: 0,
            }),
            buff_gate: None,
            revives_caster: false,
            effects: Vec::new(),
            open_cast: None,
            release: false,
        };
        self.channels[channel]
            .instance
            .apply(&mut vec![Effect::CastLanding(Box::new(landing))]);
        let after = pieces(self);
        let took = after < before;
        if took {
            self.stub.stats.kept_uses += 1;
            assert_eq!(before - after, u64::from(count), "not the uses asked for");
        }
        if took && item == PACK {
            self.stub.stats.packs.used += usize::try_from(count).unwrap();
            self.stub.stats.packs.used_up += held.saturating_sub(packs_of(self));
        }
        self.settle_requests();
        took
    }

    fn merchant(&self, channel: usize) -> ObjectRef {
        self.level_npc(channel, MERCHANT)
    }

    /// The client's reference to the level NPC `name`.
    pub(super) fn level_npc(&self, channel: usize, name: &str) -> ObjectRef {
        // Its NetGUID: a dynamic one where the build spawns the level's NPCs (client 17.0.0 and later).
        let guid = self.channels[channel]
            .instance
            .zone()
            .unwrap()
            .level_actor_guid(name)
            .unwrap_or_else(|| panic!("{name} is not in the cache"));
        ObjectRef::new(guid.0)
    }

    /// `SendServerShopBuying` of `lines` (item, pieces) from the merchant, through the shop's
    /// handler as the inbound seam calls it.
    pub fn buy(&mut self, who: usize, lines: &[(ItemId, i32)]) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let params = pawn::SendServerShopBuyingParams {
            buying_packet: Some(
                lines
                    .iter()
                    .map(|(item, count)| BuyingPacket {
                        item_id: item.0,
                        count: *count,
                    })
                    .collect(),
            ),
            shop_npc: Some(self.merchant(channel)),
        };
        let instance = &mut self.channels[channel].instance;
        let Some(placed) = instance.player(player) else {
            return;
        };
        let mut effects =
            ro_game::shop::buy::buy_request(placed, player, &params, &instance.view());
        instance.apply(&mut effects);
        self.settle_requests();
    }

    /// `SendServerShopSelling` of `count` pieces of the item in slot `slot`, through the shop's
    /// handler as the inbound seam calls it (an empty slot names the potion).
    pub fn sell(&mut self, who: usize, slot: u16, count: i32) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let item = self
            .player(who)
            .and_then(|p| p.inventory.get(inv(slot)).map(|i| i.item))
            .unwrap_or(POTION);
        let params = pawn::SendServerShopSellingParams {
            selling_packet: Some(vec![SellinPacket {
                item_id: item.0,
                slot: i32::from(slot),
                count,
                item_ruin_slot: no_runes(),
            }]),
            shop_npc: Some(self.merchant(channel)),
        };
        let instance = &mut self.channels[channel].instance;
        let Some(placed) = instance.player(player) else {
            return;
        };
        let mut effects =
            ro_game::shop::sell::sell_request(placed, player, &params, &instance.view());
        instance.apply(&mut effects);
        self.settle_requests();
    }

    /// `who` deals the living monster of its channel its whole HP; whether there was one.
    pub fn kill(&mut self, who: usize) -> bool {
        let Some((channel, player)) = self.placed(who) else {
            return false;
        };
        let instance = &mut self.channels[channel].instance;
        let target = instance
            .npcs()
            .iter()
            .find(|(_, n)| matches!(n.unit.life, Life::Alive))
            .map(|(k, n)| (k, n.unit.health));
        let Some((npc, hp)) = target else {
            return false;
        };
        instance.apply(&mut vec![Effect::Damage {
            from: UnitRef::Player(player),
            to: UnitRef::Npc(npc),
            amount: hp,
            kind: ro_game::combat::DamageKind::Basic,
            magic: None,
        }]);
        self.settle_requests();
        true
    }

    /// `TryToLootBox` of the newest box of `who`'s channel, then `LootItem(slot)` (the loot
    /// requests' seam). Nothing without a box.
    pub fn loot(&mut self, who: usize, slots: &[i32]) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let character = self.chars[who].id;
        let target = self.channels[channel]
            .instance
            .loot_boxes()
            .max_by_key(|(id, _)| *id)
            .map(|(_, b)| ObjectRef::new(b.net_guid.0));
        let Some(target) = target else {
            return;
        };
        self.channels[channel]
            .instance
            .loot_request(player, LootRpc::TryToLootBox(target));
        for slot in slots {
            // Each pick-up's job is taken at once and tied to the entry it claimed: `LootItem` takes
            // from the box the player opened last, which is not the newest one when the newest
            // refused it.
            let claimed_by = |sim: &Self| -> BTreeSet<LootBoxId> {
                sim.channels[channel]
                    .instance
                    .loot_boxes()
                    .filter(|(_, b)| {
                        usize::try_from(*slot)
                            .ok()
                            .and_then(|s| b.entries_for(player).get(s))
                            .is_some_and(|e| e.state == EntryState::Claimed { player })
                    })
                    .map(|(id, _)| id)
                    .collect()
            };
            let before_claims = claimed_by(self);
            let before = self.stub.jobs.len();
            self.channels[channel]
                .instance
                .loot_request(player, LootRpc::LootItem(*slot));
            self.take_jobs();
            let claimed: Vec<LootBoxId> = claimed_by(self)
                .difference(&before_claims)
                .copied()
                .collect();
            for job in &mut self.stub.jobs[before..] {
                if job.character == character && is_pick_up(&job.record) {
                    let (Ok(slot), [box_id]) = (usize::try_from(*slot), claimed.as_slice()) else {
                        panic!("a pick-up job that claimed no single entry: {claimed:?}");
                    };
                    job.claim = Some((self.restarts, channel, *box_id, slot));
                }
            }
        }
        self.settle_requests();
    }

    /// `who` leaves its channel for `reason` and enters channel `to` after the handover barrier.
    ///
    /// The sim's players have no connection, so the instance queues no final save for them: the
    /// save of the leave is queued here first (`Instance::queue_save`), carrying the uses kept in
    /// memory (K173 (1)), as a connected player's final save does. A leave asked with no exchange
    /// pending records what the database must hold once it is done ([`Char`]'s `left_with`).
    pub fn leave(&mut self, who: usize, reason: LeaveReason, to: usize) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        let to = to.min(self.channels.len() - 1);
        let presence = self.chars[who].presence;
        let instance = &mut self.channels[channel].instance;
        let clean = instance
            .player(player)
            .is_some_and(|p| !p.player.has_pending_txn() && !p.is_leaving());
        // The save takes every use kept in memory (`ConsumeLedger::take_all`): it carries one when
        // the ledger holds one now.
        let carries_uses = instance
            .player(player)
            .is_some_and(|p| p.player.consumed().pending().next().is_some());
        instance.queue_save(player);
        let left = if clean {
            instance.player(player).map(|p| {
                let mut items: Vec<(i64, u8, u16, u32)> = p
                    .player
                    .inventory
                    .all()
                    .map(|e| {
                        (
                            e.item.serial.0,
                            u8::from(e.at.container().source_type()),
                            e.at.index(),
                            e.item.amount,
                        )
                    })
                    .collect();
                items.sort_unstable();
                (presence, (p.player.gold.0, items), carries_uses)
            })
        } else {
            None
        };
        let uses = instance
            .player(player)
            .map_or_else(Vec::new, |p| packs::of_memory(&p.player));
        let c = &mut self.chars[who];
        if left.is_some() {
            c.left_with = left;
            c.left_uses = uses;
        }
        c.leaving_to = Some(to);
        self.channels[channel]
            .inbound
            .try_send(InstanceInput::PlayerLeave {
                character: c.id,
                admission: c.admission,
                reason,
            })
            .unwrap();
    }

    /// `who`'s periodic save queued now (`Instance::queue_save`): it takes the uses kept in memory
    /// (K173 (1)) and is written in the character's order.
    pub fn save_now(&mut self, who: usize) {
        let Some((channel, player)) = self.placed(who) else {
            return;
        };
        self.channels[channel].instance.queue_save(player);
        self.settle_requests();
    }

    /// A character save written now: `snapshot` (a periodic save that was queued earlier).
    pub fn save(&mut self, snapshot: &CharacterSnapshot) {
        ready(self.repo.save_snapshot(snapshot)).unwrap();
        self.check();
    }

    /// The next step commits `who`'s jobs newest first (a stale write).
    pub fn reverse_next_commits(&mut self, who: usize) {
        self.stub.reversed = Some(self.chars[who].id);
    }
}
