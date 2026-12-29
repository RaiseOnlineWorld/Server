//! Building a [`Player`] from its stored character ([`Player::from_row`]) and writing it back:
//! the snapshot for the save and the guessed-field lists.

use super::abnormal::AbnormalType;
use super::derived::BEFORE_ANY_EXPIRY;
use super::{
    Activity, Authority, Display, Player, PlayerEntry, PlayerError, Ranks, RepairAlerts, Shape,
    Stats, Weight, combat_of, derive, recalc_terms, skill_bar_from_rows, whole_cm,
};
use crate::item::{Inventory, TxnId};
use crate::movement::SpeedModifiers;
use crate::unit::Unit;
use crate::world::ChannelNo;
use crate::world::ranking::RankingPeriodId;
use glam::Vec3;
use jiff::Timestamp;
use ro_content::{Content, Nation, PlayerClass, Race};
use ro_db::{CharacterProgress, CharacterRow, CharacterSnapshot};
use ro_protocol::enums::{EGmModeType, MerchantState, PlayerResHpType};
use ro_util::{Exp, Gold, ZoneId};
use std::time::Duration;

/// Guessed values of a player that carries items (R-PROTO-10).
const ITEM_GUESSED: &[&str] = &[
    // Which containers count and stacks weighing weight x amount: not evidenced (Task 29).
    "item_weight",
];

/// Guessed values of a player that enters with the spawn protection (R-PROTO-10).
const SPAWN_PROTECTION_GUESSED: &[&str] = &[
    // One captured delta from the self spawn; the official timer's start event is not traced.
    "spawn_protection_start",
];

/// The wire serial of a plain stack (item_instance.md section 4, observed).
pub(super) const PLAIN_STACK_SERIAL: i64 = 0;

/// The wire value of "no expiry" (item_instance.md decision 3).
pub(super) const NO_EXPIRY: i32 = 0;

/// The stat fields whose value comes from `class_start.stat_status`.
const STAT_FIELDS: &[&str] = &[
    "strength",
    "stamina",
    "dexterity",
    "intelligence",
    "charisma",
    "stat_points",
];

/// The fields whose value comes from `class_start.vital_status` (and the values derived from it).
const VITAL_FIELDS: &[&str] = &["max_health", "max_mana", "max_weight"];

fn byte_enum<T: TryFrom<u8>>(value: i32, err: fn(i32) -> PlayerError) -> Result<T, PlayerError> {
    u8::try_from(value)
        .ok()
        .and_then(|b| T::try_from(b).ok())
        .ok_or(err(value))
}

impl Player {
    /// Whether the player is in GM mode: a full GM (authority 0, `AUTHORITY_GAME_MASTER`) whose
    /// in-session [`Self::gm_mode`] toggle is on (controller ruling on the Task 22 review I-1). A
    /// limited GM (250) never qualifies. The speed check no longer reads it: since K131 every move
    /// of a full GM is applied, toggle on or off ([`crate::gm::is_full_gm`]).
    pub fn in_gm_mode(&self) -> bool {
        self.authority == Authority::AuthorityGameMaster && self.gm_mode != EGmModeType::NoGmMode
    }

