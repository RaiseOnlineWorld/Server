//! The steps of the simulation: one tick of every channel, the jobs the stub takes, the handovers
//! and the restarts.

use super::*;

impl AntiDupeSim {
    // ------------------------------------------------------------ steps

    /// One step: the stub commits and answers, every channel ticks, the jobs of the tick are taken,
    /// the handovers move on; the invariant is checked after the ticks and after the handovers.
    pub fn step(&mut self) {
        self.step_no += 1;
        self.persist();
        // The market hears the writer and sends what follows before the channels tick.
        self.run_market();
        // So do the clans (P9-416).
        self.run_clans();
        // The desk answers the questions for waiting rewards of the last tick (G-P8-73).
        self.answer_reward_queries();
        for c in &mut self.channels {
            c.instance.tick(self.clock.now());
        }
        self.settle_requests();
        self.handovers();
        self.clock.advance(TICK);
    }

    /// The stub's part of a step alone: the database commits and answers, no channel ticks (a
    /// process that dies before it reads the answers).
    pub fn persist_now(&mut self) {
        self.step_no += 1;
        self.persist();
    }

    /// `n` steps.
    pub fn steps(&mut self, n: u32) {
        for _ in 0..n {
            self.step();
        }
    }

    /// The clock jumps `by` (between ticks), then one step.
    pub fn advance(&mut self, by: Duration) {
        self.clock.advance(by);
        self.step();
    }

    /// Steps until every job is answered and delivered and every character is in a channel and
    /// not leaving (at most 2,000 steps), then checks that memory and the database agree exactly.
    /// Each round steps first, so the inputs queued before it are read.
    pub fn settle(&mut self) {
        self.stub.paused = false;
        for _ in 0..2000 {
            self.step();
            let busy = self.market_is_busy()
                || self.clan_is_busy()
                || self.stub.jobs.iter().any(|j| {
                    !j.finished || matches!(j.reply, Reply::Waiting | Reply::HeldUntil(_))
                })
                || self.stub.saves.iter().any(|j| !j.finished)
                || self.stub.quest_jobs.iter().any(|j| {
                    !j.finished || matches!(j.reply, Reply::Waiting | Reply::HeldUntil(_))
                })
                || self
                    .chars
                    .iter()
                    .any(|c| matches!(c.at, At::Transit { .. }))
                || (0..self.chars.len())
                    .any(|w| self.player(w).is_some_and(Player::has_pending_txn))
                || self
                    .channels
                    .iter()
                    .any(|c| c.instance.players().any(|(_, p)| p.is_leaving()));
            if !busy {
                self.check_quiet();
                return;
            }
        }
        panic!("the sim did not settle");
    }

    /// The jobs of the tick or of a request, then the invariant.
    pub(super) fn settle_requests(&mut self) {
        self.take_jobs();
        self.observe_loot();
        self.check();
    }

    pub(super) fn take_jobs(&mut self) {
        // Every serial memory and the database hold is known before a record names it.
        for i in self.all_stored() {
            self.stub.serial_items.insert(i.serial, ItemId(i.item_id));
        }
        for c in &self.channels {
            for (_, p) in c.instance.players() {
                for e in p.player.inventory.all() {
                    self.stub.serial_items.insert(e.item.serial.0, e.item.item);
                }
            }
        }
        for channel in 0..self.channels.len() {
            let jobs: Vec<_> =
                std::iter::from_fn(|| self.channels[channel].jobs.try_recv().ok()).collect();
            for job in jobs {
                match job {
                    PersistJob::ItemTxn(job) => {
                        let character = job.record.character;
                        let presence = self
                            .chars
                            .iter()
                            .find(|ch| ch.id == character)
                            .map_or(0, |ch| ch.presence);
                        let items = self.stub.delta_of(&job.record);
                        let carried = self.stub.decrements_of(&job.record.carried);
                        let order = self.stub.order();
                        let fault = self.stub.faults.pop_front().flatten();
                        let seq = self.stub.jobs.len();
                        self.stub.stats.jobs += 1;
                        // A pick-up drawn again after a taken serial (K58) holds the same entry.
                        let claim = if is_pick_up(&job.record) {
                            self.stub
                                .retry_claims
                                .iter()
                                .position(|(c, _)| *c == character)
                                .map(|i| self.stub.retry_claims.remove(i).1)
                        } else {
                            None
                        };
                        self.stub.jobs.push(Job {
                            character,
                            claim,
                            presence,
                            exchange: is_exchange(&job.record),
                            items,
                            carried,
                            gold: job.record.gold.map_or(0, |g| g.delta.get()),
                            bank_gold: job.record.bank_gold.map_or(0, |g| g.delta.get()),
                            record: job.record,
                            done: Some(job.done),
                            fault,
                            commit_at: None,
                            finished: false,
                            committed: false,
                            result: None,
                            reply: Reply::Waiting,
                            seq,
                            order,
                            partner: None,
                            trade: None,
                            social: None,
                        });
                    }
                    PersistJob::Trade(job) => self.take_trade(*job),
                    PersistJob::Quest(job) => self.take_quest_job(job),
                    // A save carries the pieces used in memory (K173 (1)): written in its
                    // character's order, as the writer does.
                    PersistJob::Snapshot(snapshot)
                    | PersistJob::NoticedSnapshot { snapshot, .. } => {
                        queue_save(&mut self.stub, &self.chars, snapshot, None);
                    }
                    PersistJob::FinalSave { snapshot, done } => {
                        queue_save(&mut self.stub, &self.chars, snapshot, Some(done));
                    }
                    PersistJob::Barrier { .. } => panic!("the sim never loses an instance"),
                    PersistJob::DetachedPoints { .. } => panic!("the sim plays no death match"),
                    PersistJob::Social(job) => self.take_social(job),
                }
            }
        }
    }

