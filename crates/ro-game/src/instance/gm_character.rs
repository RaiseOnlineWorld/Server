//! A GM's change of a character in the instance (plan Phase 3 Task 32, [`crate::gm::character`]):
//! the level, the class, the nation and the race, a free reset, a kill and a forced damage, carried
//! out in the apply phase (R-ARCH-2) for `gm_orders`.

use std::sync::Arc;

use ro_content::CountKey;
use ro_protocol::TcpMessage;
use ro_protocol::enums::EExpChangeProcessTye;
use ro_util::Exp;

use ro_db::IdentityChange;
use ro_db::clan::ClanAuthority;

use super::Instance;
use super::points::{ResetPayment, ResetRefusal, worn_requires_stats};
use crate::character_service::plan;
use crate::combat::DamageKind;
use crate::gm::character::{self, Identity};
use crate::gm::{CharacterChange, GmClientCall, GmRefusal, GmReply};
use crate::progression::ProgressionCall;
use crate::progression::points::{self, FREE_SKILL_POINTS, ResetCode, SkillResetCode};
use crate::unit::{Life, PlayerId, UnitRef};

impl Instance {
    /// A GM's change of player `id` ([`crate::gm::character`]).
    pub(super) fn gm_change(&mut self, id: PlayerId, change: CharacterChange) -> GmReply {
        tracing::info!(
            character_id = self.players.get(id).map(|p| p.player.character.0),
            change = change.name(),
            "GM: character change"
        );
        match change {
            CharacterChange::Kill => self.gm_kill(UnitRef::Player(id)),
            CharacterChange::ForceDamage(damage) => self.gm_force_damage(id, damage),
            CharacterChange::ResetPoints { stats } => {
                let done = if stats {
                    self.reset_stats(id, ResetPayment::Free)
                } else {
                    self.reset_skills(id, ResetPayment::Free)
                };
                match done {
                    Ok(()) => GmReply::Done,
                    Err(refusal) => GmReply::Refused(self.reset_refusal(id, refusal)),
                }
            }
            CharacterChange::Level(level) => self.gm_set_level(id, level),
            CharacterChange::Premium(order) => self.gm_premium(id, order),
            CharacterChange::Captcha(kind) => self.gm_start_captcha(id, kind),
            CharacterChange::DebugCall { call, repeat } => self.gm_debug_call(id, call, repeat),
            CharacterChange::Quests(order) => self.gm_quests(id, order),
            CharacterChange::AddAttackDamage(damage) => match self.players.get_mut(id) {
                // In memory only, until the character leaves (Phase 8 Task 22c): never saved.
                Some(placed) => {
                    placed.player.gm_added_attack = damage;
                    GmReply::Done
                }
                None => GmReply::NotHere,
            },
            CharacterChange::CheatMove(mode) => self.gm_cheat_move(id, mode),
            CharacterChange::Reward(reward) => self.gm_reward(id, reward),
            CharacterChange::Class(_) | CharacterChange::Nation(_) | CharacterChange::Race(_) => {
                self.gm_plan_identity(id, change)
            }
        }
    }