    /// The player of one entry: the stored character, the entry values and the content. Its
    /// `channel` is the first; the instance that takes the player sets its own at entry
    /// (`zone::tcp_session`), so the stored channel (K127) never decides it here.
    ///
    /// # Errors
    /// [`PlayerError`] when a stored value is not a value of its enum, the content lacks the class
    /// factors, or a derived value overflows.
    pub fn from_row(
        row: &CharacterRow,
        entry: PlayerEntry,
        content: &Content,
    ) -> Result<Self, PlayerError> {
        let nation: Nation = byte_enum(row.nation, PlayerError::Nation)?;
        let race: Race = byte_enum(row.race, PlayerError::Race)?;
        let class: PlayerClass = byte_enum(row.class, PlayerError::Class)?;
        let authority: Authority = byte_enum(entry.authority, PlayerError::Authority)?;
        // The load-time check of the points (K184 (1)): a row whose free and spent points do not
        // add up to its level's totals gets the reset values, with a `warn` line.
        let repaired = crate::progression::repair::repair(
            row.level,
            class,
            content.mechanics.count(ro_content::CountKey::LevelCap),
            crate::progression::repair::StoredPoints {
                stats: Stats {
                    strength: row.strength,
                    stamina: row.stamina,
                    dexterity: row.dexterity,
                    intelligence: row.intelligence,
                    charisma: row.charisma,
                },
                stat_points: row.stat_points,
                skill_points: row.skill_points,
            },
        );
        repaired.log(row.id, row.level);
        let stats = repaired.points.stats;
        let inventory = Inventory::from_stored(&entry.items, &content.items)?;
        let posture = PlayerResHpType::PlayerUserStanding;
        let mut terms = recalc_terms(content);
        terms.full_gm = authority == Authority::AuthorityGameMaster;
        terms.max_weight_percent = entry.premiums.modifiers(&content.premiums).weight_percent();
        let shape = Shape {
            class,
            race,
            level: row.level,
            stats,
            posture,
            awake_level: row.awake_level,
        };
        // No clock here: the entry runs the recalc again with one (`zone::tcp_session`), which drops the
        // expired gear. No title has a source yet (Phase 7).
        let external = crate::combat::stats::ExternalBonuses::default();
        let at = BEFORE_ANY_EXPIRY;
        let bare = derive(&shape, None, &external, content, &terms, at)?;
        let derived = derive(&shape, Some(&inventory), &external, content, &terms, at)?;
        let carried_weight = i32::try_from(inventory.total_weight(&content.items)?)
            .map_err(|_| PlayerError::OutOfRange("item_weight"))?;

        let mut guessed: Vec<&'static str> = Vec::new();
        if !entry.items.is_empty() {
            guessed.extend_from_slice(ITEM_GUESSED);
        }
        if let Some(start) = content.classes.start(race, class) {
            if start.stat_status.is_guessed() {
                guessed.extend_from_slice(STAT_FIELDS);
            }
            if start.stat_status.is_guessed() || start.vital_status.is_guessed() {
                guessed.extend_from_slice(VITAL_FIELDS);
            }
        }
        // The spawn protection of the zone the character enters (Task 38b); its clock starts at
        // the self spawn.
        let abnormal_type = content
            .zones
            .definition(ZoneId(row.zone_id))
            .map_or(AbnormalType::Normal, AbnormalType::at_entry);
        if abnormal_type == AbnormalType::Blinking {
            guessed.extend_from_slice(SPAWN_PROTECTION_GUESSED);
        }

        // Current HP and MP never exceed the maximums computed at entry (a row saved under other
        // stats, class factors or a buff that ended at logout).
        let health = row.health.min(derived.max_health).max(0);
        let mana = row.mana.min(derived.max_mana).max(0);
        // The saved buffs wait for the client (K158); the HP the clamp took off waits with them.
        let restore = crate::buff::saved::pending(&entry.saved_skills, row.logged_out_at);
        let restore_health = if restore.is_empty() {
            0
        } else {
            row.health.saturating_sub(health).max(0)
        };
        if (health, mana) != (row.health, row.mana) {
            tracing::debug!(
                character_id = row.id.0,
                stored_health = row.health,
                stored_mana = row.mana,
                health,
                mana,
                "stored vitals clamped to the computed maximums"
            );
        }

        Ok(Self {
            spawn_location: row.position.as_vec3(),
            unit: Unit {
                position: row.position.as_vec3(),
                yaw_deg: row.rotation_yaw,
                health,
                max_health: derived.max_health,
                mana,
                max_mana: derived.max_mana,
                // On foot: Phase 1 has no mount system; the mount system sets the mount with
                // `MountSpeed::of(content.mounts, item)` (K94 P7, gap list G-P2-08).
                speed: SpeedModifiers::default(),
                // No accepted SmoothSync state yet (Phase 2 Task 21).
                motion: crate::unit::Motion::default(),
                // Phase 3 (Task 18 declares them): the player's nation, alive, standing, no combat
                // state and no buff at entry (the saved buffs are Task 28's).
                faction: crate::unit::Faction(nation),
                life: crate::unit::Life::Alive,
                combat: crate::unit::CombatState::default(),
                buffs: crate::buff::BuffSet::default(),
                posture: crate::posture::Posture::Standing,
                // Seeded by the instance at the entry from its RNG (Task 24).
                streams: crate::random_stream::UnitStreams::default(),
                // Started by the instance at the entry (Task 29).
                next_regen_at: None,
            },
            character: row.id,
            account: row.account,
            name: row.name.clone(),
            nation,
            race,
            class,
            level: row.level,
            exp: Exp(row.experience),
            gold: Gold(row.gold),
            appearance: row.appearance.clone(),
            zone: ZoneId(row.zone_id),
            // the instance sets it for a member of a room, as the channel
            room: None,
            // the instance that takes the player sets its own channel at entry
            channel: ChannelNo::FIRST.get(),
            // the entry sets the configured one
            server_zone: crate::server_zone::ServerZone::default(),
            authority,
            gm_mode: EGmModeType::NoGmMode,
            gm_added_attack: 0,
            actor_id: entry.actor_id,
            stats,
            stat_points: repaired.points.stat_points,
            skill_points: repaired.points.skill_points,
            // K295: the stored unlocks are `skill_unlocks` (Phase 5 Task 16), loaded with the entry and kept in
            // memory; the open part of them is set from it at the entry (`refresh_unlocked_skills`).
            unlocked_skills: Vec::new(),
            base_max_mana: bare.max_mana,
            combat: combat_of(&derived),
            derived,
            titles: Vec::new(),
            king_title: None,
            king_title_used: None,
            external,
            area_rates: crate::gain::AreaRates::default(),
            gear_expires_at: None,
            weight: Weight {
                carried: carried_weight,
                maximum: derived.max_weight,
            },
            loyalty: row.loyalty,
            loyalty_monthly: row.loyalty_monthly,
            loyalty_period: row.loyalty_period.map(RankingPeriodId),
            awake_level: row.awake_level,
            action_points: row.action_points,
            verify_rank: row.verify_rank,
            resurrection_gate_name: row.resurrection_gate_name.clone(),
            ranks: Ranks::default(),
            display: Display::default(),
            abnormal_type,
            spawn_protection_until: None,
            activity: Activity {
                posture,
                merchant: MerchantState::MerchantStateNone,
                team: super::tcp_out::TEAM_NONE,
                mount_item: super::tcp_out::MOUNT_NONE,
            },
            animals: crate::animal::Animals::of_stored(&entry.animals),
            helper: crate::helper::HelperTime::from_stored(&entry.helper),
            sign_ins: crate::daily::sign_in::SignIns::from_stored(&entry.sign_ins),
            bingo: crate::daily::bingo::BingoCards::from_stored(&entry.bingo),
            professions: crate::craft::Professions::from_stored(&entry.professions),
            repair: RepairAlerts::default(),
            inventory,
            pending: Vec::new(),
            bank_money: entry.bank_money,
            seal_password: entry.seal_password,
            premiums: entry.premiums,
            punishments: std::sync::Arc::default(),
            skill_bar: skill_bar_from_rows(row.id, &entry.shortcuts),
            auto_loot: crate::options::KeptAutoLoot::of_stored(row.id, entry.auto_loot.as_ref()),
            equipment_info: crate::options::KeptEquipmentInfo::of_stored(row.hides_equipment_info),
            quests: crate::quest::log::QuestLog::from_stored(
                row.id,
                &entry.quests,
                &content.quests,
            ),
            skill_unlocks: crate::quest::unlocks::SkillUnlocks::default(),
            rewards: crate::reward::ledger::RewardLedger::default(),
            session: entry.session,
            game_total_seconds: row.game_total_seconds,
            logged_out_at: row.logged_out_at,
            restore,
            restore_health,
            durations_changed: std::collections::BTreeSet::new(),
            repaired_by_use: std::collections::BTreeSet::new(),
            uses_changed: std::collections::BTreeSet::new(),
            durations_held: Vec::new(),
            rune_flags_changed: std::collections::BTreeSet::new(),
            consumed: crate::item::ConsumeLedger::default(),
            premiums_in_doubt: false,
            points: super::points::PointLedger::stored(row.loyalty, row.loyalty_monthly),
            trading: false,
            party: None,
            detached: false,
            clan: None,
            clan_bonuses: super::stats::ClanBonuses::default(),
            stall_preview: Vec::new(),
            seeking: crate::social::finder::SeekState::None,
            guessed,
        })
    }