    pub(super) fn db_state(&self, character: CharacterId) -> DbState {
        let pieces = |items: &[CharacterItem]| {
            totals_of(
                items
                    .iter()
                    .map(|i| (ItemId(i.item_id), i64::from(i.amount))),
            )
        };
        let account = self.account_of(character);
        let mut items = self.repo.held_items(character);
        let own = pieces(&items);
        items.extend(self.repo.bank_items(account));
        DbState {
            totals: pieces(&items),
            items,
            own,
            gold: self.repo.gold(character).unwrap_or(0),
            bank_gold: self.repo.bank_gold(account).unwrap_or(0),
        }
    }

    pub(super) fn db_totals(&self) -> BTreeMap<ItemId, i64> {
        totals_of(
            self.all_stored()
                .into_iter()
                .map(|i| (ItemId(i.item_id), i64::from(i.amount))),
        )
    }

    /// Every item the database stores: the characters' and the banks'.
    pub(super) fn all_stored(&self) -> Vec<CharacterItem> {
        let held = self.repo.all_held().into_iter().flat_map(|(_, i)| i);
        let banked = self
            .accounts()
            .into_iter()
            .flat_map(|a| self.repo.bank_items(a));
        held.chain(banked).collect()
    }

    /// Players that left their channel go into transit; characters in transit whose jobs the
    /// database answered enter their channel from what the database holds.
    fn handovers(&mut self) {
        for i in 0..self.chars.len() {
            if let At::In { channel, player } = self.chars[i].at
                && self.channels[channel].instance.player(player).is_none()
            {
                let to = self.chars[i].leaving_to.take();
                if to.is_none() {
                    // Not asked to leave: the instance disconnected it (K145).
                    self.stub.stats.kicked += 1;
                }
                let to = to.unwrap_or(channel);
                match self.chars[i].relog_to.take() {
                    Some(other) => {
                        self.chars[i].at = At::Parked;
                        self.chars[other].at = At::Transit { to };
                    }
                    None => self.chars[i].at = At::Transit { to },
                }
            }
        }
        if self.admit_waiting() {
            self.check();
        }
    }

    /// Enters every character in transit whose jobs the database answered; whether one entered.
    pub(super) fn admit_waiting(&mut self) -> bool {
        let mut entered = false;
        for i in 0..self.chars.len() {
            let At::Transit { to } = self.chars[i].at else {
                continue;
            };
            let id = self.chars[i].id;
            if !self.account_is_free(i) {
                continue;
            }
            // The clean leaves of the other characters first: this entry may change the bank.
            for mate in self.mates(i) {
                self.check_clean_leave(mate);
            }
            self.check_clean_leave(i);
            let entry = ready(self.repo.load_entry(id)).unwrap().unwrap();
            self.note_relog(i, &entry);
            self.packs_loaded(&entry.items);
            self.next_actor += 1;
            let mut player_entry = common::entry(1, ActorId::new(self.next_actor).unwrap());
            player_entry.items = entry.items;
            player_entry.bank_money = Gold(entry.bank_money);
            player_entry.seal_password = entry.seal_password;
            // What the entry of a connected player reads besides (`zone::tcp_session::enter`, Phase 5):
            // the quest rows, the premiums, the unlocked skills and the wheel's wait, and the registered
            // mounts, pets and emotes (Phase 4 Task 13, `PlayerEntry::animals`).
            player_entry.quests = entry.quests;
            player_entry.animals = entry.animals;
            let now_s = self.clock.unix_millis() / 1000;
            player_entry.premiums = ro_game::premium::Premiums::from_stored(
                &entry.premiums,
                now_s,
                ro_game::server_number::ServerNumber::DEVELOPMENT,
            );
            let mut player = Player::from_row(&entry.row, player_entry, &self.content).unwrap();
            player.skill_unlocks =
                ro_game::quest::unlocks::SkillUnlocks::from_stored(&entry.unlocked_skills);
            player.quests.set_next_spin(entry.next_wheel_spin);
            player.abnormal_type = AbnormalType::Normal;
            player.weight.maximum = MAX_WEIGHT;
            self.next_admission += 1;
            let admission = AdmissionId::new(self.next_admission);
            let player = self.channels[to]
                .instance
                .add_player(player, admission)
                .unwrap();
            // Pawns another player names (a trade request, Phase 4 Task 10).
            self.channels[to].instance.assign_actor_ids(player).unwrap();
            let c = &mut self.chars[i];
            c.admission = admission;
            c.presence += 1;
            c.at = At::In {
                channel: to,
                player,
            };
            if c.presence > 1 {
                self.stub.stats.handovers += 1;
            }
            entered = true;
        }
        entered
    }

