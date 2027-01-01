//! The fight for the boss of Titan's Arena in the instance (K394 and the official rules, `docs/phase-9/world-events-plan.md`).
//! In the fight's zone a player without a clan is put out, and one with a clan asks the director for its clan's base
//! once its clan is known; a refusal puts it out too, and so does its clan's or its own time out. Where a crystal dies,
//! the director hears its base; when a clan's crystal falls, every player of the clan here dies. Every death of a
//! player here goes to the director (a death right); a player dead longer than the rule's time is put out and may
//! come back. The boss's falling health and its death go to the director, with the killer's clan; its drops are a
//! monster's loot.
//!
//! **The bases** are the event's settings (level export v11), base 1 first: each a placed `FiveClansTownArena_C`
//! whose box (`Volume`, oriented by its yaw) is the base area, and the `PlayerTown_C` it belongs to. A crystal is a
//! spawn point of class `ATeam_Kristal_C` that names its base's `PlayerTown_C` (level export v10,
//! `PlayerTown_C.FiveClanCrystal`); one that names none belongs to the base whose box holds it.
//!
//! **The boss** (F20957: it appears, and the doors open, 5 to 7 minutes after the map opens; PN 10.0.4: back 72 hours
//! after its death) is no spawn of the zone: its group (the setting `boss_spawn_group`, content 0985) comes for the
//! fight's attached run here once the director says it is due, every body at once and without respawn, and goes with
//! the run. Until the fight begins the bases' doors (their firewalls) stay shut and no base timer runs (that the doors
//! are the firewalls is `guessed`).
//!
//! **The Summoning Scroll** is allowed in the fight (F20957 rule 9), the other teleports stay off; a player in a base,
//! the safe zone, cannot be teleported (rule 7), and ours keeps a caster in a base from the scroll too (`guessed`).
//!
//! **The crystal's class** (RE FC-CLASS e4c3a5d56): a player whose clan has a base is told once per fight, by
//! `SetFiveClanCrystalClass` on its pawn, the class of the arena's crystals ([`crate::event::five_clan::CRYSTAL_CLASS`]).
//! When the official server sends it (the game mode's start or the match's) is not known; ours sends it at the
//! fight's set-up, as soon as the clan has its base (`guessed`).

use ro_content::event::definition::EventModuleKind;
use ro_util::{CharacterId, ClanId};