    /// The pieces of consumables used in memory and not written yet (K173 (1)).
    pub fn consumed(&self) -> &crate::item::ConsumeLedger {
        &self.consumed
    }

    /// The ledger of [`Self::consumed`], for the apply phase: the kept consume notes into it, an
    /// item transaction carries from it, a save takes from it.
    pub(crate) fn consumed_mut(&mut self) -> &mut crate::item::ConsumeLedger {
        &mut self.consumed
    }

    /// Notes that the duration of the item `serial` changed in memory (a wear): the next saves
    /// write it (K171 (1)).
    pub fn duration_changed(&mut self, serial: ro_util::ItemSerial) {
        self.durations_changed.insert(serial);
    }

    /// Notes that a used item (`Repair Hammer`, a food) repaired the item `serial` in memory. It was paid
    /// with a use that every save writes, so its duration outlives [`Self::forget_changed_durations`]: a
    /// disconnect must not keep the use and lose the repair. Never for a repair paid with gold, whose
    /// transaction may not have been written.
    pub fn repaired_by_use(&mut self, serial: ro_util::ItemSerial) {
        self.duration_changed(serial);
        self.repaired_by_use.insert(serial);
    }

    /// Notes that uses of the item `serial` were taken: what is left of its duration are uses
    /// (`ItemDef::counts_uses`), and every save writes it like a wear (K171 (1), K176). Unlike a wear it is
    /// never forgotten nor held back for a transaction ([`Self::forget_changed_durations`],
    /// [`Self::hold_durations`]): nothing gives a use back or replaces such an item in its slot (no repair,
    /// no upgrade), so memory holds what is left however a transaction ends, and a save that names an item
    /// the character gave away meanwhile writes nothing.
    pub fn uses_changed(&mut self, serial: ro_util::ItemSerial) {
        self.uses_changed.insert(serial);
    }

