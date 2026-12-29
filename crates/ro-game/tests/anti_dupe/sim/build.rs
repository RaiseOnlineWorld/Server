//! Building the simulation (the channels, the characters in the database, the first entry) and
//! reading its state.

use super::*;

/// What `marks` says of the start item in `slot`.
fn of<T: Copy>(marks: &[(u16, T)], slot: u16) -> Option<T> {
    marks
        .iter()
        .find(|(at, _)| *at == slot)
        .map(|(_, mark)| *mark)
}

impl AntiDupeSim {
    /// `channels` channels of Dorion (1 or 2) and one character per entry of `starts`, created in
    /// the database with its start and entered into channel 0 from what the database holds; the
    /// monsters have spawned. Character `n` stands `200 cm × n` north of [`HOME`].
    pub fn new(channels: usize, starts: &[Start]) -> Self {
        Self::with_serials(channels, starts, false)
    }

    /// [`Self::new`]; with `shared_serials`, every channel draws new serials from the same counting
    /// range, so new items of two channels collide and the database refuses the later one
    /// (`SerialTaken`: drawn again once, K58).
    pub fn with_serials(channels: usize, starts: &[Start], shared_serials: bool) -> Self {
        Self::build(channels, starts, shared_serials, LONG_BOX_LIFE_S)
    }

    /// [`Self::new`] with every character on one account: the first one enters, the others wait for a
    /// relog ([`Self::relog`]; Phase 4 Task 8).
    pub fn one_account(channels: usize, starts: &[Start]) -> Self {
        Self::one_account_marked(channels, starts, Marks::default())
    }

    /// [`Self::one_account`] with the start items marked by `marks`.
    pub fn one_account_marked(channels: usize, starts: &[Start], marks: Marks<'_>) -> Self {
        Self::start(channels, starts, (false, true), LONG_BOX_LIFE_S, marks)
    }

    /// [`Self::new`] with the start items of every character marked by `marks`.
    pub fn marked(channels: usize, starts: &[Start], marks: Marks<'_>) -> Self {
        Self::start(channels, starts, (false, false), LONG_BOX_LIFE_S, marks)
    }

    /// [`Self::with_serials`] whose loot boxes live `box_life_s` seconds.
    pub fn build(channels: usize, starts: &[Start], shared_serials: bool, box_life_s: f32) -> Self {
        Self::build_timed(channels, starts, shared_serials, box_life_s, &[])
    }

    /// [`Self::build`] where the start items of the slots in `timed` end after so many hours (K191).
    pub fn build_timed(
        channels: usize,
        starts: &[Start],
        shared_serials: bool,
        box_life_s: f32,
        timed: &[(u16, i64)],
    ) -> Self {
        let marks = Marks {
            timed,
            ..Marks::default()
        };
        Self::start(channels, starts, (shared_serials, false), box_life_s, marks)
    }