    /// Development only (K278): `repeat` sends of `call` to the own client of player `id`, who must be a
    /// full GM by the authority the instance holds at this call (K240 (5)).
    fn gm_debug_call(&mut self, id: PlayerId, call: crate::gm::DebugCall, repeat: u8) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        let character = placed.player.character;
        if !crate::gm::is_full_gm(placed.player.authority) {
            tracing::warn!(
                character_id = character.0,
                call = call.name(),
                "GM: development call refused: not a full GM"
            );
            return GmReply::Refused(GmRefusal::DebugCallNotAGm);
        }
        let Some(session) = self.udp_session_mut(id).filter(|s| s.is_joined()) else {
            return GmReply::Refused(GmRefusal::NotJoined);
        };
        session.queue_debug_call(call, repeat);
        tracing::info!(
            character_id = character.0,
            call = call.name(),
            number = call.number(),
            params = %call.params_text(),
            repeat,
            "GM: development call sent to the GM's own client"
        );
        GmReply::Done
    }

    /// Phase 8 Task 21: the engine's cheat move `mode` on the own pawn of player `id`, who must be a full GM
    /// by the authority the instance holds at this call (K240 (5)); a full GM's moves are never pulled back
    /// (K131), so its flight is not corrected.
    fn gm_cheat_move(&mut self, id: PlayerId, mode: crate::gm::CheatMove) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        let character = placed.player.character;
        if !crate::gm::is_full_gm(placed.player.authority) {
            tracing::warn!(
                character_id = character.0,
                mode = mode.name(),
                "GM: cheat move refused: not a full GM"
            );
            return GmReply::Refused(GmRefusal::CheatMoveNotAGm);
        }
        let Some(session) = self.udp_session_mut(id).filter(|s| s.is_joined()) else {
            return GmReply::Refused(GmRefusal::NotJoined);
        };
        session.queue_gm_call(GmClientCall::CheatMove(mode));
        tracing::info!(
            character_id = character.0,
            mode = mode.name(),
            "GM: cheat move sent to the GM's own pawn"
        );
        GmReply::Done
    }

    /// P11-024: the panel's reward `reward` to player `id` (apply phase; [`crate::gm::reward`]). The experience
    /// goes through the level-up loop of a gain with `EExpChangeProcessTye::GMProcess`, credited whatever the
    /// client turned off or a punishment stops (guessed: a GM's grant is no gain the player earned); the battle
    /// points raise the total and the monthly ones (guessed, as a quest's), saved as a difference by the next
    /// write, and are told with `SendClinetLoyaltyChange`; the action points with `SendClientActionPointsChange`.
    fn gm_reward(&mut self, id: PlayerId, reward: crate::gm::Reward) -> GmReply {
        let Some(placed) = self.players.get_mut(id) else {
            return GmReply::NotHere;
        };
        let character = placed.player.character;
        match reward {
            crate::gm::Reward::Experience(amount) => {
                self.credit_exp(id, amount, EExpChangeProcessTye::GmProcess);
            }
            crate::gm::Reward::BattlePoints(amount) => {
                placed.player.change_loyalty(amount, true);
                self.show_points(id, true, false);
            }
            crate::gm::Reward::ActionPoints(amount) => {
                placed.player.earn_action_points(amount);
                self.show_points(id, false, true);
            }
        }
        tracing::info!(
            character_id = character.0,
            reward = reward.name(),
            "GM: reward given"
        );
        GmReply::Done
    }

    /// The GM's refusal of a reset that `refusal` stopped.
    fn reset_refusal(&self, id: PlayerId, refusal: ResetRefusal) -> GmRefusal {
        match refusal {
            ResetRefusal::Gate(ResetCode::RequiredStats) => GmRefusal::WornRequiresStats,
            ResetRefusal::Gate(ResetCode::AboveLevelCap) => GmRefusal::AboveLevelCap {
                level: self.players.get(id).map_or(0, |p| p.player.level),
                cap: self.session.content.mechanics.count(CountKey::LevelCap),
            },
            ResetRefusal::Gate(ResetCode::Disabled) => GmRefusal::ResetDisabled,
            ResetRefusal::Gate(ResetCode::Done | ResetCode::PaymentRefused)
            | ResetRefusal::Payment => GmRefusal::NotStarted,
            ResetRefusal::NothingToReset => GmRefusal::NothingToReset,
            ResetRefusal::Formula => GmRefusal::NoStatRow,
        }
    }

    /// One HP change of `−damage` on player `id` with no source (Task 24's HP-change body).
    fn gm_force_damage(&mut self, id: PlayerId, damage: i32) -> GmReply {
        let unit = UnitRef::Player(id);
        if self
            .unit(unit)
            .is_none_or(|u| matches!(u.life, Life::Dead { .. }) || u.health <= 0)
        {
            return GmReply::Refused(GmRefusal::Dead);
        }
        let Some(change) = damage.checked_neg() else {
            return GmReply::Refused(GmRefusal::Records);
        };
        // Without a source the kind decides nothing (no wear, no ledger): the body's own path.
        let _changed = self.apply_hp(None, unit, change, DamageKind::Basic);
        GmReply::Done
    }

    /// A GM's level change of player `id` ([`crate::gm::character`]): the level, the counter at 0,
    /// the points of the new level as a full reset leaves them, then Task 27's level-up records and
    /// the reset records.
    fn gm_set_level(&mut self, id: PlayerId, level: i32) -> GmReply {
        let content = Arc::clone(&self.session.content);
        let cap = content.mechanics.count(CountKey::LevelCap);
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        let player = &placed.player;
        let (Ok(level_byte), true) = (u8::try_from(level), i64::from(level) <= cap) else {
            return GmReply::Refused(GmRefusal::AboveLevelCap { level, cap });
        };
        if worn_requires_stats(player, &content.items) {
            return GmReply::Refused(GmRefusal::WornRequiresStats);
        }
        let Some(base) = points::class_base_stats(player.class) else {
            return GmReply::Refused(GmRefusal::NoStatRow);
        };
        let Some(placed) = self.players.get_mut(id) else {
            return GmReply::NotHere;
        };
        let player = &mut placed.player;
        player.level = level;
        player.exp = Exp(0);
        player.stats = base;
        player.stat_points = points::free_stat_points(level_byte);
        for (index, slot) in player.skill_points.iter_mut().enumerate() {
            *slot = if index == FREE_SKILL_POINTS {
                i32::from(points::free_skill_points(level_byte))
            } else {
                0
            };
        }
        player.skill_bar.clear();
        let update = player.update_exp();
        // Task 27's sequence: the recalc, the level records to the player and its observers, the
        // stat pushes and the snapshot.
        self.level_up(id, None);
        self.queue_progression_call(id, ProgressionCall::UpdateExp(update));
        self.reply(id, |p| {
            p.all_point_change(ResetCode::Done)
                .map(ProgressionCall::AllPointChange)
        });
        self.reply(id, |p| {
            p.all_skill_point_change(SkillResetCode::Done)
                .map(ProgressionCall::AllSkillPointChange)
        });
        GmReply::Done
    }

    /// Plans a GM's class, nation or race change of player `id` against the content (K163,
    /// [`crate::gm::character`]); nothing changes here. The answer is the database change World
    /// writes first ([`GmReply::IdentityPlan`]), or a refusal: the result no `content.class_start`
    /// row, the player's own race without a counterpart, a class the stat recalc has no row for, or
    /// a zone transfer under way.
    fn gm_plan_identity(&self, id: PlayerId, change: CharacterChange) -> GmReply {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        if placed.transfer_pending() {
            return GmReply::Refused(GmRefusal::Busy);
        }
        let player = &placed.player;
        let current = Identity {
            nation: player.nation,
            race: player.race,
            class: player.class,
        };
        let planned = match change {
            CharacterChange::Class(class) => character::plan_class(&content, current, class),
            CharacterChange::Race(race) => character::plan_race(&content, current, race),
            CharacterChange::Nation(nation) => {
                // A leader hands its clan over first; a member leaves it with the change (K306 (4)). The other
                // characters of the account are looked at by the database.
                if player
                    .clan
                    .as_ref()
                    .is_some_and(|clan| clan.authority == ClanAuthority::Leader)
                {
                    return GmReply::Refused(GmRefusal::LeadsAClan(player.character.0));
                }
                let change = plan::nation_change(player, &content, nation);
                let IdentityChange::Nation { races, .. } = &change else {
                    return GmReply::Refused(GmRefusal::NotCreatable);
                };
                let own = i32::from(u8::from(player.race));
                let Some(mine) = races.iter().find(|m| m.from == own) else {
                    return GmReply::Refused(GmRefusal::NoCounterpart(player.character.0));
                };
                let (Some(race), Some(class)) = (
                    u8::try_from(mine.race)
                        .ok()
                        .and_then(|v| ro_content::Race::try_from(v).ok()),
                    u8::try_from(mine.class)
                        .ok()
                        .and_then(|v| ro_content::PlayerClass::try_from(v).ok()),
                ) else {
                    return GmReply::Refused(GmRefusal::NotCreatable);
                };
                if !character::recalc_allows(player, &content, class, race) {
                    return GmReply::Refused(GmRefusal::NoStatRow);
                }
                return GmReply::IdentityPlan(Box::new(change));
            }
            _ => return GmReply::NotHere,
        };
        let Ok(identity) = planned else {
            return GmReply::Refused(GmRefusal::NotCreatable);
        };
        if !character::recalc_allows(player, &content, identity.class, identity.race) {
            return GmReply::Refused(GmRefusal::NoStatRow);
        }
        match plan::own_change(player, identity) {
            Some(change) => GmReply::IdentityPlan(Box::new(change)),
            None => GmReply::Refused(GmRefusal::NoStatRow),
        }
    }

    /// Applies the identity a GM's change committed for player `id` (K163), as a job or nation change
    /// does ([`Self::apply_identity`]).
    pub(super) fn gm_apply_identity(&mut self, id: PlayerId, identity: Identity) -> GmReply {
        if self.apply_identity(id, identity) {
            GmReply::Done
        } else {
            GmReply::NotHere
        }
    }

    /// Player `id` holds the identity the database committed (a GM's change, a character service):
    /// the stat pushes, the class records for a new class, the resync (s2c 0x03/0x01 and 0x31/0x01,
    /// `blk2` R-14). With another class go the old one's effects, its skill bar and, inside the nation, its
    /// points ([`plan::leave_class`]); the reset records and a save follow. Whether the player is here.
    pub(super) fn apply_identity(&mut self, id: PlayerId, identity: Identity) -> bool {
        let content = Arc::clone(&self.session.content);
        let Some(before) = self.players.get(id).map(|p| plan::identity_of(&p.player)) else {
            return false;
        };
        let class_changed = before.class != identity.class;
        if class_changed {
            self.end_class_effects(id);
        }
        let Some(placed) = self.players.get(id) else {
            return false;
        };
        let mut changed = placed.player.clone();
        let points_reset = plan::leave_class(&mut changed, &content, before, identity);
        changed.nation = identity.nation;
        // The side the combat and magic rules read (review I-1 of Phase 4 Task 34).
        changed.unit.faction = crate::unit::Faction(identity.nation);
        changed.race = identity.race;
        changed.class = identity.class;
        // The quest skills of the class and nation it has now (K232); the client replaces its list.
        let opened = changed
            .refresh_unlocked_skills(&content)
            .then(|| changed.opened_skills());
        let stats = match changed.refresh_stats(&content, self.unix_s()) {
            Ok(stats) => Some(stats),
            Err(error) => {
                // The database holds the identity: it stands; the old values of the stats stay
                // until the next recalc (logged).
                tracing::error!(
                    character_id = changed.character.0,
                    %error,
                    "the committed identity has no stat row"
                );
                None
            }
        };
        let class_records = class_changed.then(|| character::class_records(&changed));
        tracing::info!(
            character_id = changed.character.0,
            old_nation = u8::from(before.nation),
            old_race = u8::from(before.race),
            old_class = u8::from(before.class),
            nation = u8::from(identity.nation),
            race = u8::from(identity.race),
            class = u8::from(identity.class),
            "identity applied"
        );
        if let Some(placed) = self.players.get_mut(id) {
            placed.player = changed;
        }
        if let Some(stats) = stats {
            self.push_progression_stats(id, stats);
        }
        if let Some((own, class)) = class_records {
            self.gm_tell(id, GmClientCall::ClassChanged(own, class));
        }
        if let Some(opened) = opened {
            self.queue_item_call(id, crate::item::ItemCall::OpenedSkills(opened));
        }
        self.resync(id);
        if points_reset {
            self.reply(id, |p| {
                p.all_point_change(ResetCode::Done)
                    .map(ProgressionCall::AllPointChange)
            });
            self.reply(id, |p| {
                p.all_skill_point_change(SkillResetCode::Done)
                    .map(ProgressionCall::AllSkillPointChange)
            });
        }
        if class_changed {
            self.save_progression(id);
        }
        true
    }

    /// The character resync of `blk2` R-14 (mechanism, guessed): player `id`'s self state s2c
    /// 0x03/0x01 and its inventory s2c 0x31/0x01 again, on its zone TCP connection.
    fn resync(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let messages = player.self_state().and_then(|state| {
            player.inventory_sync().map(|sync| {
                [
                    TcpMessage::ActorSpawnSelfFull(state),
                    TcpMessage::InventoryFullSync(sync),
                ]
            })
        });
        match messages {
            Ok(messages) => {
                for msg in messages {
                    self.queue_tcp(id, msg);
                }
            }
            Err(error) => tracing::error!(
                character_id = player.character.0,
                %error,
                "the character resync was not written"
            ),
        }
    }
}