    /// Forgets the durations changed in memory (final re-review N-2): the player's next saves, its
    /// final one included, write no duration, so the stored durations stand. For a K145 disconnect
    /// only: memory and database disagree there, and memory may hold a repair or restore whose
    /// Consume the database refused or may not hold, whose gold was then never charged. The wear
    /// since the last save is lost with it (at most one save interval; never a gain of items). What a
    /// used item repaired stays, with the wear after it ([`Self::repaired_by_use`]).
    pub fn forget_changed_durations(&mut self) {
        let repaired = &self.repaired_by_use;
        self.durations_changed
            .retain(|serial| repaired.contains(serial));
    }

    /// Holds back the durations of `serials`, which the write-behind transaction `txn` sets (a
    /// repair, a restore), until its answer is settled (apply phase; final re-review N-2
    /// follow-up). A save queued meanwhile is written after `txn` (the writer keeps a character's
    /// jobs in order): if `txn` is then refused or its outcome is unknown, a duration it set in
    /// memory was never paid for, and the save must not write it. A player who leaves before the
    /// answer loses the wear of these items since `txn` (never a gain of durability over what was
    /// paid).
    ///
    /// A deposit into the bank holds the duration it writes the same way (Phase 4 Task 8): after its
    /// commit the item is not the character's any more and a save could not write it. Refused after its
    /// player left at the deadline, it leaves the item with the duration of the last save.
    pub(crate) fn hold_durations(
        &mut self,
        txn: TxnId,
        serials: impl IntoIterator<Item = ro_util::ItemSerial>,
    ) {
        self.durations_held
            .extend(serials.into_iter().map(|serial| (txn, serial)));
    }

    /// Whether a queued transaction still sets the duration of the item `serial`
    /// ([`Self::hold_durations`]): a repair or a deposit into the bank not answered yet.
    pub fn duration_is_held(&self, serial: ro_util::ItemSerial) -> bool {
        self.durations_held.iter().any(|(_, held)| *held == serial)
    }