    /// `shared`: the channels' serial range, the characters' account.
    fn start(
        channels: usize,
        starts: &[Start],
        (shared_serials, shared_account): (bool, bool),
        box_life_s: f32,
        marks: Marks<'_>,
    ) -> Self {
        let content = Arc::new(content(box_life_s));
        let clock = Arc::new(ManualClock::new(START_MILLIS));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let repo = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let channels: Vec<Channel> = (0..channels)
            .map(|i| {
                let base = serial_base(if shared_serials { 0 } else { i }, 0);
                channel(i, &content, &clock, base)
            })
            .collect();
        let mut sim = Self {
            content,
            clock,
            repo,
            channels,
            chars: Vec::new(),
            stub: Stub::new(),
            step_no: 0,
            next_admission: 1,
            next_actor: 9000,
            initial: BTreeMap::new(),
            initial_gold: 0,
            last_played: BTreeMap::new(),
            seen: BTreeMap::new(),
            live_boxes: BTreeSet::new(),
            restarts: 0,
            stored_uses: BTreeMap::new(),
            memory_uses: BTreeMap::new(),
            orders: Vec::new(),
            market: None,
            clan: None,
            reward_desk_open: true,
        };
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let row = common::warrior_row();
        let mut serial = 10;
        let mut account: Option<AccountId> = None;
        for (n, start) in starts.iter().enumerate() {
            let account = match account {
                Some(account) if shared_account => account,
                _ => {
                    let login = format!("AntiDupe{n}");
                    let new = ready(accounts.create(&login, &hash)).unwrap().id;
                    *account.insert(new)
                }
            };
            let items = start
                .items
                .iter()
                .map(|(slot, item, amount)| {
                    serial += 1;
                    StartItem {
                        serial,
                        item_id: item.0,
                        container: 2,
                        slot_number: i32::from(*slot),
                        amount: i32::try_from(*amount).unwrap(),
                        duration: of(marks.worn, *slot).unwrap_or(7500),
                        item_flag: of(marks.flagged, *slot).map_or(0, |flag| u8::from(flag).into()),
                        expiration_hours: of(marks.timed, *slot)
                            .map(|hours| hours.try_into().unwrap()),
                    }
                })
                .collect();
            let id = ready(CharacterRepo::create(
                sim.repo.as_ref(),
                &NewCharacter {
                    account,
                    name: format!("AntiDupeHero{n}"),
                    nation: i32::from(u8::from(Nation::Karus)),
                    race: i32::from(u8::from(Race::OrcWarriorMale)),
                    class: i32::from(u8::from(PlayerClass::Warlord)),
                    level: 1,
                    experience: 0,
                    health: row.health,
                    mana: row.mana,
                    strength: row.strength,
                    stamina: row.stamina,
                    dexterity: row.dexterity,
                    intelligence: row.intelligence,
                    charisma: row.charisma,
                    stat_points: row.stat_points,
                    skill_points: row.skill_points,
                    zone_id: common::DORION,
                    position: HOME + Vec3::Y * (200.0 * f32::from(u8::try_from(n).unwrap())),
                    rotation_yaw: 90.0,
                    appearance: row.appearance.clone(),
                    start: StartGrant {
                        gold: start.gold,
                        items,
                        ..StartGrant::default()
                    },
                    guessed_fields: vec![],
                },
            ))
            .unwrap()
            .id;
            sim.chars.push(Char {
                id,
                account,
                admission: AdmissionId::new(0),
                at: if shared_account && n > 0 {
                    At::Parked
                } else {
                    At::Transit { to: 0 }
                },
                presence: 0,
                leaving_to: None,
                relog_to: None,
                left_with: None,
                left_uses: Vec::new(),
            });
            sim.initial_gold += start.gold;
        }
        sim.initial = sim.db_totals();
        // The monsters' first spawn.
        sim.clock.advance(world::FIRST_DELAY);
        for c in &mut sim.channels {
            c.instance.tick(sim.clock.now());
        }
        sim.admit_waiting();
        sim.check();
        sim
    }

    /// The player of character `who`, when it is in a channel.
    pub fn player(&self, who: usize) -> Option<&Player> {
        match self.chars[who].at {
            At::In { channel, player } => self.channels[channel]
                .instance
                .player(player)
                .map(|p| &p.player),
            At::Transit { .. } | At::Parked => None,
        }
    }

    pub(super) fn placed(&self, who: usize) -> Option<(usize, PlayerId)> {
        match self.chars[who].at {
            At::In { channel, player } => Some((channel, player)),
            At::Transit { .. } | At::Parked => None,
        }
    }

    /// The gold and the inventory (slot, item, pieces) of `who` in memory.
    pub fn memory(&self, who: usize) -> Option<Holding> {
        self.player(who).map(|p| {
            (
                p.gold.0,
                p.inventory
                    .iter(Container::Inventory)
                    .map(|(at, i)| (at.index(), i.item, i.amount))
                    .collect(),
            )
        })
    }

    /// The gold and the inventory (slot, item, pieces) of `who` in the database.
    /// The serials of every item the database holds for `who`.
    pub fn stored_serials(&self, who: usize) -> Vec<i64> {
        let id = self.chars[who].id;
        self.repo.held_items(id).iter().map(|i| i.serial).collect()
    }

    pub fn stored(&self, who: usize) -> Holding {
        let id = self.chars[who].id;
        let mut items: Vec<(u16, ItemId, u32)> = self
            .repo
            .held_items(id)
            .iter()
            .filter(|i| i.container == 2)
            .map(|i| {
                (
                    u16::try_from(i.slot_number).unwrap(),
                    ItemId(i.item_id),
                    u32::try_from(i.amount).unwrap(),
                )
            })
            .collect();
        items.sort_unstable();
        (self.repo.gold(id).unwrap(), items)
    }

    /// Queues `fault` for the next item transaction jobs, one each.
    pub fn faults(&mut self, faults: impl IntoIterator<Item = Option<Fault>>) {
        self.stub.faults.extend(faults);
    }

    /// The jobs the stub took so far.
    pub fn job_count(&self) -> usize {
        self.stub.jobs.len()
    }
}