    /// A clean leave of `who` left exactly the memory it had (K173 (1), fix round 1 I-2): its save
    /// wrote the uses kept in memory, every other job committed. Checked before anybody enters.
    fn check_clean_leave(&mut self, who: usize) {
        let id = self.chars[who].id;
        let Some((presence, left, carried_uses)) = self.chars[who].left_with.take() else {
            return;
        };
        let mut jobs = self.stub.jobs.iter();
        if presence != self.chars[who].presence
            || !jobs.all(|j| j.character != id || j.presence != presence || j.committed)
        {
            return;
        }
        let entry = ready(self.repo.load_entry(id)).unwrap().unwrap();
        let mut stored: Vec<(i64, u8, u16, u32)> = entry
            .items
            .iter()
            .map(|i| {
                (
                    i.serial,
                    u8::try_from(i.container).unwrap(),
                    u16::try_from(i.slot_number).unwrap(),
                    u32::try_from(i.amount).unwrap(),
                )
            })
            .collect();
        stored.sort_unstable();
        assert_eq!(
            (entry.row.gold, stored),
            left,
            "{id:?}: the database after a clean leave is not the memory it left"
        );
        assert_eq!(
            packs::of_rows(&entry.items),
            self.chars[who].left_uses,
            "{id:?}: the uses after a clean leave are not those it left"
        );
        self.stub.stats.clean_leaves += 1;
        if carried_uses {
            self.stub.stats.clean_leaves_with_uses += 1;
        }
    }

    /// A process crash: every channel and the persistence queue go away (the jobs the database has
    /// not answered are lost, the committed ones stay); the channels start again and every
    /// character enters from what the database holds.
    pub fn restart(&mut self) {
        self.restart_with(false);
    }

    /// [`Self::restart`]; with `reuse_serials` every channel's generator starts again at the
    /// serial its first run started at (a generator that is not persistent, R-ARCH-7): the
    /// database's primary key must refuse every serial it draws again (T33 m-7).
    pub fn restart_with(&mut self, reuse_serials: bool) {
        self.take_jobs();
        self.stub.jobs.retain(|j| j.finished);
        // A save not written is lost with the process (its pieces come back: K173's rollback).
        self.stub.saves.retain(|j| j.finished);
        // So is a quest job not written.
        self.stub.quest_jobs.retain(|j| j.finished);
        for job in &mut self.stub.quest_jobs {
            job.done = None;
            if matches!(job.reply, Reply::Waiting | Reply::HeldUntil(_)) {
                job.reply = Reply::Delivered(self.step_no);
            }
        }
        for job in &mut self.stub.jobs {
            job.done = None;
            if matches!(job.reply, Reply::Waiting | Reply::HeldUntil(_)) {
                job.reply = Reply::Delivered(self.step_no);
            }
        }
        self.restarts += 1;
        self.live_boxes.clear();
        let count = self.channels.len();
        let generation = if reuse_serials { 0 } else { self.restarts };
        self.channels = (0..count)
            .map(|i| channel(i, &self.content, &self.clock, serial_base(i, generation)))
            .collect();
        for c in &mut self.chars {
            let to = match c.at {
                At::In { channel, .. } => channel,
                At::Transit { to } => to,
                At::Parked => continue,
            };
            c.relog_to = None;
            c.at = At::Transit { to };
            c.leaving_to = None;
            c.left_with = None;
        }
        self.restart_market();
        self.restart_clans();
        self.clock.advance(world::FIRST_DELAY);
        for c in &mut self.channels {
            c.instance.tick(self.clock.now());
        }
        self.admit_waiting();
        self.check();
    }

    fn observe_loot(&mut self) {
        let restarts = self.restarts;
        let mut live = BTreeSet::new();
        for (index, c) in self.channels.iter().enumerate() {
            for (id, bx) in c.instance.loot_boxes() {
                live.insert((index, id));
                // A shared box: one list for every player, whichever key names it.
                for (slot, entry) in bx.entries_for(PlayerId::default()).iter().enumerate() {
                    let state = match entry.state {
                        EntryState::Available => 0,
                        EntryState::Claimed { .. } => 1,
                        EntryState::Taken => 2,
                    };
                    let seen = self
                        .seen
                        .entry((restarts, index, id, slot))
                        .or_insert(SeenEntry {
                            item: entry.drop.item,
                            count: i64::from(entry.drop.count),
                            state,
                        });
                    seen.state = state;
                }
            }
        }
        // The boxes gone since the last observation: their life ended.
        for (index, id) in self.live_boxes.difference(&live) {
            self.stub.stats.expired += 1;
            if self
                .seen
                .range((restarts, *index, *id, 0)..=(restarts, *index, *id, usize::MAX))
                .any(|(_, e)| e.state == 1)
            {
                self.stub.stats.expired_claimed += 1;
            }
        }
        self.live_boxes = live;
    }
}
