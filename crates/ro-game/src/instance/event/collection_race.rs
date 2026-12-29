//! The Collection Race Plus in the instance (Phase 7 Task 31, K391 (1)): the requests of the race window go to the
//! event service with what the instance knows of the player, and the kills, gatherings and fish the running race
//! counts are reported once a tick ([`crate::event::collection_race::race`]). Without a service the window is told
//! that no race runs.
//!
//! **A kill** counts for every player the kill gives experience to (the same players as the hunting race), each in
//! the bucket of its party's size here (`guessed`: that the members in range share a kill is our reading, plan Task
//! 31). **A gathering** counts the node's object; **a fish** counts as caught or got away; **a used-up item** counts
//! when its Consume is carried out, kept in memory or written behind (a potion, food, a scroll, an arrow, a revive
//! stone, a reset item).

use ro_content::profession::level_of;
use ro_protocol::enums::CraftSytemType;
use ro_util::{CharacterId, NpcId};

use super::super::Instance;
use crate::event::collection_race::plus::{CollectionRaceRpc, answer_without_race};
use crate::event::collection_race::progress::RaceEvent;
use crate::event::collection_race::race::RacerFacts;
use crate::event::message::{EventReport, RaceDeed, RaceReport};
use crate::item::{ItemOp, ItemTxn, TxnClass};
use crate::unit::PlayerId;

impl Instance {
    /// A request of the race window of player `id` (apply phase).
    pub(super) fn collection_race_request(&mut self, id: PlayerId, request: CollectionRaceRpc) {
        let Some(character) = self.players.get(id).map(|placed| placed.character()) else {
            return;
        };
        let Some(service) = self.events.service.clone() else {
            match answer_without_race(request) {
                Some(answer) => self.tell(character, answer),
                None => tracing::debug!(
                    character_id = character.0,
                    ?request,
                    "collection race request without a race: no answer"
                ),
            }
            return;
        };
        let facts = self.racer_facts(id).unwrap_or_default();
        service.send(EventReport::Race(RaceReport::Request {
            character,
            request,
            facts,
        }));
    }

    /// What the race's gates read of player `id`.
    fn racer_facts(&self, id: PlayerId) -> Option<RacerFacts> {
        let player = &self.players.get(id)?.player;
        let content = &self.session.content;
        let professions = player
            .professions
            .iter()
            .filter(|(kind, _)| *kind != CraftSytemType::None)
            .map(|(kind, row)| {
                let level = content
                    .professions
                    .levels_of(kind)
                    .map_or(0, |levels| level_of(levels, row.experience));
                (i16::from(u8::from(kind)), level)
            })
            .collect();
        Some(RacerFacts {
            level: player.level,
            awake_level: player.awake_level,
            authority: i32::from(u8::from(player.authority)),
            gear_score: player.derived.gear.gear_score,
            professions,
            class: crate::magic::gates::character_class(u8::from(player.class))
                .map_or(0, |class| i16::from(u8::from(class))),
        })
    }

    /// The size of the party of `character` here; 1 = alone.
    fn race_party_size(&self, character: CharacterId) -> usize {
        self.party_members_here(character).len().max(1)
    }

    /// Player `id` did `event`, if the running race counts it (apply phase).
    pub(in crate::instance) fn race_did(&mut self, id: PlayerId, event: RaceEvent) {
        let Some(watch) = &self.events.race else {
            return;
        };
        let counts = match event {
            RaceEvent::Kill(npc) => watch.npcs.contains(&npc),
            RaceEvent::Gather(object) => watch.objects.contains(&object),
            RaceEvent::FishCaught | RaceEvent::FishEscaped => watch.fish,
            RaceEvent::Consume(item, _) => watch.items.contains(&item),
        };
        if !counts {
            return;
        }
        let Some(character) = self.players.get(id).map(|placed| placed.character()) else {
            return;
        };
        let party_size = self.race_party_size(character);
        self.events.race_deeds.push(RaceDeed {
            character,
            event,
            party_size,
        });
    }

    /// The items a Consume transaction of player `id` uses up, read before it is carried out: one event per stack it
    /// takes from, with the pieces (a decrement) or the uses (a multi-use piece; `guessed`: a use counts as a
    /// piece). None when no race counts used-up items, or for another class of transaction.
    pub(in crate::instance) fn race_consumed(&self, id: PlayerId, txn: &ItemTxn) -> Vec<RaceEvent> {
        let watches_items = self
            .events
            .race
            .as_ref()
            .is_some_and(|watch| !watch.items.is_empty());
        let Some(placed) = self.players.get(id).filter(|_| watches_items) else {
            return Vec::new();
        };
        if txn.class() != TxnClass::Consume {
            return Vec::new();
        }
        txn.ops()
            .iter()
            .filter_map(|op| match *op {
                ItemOp::Decrement { at, by, .. } | ItemOp::TakeUses { at, by, .. } => {
                    let held = placed.player.inventory.get(at)?;
                    Some(RaceEvent::Consume(held.item, by))
                }
                _ => None,
            })
            .collect()
    }

    /// The used-up items of a Consume that was carried out ([`Self::race_consumed`]).
    pub(in crate::instance) fn race_did_all(&mut self, id: PlayerId, used: Vec<RaceEvent>) {
        for event in used {
            self.race_did(id, event);
        }
    }

    /// The monster `npc` died, and the players `eligible` get its experience.
    pub(in crate::instance) fn race_kill(&mut self, npc: NpcId, eligible: &[PlayerId]) {
        if self.events.race.is_none() {
            return;
        }
        for id in eligible {
            self.race_did(*id, RaceEvent::Kill(npc));
        }
    }

    /// Apply phase, once a tick: what was counted goes to the event service.
    pub(super) fn report_race(&mut self) {
        if self.events.race_deeds.is_empty() {
            return;
        }
        let deeds = std::mem::take(&mut self.events.race_deeds);
        if let Some(service) = &self.events.service {
            service.send(EventReport::Race(RaceReport::Did(deeds)));
        }
    }
}