    /// The answer of the transaction `txn` was settled (apply phase): the durations it set are no
    /// longer held back, so the next save writes what memory holds then (a refusal or an unknown
    /// outcome disconnects the player first, [`Self::forget_changed_durations`]). When memory and
    /// the database may differ on these items (`undecided`: an unknown outcome, or a refused repair that
    /// memory carried out already), what repaired them before counts no longer: the database decides.
    pub(crate) fn release_durations(&mut self, txn: TxnId, undecided: bool) {
        if undecided {
            for (_, serial) in self.durations_held.iter().filter(|(held, _)| *held == txn) {
                self.repaired_by_use.remove(serial);
            }
        }
        self.durations_held.retain(|(held, _)| *held != txn);
    }

    /// The current durations of the items whose duration changed in memory since the entry and
    /// that the character still holds (not in its account's bank: a deposit wrote the duration with
    /// the item, and no save reaches the bank), for a save (K171 (1)), but
    /// those a queued transaction sets until its answer ([`Self::hold_durations`]); the uses left of a
    /// piece that holds several always ([`Self::uses_changed`]).
    /// The set is never emptied while the player stays (but at a K145 disconnect:
    /// [`Self::forget_changed_durations`]): a save that was coalesced or dropped loses nothing,
    /// and writing an absolute duration again is harmless.
    pub fn changed_durations(&self) -> Vec<ro_db::ItemDuration> {
        self.inventory
            .all()
            .filter(|entry| !entry.at.container().is_account())
            .filter(|entry| {
                let serial = entry.item.serial;
                self.uses_changed.contains(&serial)
                    || (self.durations_changed.contains(&serial) && !self.duration_is_held(serial))
            })
            .map(|entry| ro_db::ItemDuration {
                serial: entry.item.serial.0,
                duration: entry.item.duration,
            })
            .collect()
    }

    /// What a save writes after `in_game` in this entry (Task 29): the total play time grows by the
    /// whole seconds of the entry (saturating), and `logged_out_at` is the leave time for a final
    /// save (`None` keeps the stored one).
    pub fn snapshot_after(
        &self,
        in_game: Duration,
        logged_out_at: Option<Timestamp>,
    ) -> CharacterSnapshot {
        let played = i32::try_from(in_game.as_secs()).unwrap_or(i32::MAX);
        let mut snapshot = self.snapshot();
        snapshot.game_total_seconds = self.game_total_seconds.saturating_add(played);
        if logged_out_at.is_some() {
            snapshot.logged_out_at = logged_out_at;
        }
        snapshot
    }

    /// The HP a save writes: the current HP, plus [`Self::restore_health`] while the saved buffs
    /// wait for their replay (a dead player stays at its HP).
    pub fn saved_health(&self) -> i32 {
        if self.restore.is_empty() || self.unit.health <= 0 {
            self.unit.health
        } else {
            self.unit.health.saturating_add(self.restore_health)
        }
    }

