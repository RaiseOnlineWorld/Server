//! The instance side of the rare-drop announcement ([`crate::loot::announce`], K308 (5), K309 (5)):
//! after the commit of a pick-up, a unique item (or one of a higher quality) it put into the inventory
//! goes to every clan socket as the `shout-iteminfo` card (K384 (6)), through the GM notices' queue to the side
//! services ([`Instance::set_gm_notices`]), without waiting (R-ARCH-1). The upgrade's announcement is in
//! `instance/upgrade.rs`.

use ro_protocol::FString;
use ro_protocol::enums::EShoutItemInfoType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use super::super::Instance;
use crate::gm::{DROP_TARGET, ItemShout};
use crate::item::{Container, ItemCall, SlotChange};
use crate::loot::GOLD_ITEM;
use crate::loot::container::{BoxContents, LootClaim};
use crate::unit::PlayerId;
use crate::world::{ChannelNo, channel_name, wire_zone_number};

impl Instance {
    /// Whether the pick-up of a unique item (or one of a higher quality) and an upgrade to +9 or
    /// higher are announced to everybody (`[items] announce_rare_drops`, K308 (5), K309 (5);
    /// [`crate::upgrade::announce`]). The banner needs the GM notices' queue as well
    /// ([`Self::set_gm_notices`]). Before the instance runs.
    pub fn set_rare_drop_announcements(&mut self, on: bool) {
        self.announce_rare_drops = on;
    }

    /// Apply phase: the pick-up `claim` of `player` was committed. When the box is a party's shared box and the
    /// entry an item, every other member of its loot list in this instance gets `PartyLootNotification`: the
    /// item, the count, the looter's name and the entry's slot in the box, which the client removes from its
    /// loot popup (`NpcInvDropItemDelete(slot)`) and writes as the party's loot line (matrix-86 #50,
    /// `docs/phase-9/re-matrix86-parentclass-wire-items.md`). The gold has its own shares
    /// ([`crate::party::share`]).
    pub(in crate::instance) fn tell_party_loot(&mut self, player: PlayerId, claim: LootClaim) {
        let Some(bx) = self.loot.boxes.get(&claim.box_id) else {
            return;
        };
        let BoxContents::Shared(entries) = &bx.contents else {
            return;
        };
        if bx.owner_party < 0 {
            return;
        }
        let Some(entry) = entries.get(claim.slot) else {
            return;
        };
        let (Some(looter), Ok(slot)) = (self.players.get(player), i32::try_from(claim.slot)) else {
            return;
        };
        if entry.drop.item == GOLD_ITEM {
            return;
        }
        let notice = pawn::PartyLootNotificationParams {
            item_id: Some(entry.drop.item.0),
            count: Some(entry.drop.count),
            name: Some(FString::new(&looter.player.name)),
            slot: Some(slot),
        };
        let members: Vec<PlayerId> = bx
            .loot_list
            .iter()
            .copied()
            .filter(|member| *member != player)
            .collect();
        for member in members {
            self.queue_item_call(member, ItemCall::PartyLoot(notice.clone()));
        }
    }

    /// Apply phase: the pick-up of `player` was committed as `changes`. The first item it put into
    /// the inventory whose drop is announced ([`crate::loot::announce::drop_notice`]) is handed to
    /// the side services for every clan socket; nothing while the switch is off. A pick-up takes one
    /// entry, so it is one banner at most.
    pub(in crate::instance) fn announce_pick_up(&self, player: PlayerId, changes: &[SlotChange]) {
        if !self.announce_rare_drops {
            return;
        }
        let Some(placed) = self.players.get(player) else {
            return;
        };
        let items = &self.session.content.items;
        let found = changes
            .iter()
            .filter(|change| change.at.container() == Container::Inventory)
            .filter_map(|change| change.item.as_ref())
            .find_map(|held| {
                let def = items.get(held.item)?;
                crate::loot::announce::drop_notice(&placed.player.name, def)
                    .map(|notice| (held.item, notice))
            });
        if let Some((item, mut notice)) = found {
            // A box's drop: `ItemDropGood`, the kind the recorded cards of a good result carry (guessed: the card of
            // a monster's drop was never recorded).
            notice.shout = Some(self.item_shout(
                &placed.player.name,
                item,
                EShoutItemInfoType::ItemDropGood,
                DROP_TARGET,
            ));
            tracing::info!(
                character_id = placed.player.character.0,
                item_id = item.0,
                "rare drop announced"
            );
            self.gm_notice_out(notice);
        }
    }

    /// The `shout-iteminfo` card that `player_name` got `item` by `kind` at `target_name`, in this instance's
    /// channel. A zone without a definition or a channel number that does not fit gives the zone's own number and
    /// an empty name: the card still names the player and the item.
    pub(in crate::instance) fn item_shout(
        &self,
        player_name: &str,
        item: ItemId,
        kind: EShoutItemInfoType,
        target_name: &str,
    ) -> ItemShout {
        let zone = self.def.zone;
        let channel = ChannelNo::new(self.def.channel);
        let zone_number = channel
            .and_then(|channel| wire_zone_number(zone, channel))
            .unwrap_or(zone);
        let zone_name = self
            .session
            .content
            .zones
            .definition(zone)
            .zip(channel)
            .map(|(definition, channel)| channel_name(&definition.zone_name, channel))
            .unwrap_or_default();
        ItemShout {
            player_name: player_name.to_owned(),
            item,
            kind,
            target_name: target_name.to_owned(),
            zone,
            zone_number,
            zone_name,
        }
    }
}
