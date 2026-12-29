//! The invariant (module documentation of `anti_dupe.rs`), checked after every tick and request.

use super::*;

/// Whether `record` is a character's side of a step of the market (Phase 6 Task 15).
fn goes_to_market(record: &ItemTxnRecord) -> bool {
    let market = u8::from(EconomyCounterpartKind::Market);
    record.counterpart.is_some_and(|c| c.kind == market)
}

/// Whether `record` is a character's side of a payment of a clan (P9-416).
fn goes_to_clan(record: &ItemTxnRecord) -> bool {
    let clan = u8::from(EconomyCounterpartKind::Clan);
    record.counterpart.is_some_and(|c| c.kind == clan)
}

impl AntiDupeSim {
    // ------------------------------------------------------------ the invariant

    /// The invariant (module documentation of `anti_dupe.rs`), checked after every tick and request.
    pub fn check(&mut self) {
        self.stub.stats.checks += 1;
        self.check_uses();
        let step = self.step_no;
        let held = self.repo.all_held();

        // 1. The database: a serial is in at most one place.
        let mut db_owner: HashMap<i64, Owner> = HashMap::new();
        let accounts = self.accounts();
        let stored = held
            .iter()
            .map(|(character, items)| (Owner::Character(*character), items.clone()))
            .chain(
                accounts
                    .iter()
                    .map(|account| (Owner::Account(*account), self.repo.bank_items(*account))),
            );
        for (owner, items) in stored {
            let mut places = BTreeSet::new();
            for i in &items {
                assert_eq!(
                    i.container == ro_db::BANK_CONTAINER.0,
                    matches!(owner, Owner::Account(_)),
                    "an item of {owner:?} in container {}",
                    i.container
                );
                assert!(
                    db_owner.insert(i.serial, owner).is_none(),
                    "serial {} is stored twice",
                    i.serial
                );
                assert!(
                    places.insert((i.container, i.slot_number)),
                    "a stored slot of {owner:?} holds two items"
                );
            }
        }

        // Goods in the market lie nowhere else (Phase 6 Task 15).
        let on_the_market: BTreeSet<i64> = self.check_market().into_iter().collect();
        for serial in &on_the_market {
            assert!(
                !db_owner.contains_key(serial),
                "serial {serial} lies in the market and in a bag"
            );
        }
        // So do the stacks of the Clan Bank (P9-416).
        let in_the_clan: BTreeSet<i64> = self.check_clan().into_iter().collect();
        for serial in &in_the_clan {
            assert!(
                !db_owner.contains_key(serial) && !on_the_market.contains(serial),
                "serial {serial} lies in the Clan Bank and elsewhere"
            );
        }

        // 2. Memory: a character is in at most one channel, a serial in at most one place, a slot
        // within its stack maximum, and no serial a character holds in memory is stored for
        // another character.
        let mut mem_owner: HashMap<i64, CharacterId> = HashMap::new();
        // An item a committed trade handed over stays with its giver until the answer is read (Phase 4
        // Task 10): both sides are carried out in the pass that reads it.
        let handing: BTreeSet<(CharacterId, i64)> = self
            .stub
            .jobs
            .iter()
            .filter(|j| {
                let changes_hands =
                    j.partner.is_some() || goes_to_market(&j.record) || goes_to_clan(&j.record);
                changes_hands && j.committed && !j.delivered_by(step)
            })
            .flat_map(|j| {
                j.record.ops.iter().filter_map(move |op| match op {
                    ItemOpRecord::Delete { serial, .. } => Some((j.character, *serial)),
                    _ => None,
                })
            })
            .collect();
        let mut present: BTreeSet<CharacterId> = BTreeSet::new();
        let mut playing: BTreeSet<AccountId> = BTreeSet::new();
        for c in &self.channels {
            for (_, p) in c.instance.players() {
                let character = p.player.character;
                assert!(
                    present.insert(character),
                    "{character:?} is in memory twice"
                );
                assert!(
                    playing.insert(p.player.account),
                    "two characters of {:?} hold its bank",
                    p.player.account
                );
                for e in p.player.inventory.all() {
                    // A single item holds one piece, a stack at most its maximum.
                    let limit = self
                        .content
                        .items
                        .get(e.item.item)
                        .and_then(ro_content::ItemDef::stack_limit)
                        .unwrap_or(1);
                    assert!(
                        (1..=limit).contains(&e.item.amount),
                        "{} pieces of {:?} in one slot",
                        e.item.amount,
                        e.item.item
                    );
                    let serial = e.item.serial.0;
                    assert!(
                        mem_owner.insert(serial, character).is_none(),
                        "serial {serial} is held twice in memory"
                    );
                    assert!(
                        !on_the_market.contains(&serial) || handing.contains(&(character, serial)),
                        "serial {serial} is held by {character:?} and lies in the market"
                    );
                    assert!(
                        !in_the_clan.contains(&serial) || handing.contains(&(character, serial)),
                        "serial {serial} is held by {character:?} and lies in the Clan Bank"
                    );
                    if let Some(owner) = db_owner.get(&serial) {
                        assert!(
                            *owner == Owner::Character(character)
                                || *owner == Owner::Account(p.player.account)
                                || handing.contains(&(character, serial)),
                            "serial {serial} is held by {character:?} and stored for {owner:?}"
                        );
                    }
                }
            }
        }

        // The instance's registry names exactly the serials its players hold (Phase 4 Task 9).
        for c in &self.channels {
            c.check_stalls();
            let mut holders = 0;
            for (id, p) in c.instance.players() {
                for e in p.player.inventory.all() {
                    holders += 1;
                    assert_eq!(
                        c.instance.serials().holder(e.item.serial),
                        Some(id),
                        "the registry does not know who holds {:?}",
                        e.item.serial
                    );
                }
            }
            assert_eq!(
                c.instance.serials().len(),
                holders,
                "the registry names a serial nobody holds"
            );
        }

        // 3. Memory against the database, per present character: memory is the database plus the
        // write-behind changes not committed yet, minus the committed Exchanges whose answer the
        // instance has not read yet. A pending Exchange is not applied.
        for ch in &self.chars {
            let At::In { channel, player } = ch.at else {
                continue;
            };
            let Some(placed) = self.channels[channel].instance.player(player) else {
                continue;
            };
            let p = &placed.player;
            let jobs: Vec<&Job> = self
                .stub
                .jobs
                .iter()
                .filter(|j| j.character == ch.id && j.presence == ch.presence)
                .collect();
            let mut read = true;
            let state = self.db_state(ch.id);
            let mut expected_gold = (state.gold, state.bank_gold);
            let mut expected = state.totals;
            // The pieces used in memory and not handed to the database (K173 (1)), and those a save
            // of this presence took and has not written yet.
            for c in p.consumed().pending() {
                *expected.entry(self.stub.item_of(c.serial.0)).or_default() -= i64::from(c.by);
            }
            for save in self
                .stub
                .saves
                .iter()
                .filter(|j| j.character == ch.id && j.presence == ch.presence && !j.finished)
            {
                for (item, n) in self.stub.decrements_of(&save.snapshot.item_decrements) {
                    *expected.entry(item).or_default() += n;
                }
            }
            for j in &jobs {
                read = read && j.delivered_by(step);
                let sign = if j.exchange {
                    if j.committed && !read { -1 } else { 0 }
                } else if j.committed {
                    0
                } else {
                    1
                };
                // Carried pieces left memory before the job was queued: they count until the
                // database holds them, or until a refusal that gave them back was read.
                let carried = if j.committed || (j.exchange && read) {
                    0
                } else {
                    1
                };
                expected_gold.0 += sign * j.gold;
                expected_gold.1 += sign * j.bank_gold;
                for (item, n) in &j.items {
                    *expected.entry(*item).or_default() += sign * n;
                }
                for (item, n) in &j.carried {
                    *expected.entry(*item).or_default() += carried * n;
                }
            }
            expected.retain(|_, n| *n != 0);
            let memory = totals_of(
                p.inventory
                    .all()
                    .map(|e| (e.item.item, i64::from(e.item.amount))),
            );
            assert_eq!(
                ((p.gold.0, p.bank_money.0), &memory),
                (expected_gold, &expected),
                "memory of {:?} ((gold, bank gold), items) does not follow the database and its jobs",
                ch.id
            );
        }

        // 4. The economy: the stored totals change only by the log rows, and without one only
        // downwards (a destroy, a use).
        let log = self.repo.all_economy_log();
        let logged_items = totals_of(
            // A bank transfer's pieces change hands: the store holds as many as before.
            log.iter()
                .filter(|r| !is_bank_transfer(i32::from(r.reason)))
                .filter_map(|r| Some((ItemId(r.item_id?), i64::from(r.amount?)))),
        );
        let logged_gold: i64 = log.iter().filter_map(|r| r.gold_delta).sum();
        let mut expected = self.initial.clone();
        for (item, n) in logged_items {
            *expected.entry(item).or_default() += n;
        }
        for (item, n) in &self.stub.unlogged_destroyed {
            *expected.entry(*item).or_default() -= n;
        }
        expected.retain(|_, n| *n != 0);
        assert_eq!(
            self.db_totals(),
            expected,
            "stored items differ from the start plus the log rows"
        );
        let stored_gold: i64 = held
            .iter()
            .map(|(c, _)| self.repo.gold(*c).unwrap_or(0))
            .sum();
        assert_eq!(
            stored_gold,
            self.initial_gold + logged_gold,
            "stored gold differs from the start plus the log rows"
        );
        // The banks hold exactly what the hands gave them.
        let banked: i64 = accounts
            .iter()
            .map(|account| self.repo.bank_gold(*account).unwrap_or(0))
            .sum();
        let given: i64 = log
            .iter()
            .filter(|r| i32::from(r.reason) == i32::from(u8::from(EGoldLossType::Banka)))
            .filter_map(|r| r.gold_delta)
            .sum();
        assert_eq!(
            banked, -given,
            "bank gold differs from the gold given to it"
        );

        // 5. Loot, per entry: a pick-up job holds its entry; at most one committed pick-up per
        // entry, of the entry's own item and pieces; an entry offered again (`Available`) has no
        // committed pick-up; a taken entry has its committed pick-up, or one whose outcome is unknown
        // and did not commit (K145 takes it for good), or it was gold of 0 pieces (taken without a
        // transaction).
        let mut given: BTreeMap<EntryKey, usize> = BTreeMap::new();
        let mut lost: BTreeSet<EntryKey> = BTreeSet::new();
        for job in &self.stub.jobs {
            let Some(key) = job.claim else {
                assert!(
                    !is_pick_up(&job.record),
                    "a pick-up without its entry: {:?}",
                    job.record
                );
                continue;
            };
            if job.committed {
                let n = given.entry(key).or_default();
                *n += 1;
                assert!(*n <= 1, "entry {key:?} given twice");
                if let Some(seen) = self.seen.get(&key) {
                    assert_eq!(
                        picked_of(&job.record),
                        (seen.item, seen.count),
                        "the pick-up of {key:?} gives another item or count than the entry"
                    );
                }
            } else if job
                .result
                .is_some_and(|r| r.is_err_and(ItemTxnFailure::is_outcome_unknown))
            {
                lost.insert(key);
            }
        }
        for (key, seen) in &self.seen {
            let committed = given.contains_key(key);
            match seen.state {
                0 => assert!(
                    !committed,
                    "entry {key:?} is offered again although its pick-up committed"
                ),
                2 => assert!(
                    committed || lost.contains(key) || (seen.item == GOLD_ITEM && seen.count == 0),
                    "entry {key:?} is taken without a committed pick-up"
                ),
                _ => {}
            }
        }
    }