use super::super::Instance;
use crate::effect::Effect;
use crate::event::five_clan::{CRYSTAL_CLASS, FiveClanEntrant, FiveClanView};
use crate::event::message::EventReport;
use crate::event::notice::EventCall;
use crate::npc::{AttachMode, NpcKey};
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// Apply of the director's Five Clan view: kept, and in the fight's zone every player takes its seat or is put out;
    /// the players of a clan that is out leave.
    pub(super) fn tell_five_clan(&mut self, view: Option<FiveClanView>) {
        self.events.five_clan = view;
        if !self.five_clan_runs_here() {
            self.events.five_clan_seats.clear();
            self.events.five_clan_told.clear();
            self.events.five_clan_boss_percent = None;
            self.events.five_clan_boss_brought = false;
            if self.events.five_clan_bases.take().is_some() {
                // The fight is over here: every firewall comes down.
                for base in 1..=u8::try_from(self.five_clan_bases().len()).unwrap_or(u8::MAX) {
                    self.set_arena_gate(base, false);
                }
            }
            return;
        }
        let players: Vec<PlayerId> = self.by_character.values().copied().collect();
        for id in players {
            let is_out =
                self.players.get(id).is_some_and(|placed| {
                    placed
                        .player
                        .clan
                        .as_ref()
                        .is_some_and(|tag| self.five_clan_is_out(tag.id))
                        || self.events.five_clan.as_ref().is_some_and(|view| {
                            view.out_characters.contains(&placed.player.character)
                        })
                });
            if is_out {
                let character = self.players.get(id).map(|placed| placed.player.character);
                if let Some(character) = character {
                    self.put_out_of_the_war(character);
                }
            } else {
                self.seat_in_five_clan(id);
                self.tell_five_clan_crystal(id);
            }
        }
    }

    /// Tells player `id` the class of the arena's crystals, once per fight, when its clan has a base.
    fn tell_five_clan_crystal(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        let Some(clan) = placed.player.clan.as_ref().map(|tag| tag.id) else {
            return;
        };
        if self.events.five_clan_told.contains(&character) {
            return;
        }
        let base = self.events.five_clan.as_ref().and_then(|view| {
            view.bases
                .iter()
                .find(|(_, holder)| **holder == clan)
                .map(|(base, _)| *base)
        });
        let Some(base) = base else {
            return;
        };
        let Some(class) = self.asset_ref(CRYSTAL_CLASS) else {
            tracing::error!(base, "five clan crystal class without a network id");
            return;
        };
        self.events.five_clan_told.insert(character);
        self.tell(character, EventCall::five_clan_crystal(class));
    }

    /// Whether the Five Clan fight runs in this instance's zone.
    fn five_clan_runs_here(&self) -> bool {
        let here = self.zone.as_ref().map(|zone| zone.zone);
        self.events
            .five_clan
            .as_ref()
            .is_some_and(|view| view.is_running && view.zone.is_some() && view.zone == here)
    }

    fn five_clan_is_out(&self, clan: ClanId) -> bool {
        self.events
            .five_clan
            .as_ref()
            .is_some_and(|view| view.out.contains(&clan))
    }

    /// A player in the zone of a running fight: without a clan it is put out; with one it asks the director for its
    /// clan's base once. Elsewhere nothing happens.
    pub(in crate::instance) fn seat_in_five_clan(&mut self, id: PlayerId) {
        if !self.five_clan_runs_here() {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if self.events.five_clan_seats.contains(&character) {
            return;
        }
        let Some(tag) = placed.player.clan.clone() else {
            self.put_out_of_the_war(character);
            return;
        };
        let clan = FiveClanEntrant {
            id: tag.id,
            // The clan's place in the clan ranking, as the ranking service last told the player (`guessed`, as the
            // castle war's).
            place: (placed.player.ranks.knights != 0)
                .then_some(u32::from(placed.player.ranks.knights)),
        };
        let at = jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        let is_punished = placed
            .player
            .punishments
            .forbids(crate::moderation::punishment::Forbidden::TitanWar, at);
        let instance = self.id;
        self.events.five_clan_seats.insert(character);
        if let Some(service) = &self.events.service {
            service.send(EventReport::FiveClanEntry {
                character,
                instance,
                clan: Some(clan),
                is_punished,
            });
        }
    }

    /// The player `character` left the instance: a seat it had in the fight is free.
    pub(in crate::instance) fn left_five_clan(
        &mut self,
        character: CharacterId,
        clan: Option<ClanId>,
    ) {
        if !self.events.five_clan_seats.remove(&character) {
            return;
        }
        if let (Some(clan), Some(service)) = (clan, &self.events.service) {
            service.send(EventReport::FiveClanLeft { clan });
        }
    }

    /// Apply of the director's crystal fall: every player of `clan` here dies, in the fight's zone only.
    pub(super) fn five_clan_fall(&mut self, clan: ClanId) {
        if !self.five_clan_runs_here() {
            return;
        }
        let fallen: Vec<PlayerId> = self
            .by_character
            .values()
            .copied()
            .filter(|id| {
                self.players
                    .get(*id)
                    .and_then(|placed| placed.player.clan.as_ref())
                    .is_some_and(|tag| tag.id == clan)
            })
            .collect();
        for id in fallen {
            self.apply_effect(Effect::Kill {
                unit: UnitRef::Player(id),
                killer: None,
            });
        }
    }

    /// Apply of a death: a crystal of the running fight here (its point's class is `ATeam_Kristal_C`) is reported with
    /// the base its point names (level export v10: `PlayerTown_C.FiveClanCrystal`), or, for a point that names none,
    /// the base whose box holds it.
    pub(super) fn five_clan_crystal_died(&self, npc: NpcKey) {
        if !self.five_clan_runs_here() {
            return;
        }
        let Some(body) = self.npcs.get(npc) else {
            return;
        };
        let Some(point) = self
            .spawns
            .point_of(&body.spawn.point)
            .filter(|point| point.class == ro_content::SpawnerClass::FiveClanCrystal)
        else {
            return;
        };
        let named = self
            .session
            .content
            .spawns
            .base_actor_of(&point.id)
            .and_then(|town| {
                crate::event::titan_base::base_named(
                    self.five_clan_bases().iter().map(|base| base.town.as_str()),
                    town,
                )
            });
        let Some(base) = named.or_else(|| self.five_clan_base_area(body.unit.position)) else {
            return;
        };
        if let Some(service) = &self.events.service {
            service.send(EventReport::FiveClanCrystal { base });
        }
    }

    /// The settings of the Five Clan event fought in this zone; `None` in another zone.
    fn five_clan_config(&self) -> Option<&ro_content::event::config::FiveClanConfig> {
        let zone = self.zone.as_ref().map(|zone| zone.zone)?;
        crate::event::titan_combat::config_in(&self.session.content, zone)
    }

    /// Whether the Five Clan fight running in this zone refuses the skill `magic` (P11-101: Bloodlust and the Stealth
    /// Potion, [`crate::event::titan_combat`]); `false` while no fight runs here.
    pub(in crate::instance) fn five_clan_refuses(&self, magic: ro_content::MagicId) -> bool {
        self.five_clan_runs_here()
            && self
                .five_clan_config()
                .is_some_and(|config| crate::event::titan_combat::refuses(config, magic))
    }

    /// The bases of the Five Clan event fought in this zone, base 1 first (its settings, level export v11); none in
    /// another zone.
    fn five_clan_bases(&self) -> &[ro_content::event::config::FiveClanBase] {
        self.five_clan_config()
            .map(|config| config.bases.as_slice())
            .unwrap_or(&[])
    }

    /// The base whose box holds `at` (`FiveClansTownArena_C.Volume`, level export v11).
    fn five_clan_base_area(&self, at: glam::Vec3) -> Option<u8> {
        let index = self
            .five_clan_bases()
            .iter()
            .position(|base| crate::event::titan_base::in_box(base, at))?;
        u8::try_from(index).ok()?.checked_add(1)
    }

    /// Where a dead fighter of the arena revives: its own clan's base, at the start point of the base's `PlayerTown_C`
    /// (the official rules: "they fall to the base"); `None` outside the fight or for a player whose clan has no base.
    pub(in crate::instance) fn five_clan_revive_points(
        &self,
        player: &crate::player::Player,
    ) -> Option<Vec<crate::teleport::town::TownPoint>> {
        if !self.five_clan_runs_here() {
            return None;
        }
        let clan = player.clan.as_ref()?.id;
        let base = self
            .events
            .five_clan
            .as_ref()?
            .bases
            .iter()
            .find(|(_, holder)| **holder == clan)
            .map(|(base, _)| *base)?;
        let town = &self
            .five_clan_bases()
            .get(usize::from(base.checked_sub(1)?))?
            .town;
        let level = self
            .session
            .content
            .zones
            .default_level(self.zone.as_ref()?.zone)?;
        let point = self
            .session
            .content
            .zones
            .start_points(&level.level_path)
            .iter()
            .find(|point| point.actor_name == *town)?;
        let disks = crate::teleport::floor::landing_disks([point], &self.session.content);
        (!disks.is_empty()).then_some(disks)
    }

    /// Whether the player `id` may not teleport of its own wish: the official rules switch teleports off in the event
    /// (RE-TA-4 bffa5cb65: teleport-off is the server's refusal, no client flag; ours stops every teleport the teleport
    /// punishment stops while the fight runs in this zone). The Summoning Scroll is judged apart
    /// ([`Self::five_clan_forbids_party_summon`]).
    pub(in crate::instance) fn five_clan_forbids_teleport(&self, id: PlayerId) -> bool {
        self.players.get(id).is_some() && self.five_clan_runs_here()
    }

    /// Whether the fight keeps the player `id` out of a Summoning Scroll (warp 35, every other party member to the
    /// caster): the scroll is allowed (F20957 rule 9), but a player standing in a base, the safe zone, cannot be
    /// teleported (rule 7); ours keeps a caster in a base from it too (`guessed`).
    pub(in crate::instance) fn five_clan_forbids_party_summon(&self, id: PlayerId) -> bool {
        self.five_clan_runs_here()
            && self.players.get(id).is_some_and(|placed| {
                self.five_clan_base_area(placed.player.unit.position)
                    .is_some()
            })
    }

    /// A player of this instance died: on the fight's map it costs a death right.
    pub(in crate::instance) fn five_clan_player_died(&self, character: CharacterId) {
        if !self.five_clan_runs_here() {
            return;
        }
        if let Some(service) = &self.events.service {
            service.send(EventReport::FiveClanDeath {
                character,
                instance: self.id,
            });
        }
    }

    /// Apply of a death: the fight's boss died; the director hears the killer's clan.
    pub(super) fn five_clan_boss_died(&self, npc: NpcKey, killer: Option<PlayerId>) {
        let Some(view) = self
            .events
            .five_clan
            .as_ref()
            .filter(|_| self.five_clan_runs_here())
        else {
            return;
        };
        if !self
            .npcs
            .get(npc)
            .is_some_and(|body| body.template == view.boss_npc)
        {
            return;
        }
        let clan = killer
            .and_then(|id| self.players.get(id))
            .and_then(|placed| placed.player.clan.as_ref().map(|tag| tag.id));
        if let Some(service) = &self.events.service {
            service.send(EventReport::FiveClanBossDied { clan });
        }
    }

    /// Apply phase, once a tick: the boss's lower health goes to the director, and the players dead longer than the
    /// rule's time are put out (they may come back).
    pub(super) fn five_clan_pass(&mut self) {
        if !self.five_clan_runs_here() {
            return;
        }
        let Some(view) = self.events.five_clan.clone() else {
            return;
        };
        let percent = self
            .npcs
            .iter()
            .find(|(_, body)| body.template == view.boss_npc && body.unit.health > 0)
            .and_then(|(_, body)| health_percent(body.unit.health, body.unit.max_health));
        if let Some(percent) = percent
            && self
                .events
                .five_clan_boss_percent
                .is_none_or(|reported| percent < reported)
        {
            self.events.five_clan_boss_percent = Some(percent);
            if let Some(service) = &self.events.service {
                service.send(EventReport::FiveClanBoss { percent });
            }
        }
        let now = self.clock.now();
        let long_dead: Vec<CharacterId> = self
            .players
            .iter()
            .filter(|(_, placed)| {
                matches!(placed.player.unit.life, crate::unit::Life::Dead { since }
                    if now.saturating_duration_since(since) > view.dead_out)
            })
            .map(|(_, placed)| placed.player.character)
            .collect();
        for character in long_dead {
            tracing::debug!(
                character_id = character.0,
                "dead too long in the titan's arena: put out"
            );
            self.put_out_of_the_war(character);
        }
        self.bring_five_clan_boss();
        self.five_clan_bases_look(percent.is_some(), view.is_fighting, now);
    }

    /// Brings the fight's boss once the director says it is due: its group comes for the fight's attached run here,
    /// every body at once, without respawn, and is the run's (it goes with it). Once per fight; without the run here
    /// (it is not attached yet) it waits for the next tick.
    fn bring_five_clan_boss(&mut self) {
        let is_due = self
            .events
            .five_clan
            .as_ref()
            .is_some_and(|view| view.boss_due);
        if !is_due || self.events.five_clan_boss_brought {
            return;
        }
        let Some(group) = self
            .five_clan_config()
            .map(|config| config.boss_spawn_group.clone())
        else {
            return;
        };
        let Some((place, key, corpse_ms)) = self
            .events
            .runs
            .iter()
            .position(|running| running.run.setup().module == EventModuleKind::FiveClan)
            .and_then(|place| {
                let setup = self.events.runs.get(place)?.run.setup();
                Some((place, setup.key, setup.rules.boss_corpse_ms))
            })
        else {
            return;
        };
        self.events.five_clan_boss_brought = true;
        let brought = self
            .attach_spawn_group(&group, super::owner_of(key), AttachMode::Once { corpse_ms })
            .is_ok();
        tracing::info!(group = %group, brought, "the titan's arena boss is due");
        if let Some(running) = self.events.runs.get_mut(place) {
            running.groups.insert(group, brought);
        }
    }

    /// The bases' look (`event::titan_base`): who stands in which base, the gates, and the base timer, whose expiry
    /// kills the players still inside. A gate's change is kept for the clients (`FiveClansTownArena_C.CurrentGateState`,
    /// sent once the class is known, RE-TA-6). The gates stand from the fight's set-up on (they are told so then);
    /// before the fight begins (`is_fighting` false: the boss has not appeared, F20957) nobody counts in a base, so the
    /// doors stay shut and no timer runs.
    fn five_clan_bases_look(
        &mut self,
        boss_alive: bool,
        is_fighting: bool,
        now: std::time::Instant,
    ) {
        let count = self.five_clan_bases().len();
        let numbers = 1..=u8::try_from(count).unwrap_or(u8::MAX);
        let standing: Vec<(CharacterId, u8)> = if is_fighting {
            self.players
                .iter()
                .filter(|(_, placed)| !placed.player.is_dead())
                .filter_map(|(_, placed)| {
                    self.five_clan_base_area(placed.player.unit.position)
                        .map(|base| (placed.player.character, base))
                })
                .collect()
        } else {
            Vec::new()
        };
        let is_new = self.events.five_clan_bases.is_none();
        let bases = self.events.five_clan_bases.get_or_insert_with(|| {
            crate::event::titan_base::Bases::new(
                crate::event::titan_base::OFFICIAL_RULES,
                numbers.clone(),
            )
        });
        let changes = bases.look(standing, boss_alive || !is_fighting, now);
        if is_new {
            // A new set of bases starts with every gate standing: the clients hear it.
            for base in numbers {
                self.set_arena_gate(base, true);
            }
        }
        for (base, gate_up) in changes.gates {
            tracing::debug!(base, gate_up, "titan's arena gate");
            self.set_arena_gate(base, gate_up);
        }
        for character in changes.expired {
            let Some(id) = self.by_character.get(&character).copied() else {
                continue;
            };
            tracing::debug!(
                character_id = character.0,
                "too long in a titan's arena base: killed"
            );
            self.apply_effect(Effect::Kill {
                unit: UnitRef::Player(id),
                killer: None,
            });
        }
    }
}

impl Instance {
    /// Sets the firewall of `base` for the clients (its placed `FiveClansTownArena_C`'s `CurrentGateState`).
    fn set_arena_gate(&mut self, base: u8, up: bool) {
        let Some(arena) = base
            .checked_sub(1)
            .and_then(|index| self.five_clan_bases().get(usize::from(index)))
            .map(|base| base.arena.clone())
        else {
            return;
        };
        if let Some(zone) = self.zone.as_deref_mut() {
            zone.level_actors.set_arena_gate(&arena, up);
        }
    }
}

/// The whole of a share, percent.
const PERCENT: i64 = 100;

/// `health` of `maximum` as a whole percent, rounded down; `None` without a maximum.
fn health_percent(health: i32, maximum: i32) -> Option<u8> {
    if maximum <= 0 {
        return None;
    }
    let share = i64::from(health.max(0))
        .saturating_mul(PERCENT)
        .checked_div(i64::from(maximum))?;
    u8::try_from(share.min(PERCENT)).ok()
}
