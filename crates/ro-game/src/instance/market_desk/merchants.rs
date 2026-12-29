//! The hired merchants that stand in this instance: which stand here, their bodies and their goods (P9-440:
//! split from `mod.rs`).

use super::*;

impl Instance {
    /// Whether `merchant` stands in this instance (module documentation).
    pub(super) fn stands_here(&self, merchant: &Merchant) -> bool {
        let spot = &merchant.spot;
        let is_open = |channel: u16| {
            let open = &self.market.channels;
            open.is_empty() || open.iter().any(|other| other.get() == channel)
        };
        let is_first = self.def.channel == ChannelNo::FIRST.get();
        DynamicKind::of(UnitRef::Merchant(merchant.key)).is_some()
            && spot.zone == self.def.zone
            && (spot.channel == self.def.channel || (is_first && !is_open(spot.channel)))
    }

    /// Follows what the owner publishes: the merchants that are new, gone or have other goods.
    pub(super) fn read_merchants(&mut self) {
        let Some(ports) = self.session.transfers.social() else {
            return;
        };
        let open = self.zone.as_deref().map_or(&[][..], |z| z.open_channels());
        let mut is_new = self.market.feed.is_none() || self.market.channels != open;
        if is_new {
            self.market.channels = open.to_vec();
        }
        let feed = self
            .market
            .feed
            .get_or_insert_with(|| ports.merchants.clone());
        // An error: the market ended with the server.
        is_new |= feed.has_changed().unwrap_or(false);
        if !is_new {
            return;
        }
        let all = Arc::clone(&feed.borrow_and_update());
        let gone: Vec<MerchantKey> = self
            .market
            .standing
            .iter()
            .filter(|(key, standing)| {
                let now = all.get(key);
                now.is_none_or(|now| !standing.is_still(now) || !self.stands_here(now))
            })
            .map(|(key, _)| *key)
            .collect();
        for key in gone {
            self.unfile_dynamic(UnitRef::Merchant(key));
            self.market.standing.remove(&key);
            tracing::debug!(character_id = key.owner.0, kind = ?key.kind, "merchant disappears");
        }
        for (key, merchant) in all.iter() {
            if self.market.standing.contains_key(key) {
                self.restock(*key, merchant);
            } else if self.stands_here(merchant) {
                self.stand(Arc::clone(merchant));
            }
        }
    }

    /// The owners of the merchants here that play here themselves. Found from the players' side (P9-293):
    /// a tick costs a look of two keys per player here however many merchants stand, and nothing where none
    /// stands.
    pub(super) fn find_owners(&mut self) {
        let market = &mut self.market;
        for key in market.owned.drain(..) {
            if let Some(standing) = market.standing.get_mut(&key) {
                standing.owner_pawn = NetGuid::NULL;
            }
        }
        if market.standing.is_empty() {
            return;
        }
        for placed in self.players.values() {
            let Some(ids) = placed.actor_ids() else {
                continue;
            };
            for kind in [MerchantKind::Hired, MerchantKind::Orders] {
                let key = MerchantKey {
                    owner: placed.player.character,
                    kind,
                };
                if let Some(standing) = market.standing.get_mut(&key) {
                    standing.owner_pawn = ids.pawn;
                    market.owned.push(key);
                }
            }
        }
    }

    pub(super) fn stand(&mut self, merchant: Arc<Merchant>) {
        let key = merchant.key;
        let body = self.allocate_merchant(key.kind);
        let standing = Standing::new(merchant, body, &self.session.content.items);
        self.market.standing.insert(key, standing);
        self.file_dynamic(UnitRef::Merchant(key));
        tracing::debug!(character_id = key.owner.0, kind = ?key.kind, "merchant appears");
    }

    /// The merchant `key` may have other goods; who sees it hears so.
    pub(super) fn restock(&mut self, key: MerchantKey, merchant: &Arc<Merchant>) {
        let Some(standing) = self.market.standing.get_mut(&key) else {
            return;
        };
        if Arc::ptr_eq(&standing.merchant, merchant) {
            return;
        }
        standing.merchant = Arc::clone(merchant);
        let goods = standing.goods(&self.session.content.items);
        if goods == standing.preview {
            return;
        }
        standing.preview = goods;
        let call = standing.preview_call();
        for viewer in self.observers_of(UnitRef::Merchant(key)) {
            self.stall_call(viewer, call.clone());
        }
    }

    /// The network side of a new merchant, without NetGUIDs in an instance without a world.
    pub(super) fn allocate_merchant(&mut self, kind: MerchantKind) -> Body {
        let is_hired = kind == MerchantKind::Hired;
        let stats = self.session.content.npc_stats.get(HIRED_NPC);
        let health = stats
            .and_then(|stat| stat.maximum_health.as_ref())
            .map(|health| health.value);
        let nothing = |health| {
            if is_hired {
                Body::Hired(NpcNet::default(), health)
            } else {
                Body::Orders(NetGuid::NULL)
            }
        };
        let Some(zone) = self.zone.as_deref_mut() else {
            return nothing(health);
        };
        let actor = if is_hired {
            DynamicKind::Hired
        } else {
            DynamicKind::Orders
        };
        let allocated = zone
            .dynamic
            .ensure_archetype(actor, &mut zone.cache)
            .map_err(|error| error.to_string())
            .and_then(|_| {
                if !is_hired {
                    let guid = zone.cache.assign_dynamic();
                    return guid.map(Body::Orders).map_err(|error| error.to_string());
                }
                let behavior = fact_class(facts::UDP_NPC_BEHAVIOR_COMPONENT_CLASS)
                    .map_err(|error| error.to_string())?;
                NpcNet::allocate(&mut zone.cache, behavior)
                    .map(|net| Body::Hired(net, health))
                    .map_err(|error| error.to_string())
            });
        allocated.unwrap_or_else(|error| {
            tracing::error!(%error, "merchant without a NetGUID: not replicated");
            nothing(health)
        })
    }
}