    /// The quiet check: no job waits, so memory and the database hold the same items in the same
    /// slots and the same gold for every character in a channel.
    pub(super) fn check_quiet(&mut self) {
        self.check();
        self.check_market_quiet();
        self.check_clan_quiet();
        // Every pick-up is settled: no entry of a box still standing is claimed.
        for c in &self.channels {
            for (id, bx) in c.instance.loot_boxes() {
                for (slot, entry) in bx.entries_for(PlayerId::default()).iter().enumerate() {
                    assert!(
                        !matches!(entry.state, EntryState::Claimed { .. }),
                        "quiet: entry {slot} of box {id:?} is still claimed"
                    );
                }
            }
            // Every lock and reserve of a pending exchange is released (m-1). An open trade window's
            // offers still hold their slots and their gold (Phase 4 Task 10): nothing else may.
            for (_, p) in c.instance.players() {
                let inventory = &p.player.inventory;
                let mut reserve = inventory.reserve();
                // So do the goods of an open stall (Phase 6 Task 16a).
                let has_stall = c
                    .instance
                    .players()
                    .find(|(_, other)| other.player.character == p.player.character)
                    .is_some_and(|(id, _)| c.instance.stall_lines(id).is_some());
                if p.player.trading() {
                    reserve.gold_out = 0;
                }
                let released = if p.player.trading() || has_stall {
                    inventory
                        .all()
                        .filter(|e| inventory.is_locked(e.at))
                        .all(|e| inventory.is_offered(e.at))
                } else {
                    !inventory.has_locks()
                };
                assert!(
                    released,
                    "quiet: {:?} holds a locked slot",
                    p.player.character
                );
                assert_eq!(
                    reserve,
                    ro_game::item::Reserve::default(),
                    "quiet: {:?} holds a reserve",
                    p.player.character
                );
            }
        }
        for ch in &self.chars {
            let (channel, player) = match ch.at {
                At::In { channel, player } => (channel, player),
                At::Parked => continue,
                At::Transit { .. } => panic!("{:?} is not in a channel", ch.id),
            };
            let p = &self.channels[channel]
                .instance
                .player(player)
                .unwrap()
                .player;
            let mut memory: Vec<(i64, u8, u16, u32)> = p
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
            // The pieces used in memory and not written yet are still stored (K173 (1)): an
            // emptied stack keeps its row until a write carries it.
            for c in p.consumed().pending() {
                let key = (
                    c.serial.0,
                    u8::from(c.at.container().source_type()),
                    c.at.index(),
                );
                match memory.iter_mut().find(|m| (m.0, m.1, m.2) == key) {
                    Some(m) => m.3 += c.by,
                    None => memory.push((key.0, key.1, key.2, c.by)),
                }
            }
            memory.sort_unstable();
            let state = self.db_state(ch.id);
            let mut stored: Vec<(i64, u8, u16, u32)> = state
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
                memory, stored,
                "quiet: memory and the database of {:?}",
                ch.id
            );
            // The expiries (a worn bag's has its own op, Phase 4 Task 7), the flags and the durations
            // agree too. A wear is kept in memory for the saves (K171 (1)): the items the next save
            // names may be worn further than the database knows, every other one may not, above all
            // none of the bank, which no save reaches (Phase 4 Task 8).
            let rows: BTreeMap<i64, &CharacterItem> =
                state.items.iter().map(|i| (i.serial, i)).collect();
            let unsaved: BTreeSet<i64> =
                p.changed_durations().iter().map(|set| set.serial).collect();
            for e in p.inventory.all() {
                let serial = e.item.serial.0;
                // An emptied stack is compared above; a held item has its row.
                let row = rows[&serial];
                assert_eq!(
                    (e.item.expires_at, i32::from(u8::from(e.item.flag))),
                    (row.expires_at, i32::from(row.item_flag)),
                    "quiet: the expiry and the flag of item {serial} of {:?}",
                    ch.id
                );
                let worn_further = unsaved.contains(&serial) && e.item.duration < row.duration;
                assert!(
                    worn_further || e.item.duration == row.duration,
                    "quiet: item {serial} of {:?} has the duration {} in memory, {} in the database",
                    ch.id,
                    e.item.duration,
                    row.duration
                );
            }
            assert_eq!(
                (p.gold.0, p.bank_money.0),
                (state.gold, state.bank_gold),
                "quiet: the gold of {:?}",
                ch.id
            );
        }
        self.check_quests_quiet();
    }
}