    /// What a save writes (spec 11.4): the state as loaded plus the changes of this entry. Items
    /// and gold are not part of it: only item transactions write them.
    ///
    /// Inside a room the place is the one the character came from (Phase 7 Task 4a): the stored zone never
    /// points into a room, so a lost room never locks a character out of the game.
    pub fn snapshot(&self) -> CharacterSnapshot {
        let (zone, channel, position, rotation_yaw) = match &self.room {
            Some(seat) => (
                seat.home.zone,
                seat.home.channel.map(ChannelNo::get),
                seat.home.place.position,
                seat.home.place.rotation_yaw,
            ),
            None => (
                self.zone,
                Some(self.channel),
                self.unit.position,
                self.unit.yaw_deg,
            ),
        };
        CharacterSnapshot {
            id: self.character,
            zone_id: zone.0,
            channel,
            position,
            rotation_yaw,
            level: self.level,
            experience: self.exp.0,
            // Not while an experience price waits, nor after one was in doubt (P9-481, plan rule 4).
            writes_level_and_experience: self.writes_level_and_experience(),
            health: self.saved_health(),
            mana: self.unit.mana,
            appearance: self.appearance.clone(),
            game_total_seconds: self.game_total_seconds,
            logged_out_at: self.logged_out_at,
            // The bar as the player has it now (loaded, or replaced by RPC 304): every save writes
            // it (Phase 2 Task 11, G-P1-34).
            shortcuts: Some(super::shortcuts::shortcut_rows(&self.skill_bar)),
            // The progression as the player has it now (Phase 3 Task 27).
            progress: Some(CharacterProgress {
                strength: self.stats.strength,
                stamina: self.stats.stamina,
                dexterity: self.stats.dexterity,
                intelligence: self.stats.intelligence,
                charisma: self.stats.charisma,
                stat_points: self.stat_points,
                skill_points: self.skill_points,
                awake_level: self.awake_level,
                class: i32::from(u8::from(self.class)),
            }),
            saved_skills: None,
            professions: self.professions.to_save(),
            item_durations: self.changed_durations(),
            // The pieces used in memory leave the ledger only where a save is queued (K173 (1),
            // `ConsumeLedger::take_all`): a snapshot built for reading carries none.
            item_rune_flags: self.changed_rune_flags(),
            item_decrements: Vec::new(),
            // The same for the points earned ([`Self::take_points`]).
            points: None,
            // A web shop delivery that writes premiums and waits for its commit: memory holds the
            // premiums before it, so a save queued now would write them over the delivery's
            // (review M-10); the mirror after the commit marks them changed for the next save. The same
            // while the database may hold it and memory has not followed (re-review R1-I-1).
            premiums: if self.premiums_in_doubt || self.premium_write_pending() {
                None
            } else {
                self.premiums.save()
            },
            helper: self.helper.save(),
            auto_loot: self.auto_loot.save(),
            hides_equipment_info: self.equipment_info.save(),
            quests: self.quests.save(),
            // The battle points of rewards come with the points: [`Self::settle_point_rewards`].
            settled_rewards: self
                .rewards
                .settled_by_a_save(self.writes_level_and_experience(), false),
        }
    }

    /// Puts the points `taken` for it into `snapshot`, with the rewards whose battle points are among them.
    pub(crate) fn settle_point_rewards(
        &self,
        snapshot: &mut CharacterSnapshot,
        taken: Option<ro_db::PointDelta>,
    ) {
        snapshot.points = taken;
        if taken.is_some() {
            snapshot.settled_rewards = self
                .rewards
                .settled_by_a_save(snapshot.writes_level_and_experience, true);
        }
    }

    /// Whether a pending exchange of the player writes premiums: a web shop delivery or a coupon
    /// (Phase 4 Task 28).
    pub fn premium_write_pending(&self) -> bool {
        self.pending_txns()
            .iter()
            .any(|pending| crate::cash_shop::writes_premiums(&pending.txn))
    }

    /// The answer of a web shop delivery that writes premiums says the database holds it, or may
    /// hold it (apply phase): until memory followed ([`Self::trust_premiums`]) no save writes the
    /// premiums, the final one of a disconnect included, or it would write the old end over the
    /// delivered one. A premium change of this stay that no save wrote yet is lost with a
    /// disconnect whose delivery the database does not hold (at most one save interval).
    pub(crate) fn doubt_premiums(&mut self) {
        self.premiums_in_doubt = true;
    }

    /// Memory holds the premiums the database wrote: saves write them again.
    pub(crate) fn trust_premiums(&mut self) {
        self.premiums_in_doubt = false;
    }

    /// The names of the values of this player that are `guessed` (R-PROTO-10): the always-guessed
    /// Phase 1 values plus the stats and vitals whose `content.class_start` status is guessed.
    pub fn guessed_fields(&self) -> &[&'static str] {
        &self.guessed
    }

    /// The position the 0x31 `PosX/Y/Z` fields carry: whole centimetres, truncated toward zero.
    pub(super) fn whole_position(&self) -> Result<[i32; 3], PlayerError> {
        let Vec3 { x, y, z } = self.unit.position;
        Ok([
            whole_cm(x, "pos_x")?,
            whole_cm(y, "pos_y")?,
            whole_cm(z, "pos_z")?,
        ])
    }
}
