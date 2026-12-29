//! The apply arms of one family of effects (P9-513: split from `tick/apply.rs`): the desks, the GM orders, World's updates and the services' requests.

use super::*;

impl Instance {
    /// Applies an effect of this family: the desks, the GM orders, World's updates and the services' requests.
    pub(super) fn apply_desks(&mut self, effect: Effect) {
        match effect {
            Effect::DevReply { input } => self.dev_reply(input),
            Effect::ObserversReply { input } => self.observers_reply(input),
            Effect::ShopPurchase { input } => self.shop_purchase(input),
            Effect::ItemRecoveryClaim { input } => self.item_recovery_claim(input),
            Effect::GmReply { input, reply } => self.gm_reply(input, reply),
            Effect::GmOrder { input, action } => {
                let reply = self.apply_gm_order(&action);
                self.gm_reply(input, reply);
            }
            Effect::GmNotice(notice) => self.gm_notice_out(notice),
            Effect::BanNotice(notice) => self.ban_notice(&notice),
            Effect::GmReplyOnTransfer { input, player } => self.gm_reply_on_transfer(input, player),
            Effect::GmReplyOnStart {
                input,
                player,
                zone,
                at,
            } => self.gm_reply_on_start(input, player, zone, at),
            Effect::GmPlace {
                input,
                player,
                position,
                at,
            } => self.gm_place(input, player, position, at),
            Effect::SpeedLimitOverride { player, cm_per_s } => {
                if let Some(placed) = self.players.get_mut(player) {
                    placed.speed_limit_override = cm_per_s;
                    tracing::info!(
                        character_id = placed.player.character.0,
                        cm_per_s,
                        "development speed limit override"
                    );
                }
            }
            Effect::Titles(update) => self.set_titles(&update),
            Effect::Bonuses(update) => self.set_bonuses(update),
            Effect::Party(effect) => self.apply_party(effect),
            Effect::Clan { player, request } => self.on_clan_request(player, *request),
            Effect::Quest { player, effect } => self.apply_quest(player, effect),
            Effect::RuneRequest { player, request } => self.on_rune_request(player, request),
            Effect::ChannelList(update) => {
                if let Some(zone) = self.zone.as_deref_mut() {
                    zone.set_channel_list(&update);
                }
            }
            Effect::SendTcp { unit, msg } => {
                if let UnitRef::Player(id) = unit
                    && let Some(conn) = self.players.get_mut(id).and_then(|p| p.conn.as_mut())
                {
                    conn.outbox.push(msg);
                }
            }
            other => tracing::error!(effect = ?other, "desks effect without an apply arm"),
        }
    }
}
