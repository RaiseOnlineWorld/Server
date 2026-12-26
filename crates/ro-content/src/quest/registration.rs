//! Which NPC starts and ends which quest (`content.quest_registration`, `quest_registration.md`),
//! and the server's own switches over it (`content.quest_offer_switch`, K219 (3)).
//!
//! The registration belongs to the import, so a change there would be lost with the next one. A
//! switch row stands for one registration (quest, type, NPC, zone) and wins over it: `is_offered`
//! true makes it count whatever its status is, or without any; false takes it away. A delivery that
//! is switched on takes its disabled end registration with it.
//!
//! **Switched off after the accept** (K330 (2)): a quest that the official data or a switch row no longer
//! offers is still turned in where it would end, so a player who took it before keeps a way to finish it;
//! new accepts stay closed. Only an end row switched off takes an end away.

use std::collections::{BTreeMap, BTreeSet};

use ro_util::{NpcId, QuestId, ZoneId};

use super::{Quest, QuestNotice};

/// `zone_base_id`: the zone without its channel digits. The client compares it with
/// `zone / 1000 * 1000` of the NPC (0x14573CB00); 0 stands for every zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ZoneBase(pub i32);

/// Zones of one base.
const ZONES_PER_BASE: i32 = 1000;

impl ZoneBase {
    /// The base that stands for every zone.
    pub const EVERY_ZONE: Self = Self(0);

    /// The base of `zone`: 7000 for 7000, 7001 and 7999.
    pub fn of(zone: ZoneId) -> Self {
        Self(zone.0 / ZONES_PER_BASE * ZONES_PER_BASE)
    }
}

/// `quest_type`: what a registration does (client code 0x14573CB00; the SDK has no enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationType {
    /// 1: the NPC starts the quest, and ends it unless the quest names another NPC.
    Start,
    /// 2: the NPC ends a quest that started elsewhere.
    End,
    /// 10: the quest wheel gives it to one player.
    WheelSolo,
    /// 11: the quest wheel gives it to a party.
    WheelParty,
    /// 12: Collection Race; no row in build 2026-12-04.
    CollectionRace,
}

impl RegistrationType {
    /// Reads the stored number.
    pub fn from_stored(value: i32) -> Option<Self> {
        Some(match value {
            1 => Self::Start,
            2 => Self::End,
            10 => Self::WheelSolo,
            11 => Self::WheelParty,
            12 => Self::CollectionRace,
            _ => return None,
        })
    }
}

/// One `content.quest_registration` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestRegistration {
    /// `quest_registration_id`.
    pub id: i32,
    /// The quest.
    pub quest: QuestId,
    /// `quest_type`.
    pub kind: RegistrationType,
    /// `npc_id`; `None` for the wheel (stored 0).
    pub npc: Option<NpcId>,
    /// `zone_base_id`.
    pub zone: ZoneBase,
    /// `server_id` is `0`, "every server". A row for single servers is never active here: which
    /// number our server has is not decided (`quest_registration.md` question 2).
    pub is_every_server: bool,
    /// `status` 1.
    pub is_enabled: bool,
}

impl QuestRegistration {
    /// Whether the row counts on this server.
    pub fn is_active(&self) -> bool {
        self.is_enabled && self.is_every_server
    }
}

/// One `content.quest_offer_switch` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestSwitch {
    /// The quest.
    pub quest: QuestId,
    /// `quest_type`: what the row switches. Never [`RegistrationType::CollectionRace`].
    pub kind: RegistrationType,
    /// The NPC; `None` for the wheel (stored 0).
    pub npc: Option<NpcId>,
    /// The zone the NPC stands in; every zone for the wheel.
    pub zone: ZoneBase,
    /// Whether the NPC starts or ends the quest there, or the wheel gives it.
    pub is_offered: bool,
}

/// Where the quests start and end, worked out once from the registrations and the switches.
#[derive(Debug, Default)]
pub(super) struct Offers {
    /// Per NPC and zone base, the quests it starts, in id order; the quests of base 0 stand in every
    /// entry of the NPC.
    starts: BTreeMap<(NpcId, ZoneBase), Vec<QuestId>>,
    ends: BTreeSet<(QuestId, NpcId, ZoneBase)>,
    /// The ends of the quests that are switched off, by their status or by a switch row: only an accepted
    /// quest is turned in there (K330 (2)).
    former_ends: BTreeSet<(QuestId, NpcId, ZoneBase)>,
    offered: BTreeSet<QuestId>,
    wheel_solo: Vec<QuestId>,
    wheel_party: Vec<QuestId>,
}

impl Offers {
    /// The offers of `quests`. A quest in `never` (a known data error) is offered nowhere. Rows that
    /// name a quest without data must be sorted out before.
    pub(super) fn new(
        quests: &BTreeMap<QuestId, Quest>,
        never: &BTreeSet<QuestId>,
        registrations: &[QuestRegistration],
        switches: &[QuestSwitch],
    ) -> Self {
        let mut offers = Self::default();
        let mut starts: BTreeSet<(NpcId, ZoneBase, QuestId)> = BTreeSet::new();
        for row in registrations.iter().filter(|row| row.is_active()) {
            match (row.kind, row.npc) {
                (RegistrationType::Start, Some(npc)) => {
                    starts.insert((npc, row.zone, row.quest));
                }
                (RegistrationType::WheelSolo, _) => offers.wheel_solo.push(row.quest),
                (RegistrationType::WheelParty, _) => offers.wheel_party.push(row.quest),
                _ => {}
            }
        }
        for switch in switches {
            let wheel = match (switch.kind, switch.npc) {
                (RegistrationType::Start, Some(npc)) => {
                    let start = (npc, switch.zone, switch.quest);
                    if switch.is_offered {
                        starts.insert(start);
                    } else {
                        starts.remove(&start);
                    }
                    continue;
                }
                (RegistrationType::WheelSolo, _) => &mut offers.wheel_solo,
                (RegistrationType::WheelParty, _) => &mut offers.wheel_party,
                // The ends follow below, when it is known what is offered.
                _ => continue,
            };
            if switch.is_offered {
                wheel.push(switch.quest);
            } else {
                wheel.retain(|quest| *quest != switch.quest);
            }
        }
        starts.retain(|(_, _, quest)| !never.contains(quest) && quests.contains_key(quest));
        for wheel in [&mut offers.wheel_solo, &mut offers.wheel_party] {
            wheel.retain(|quest| !never.contains(quest) && quests.contains_key(quest));
            wheel.sort_unstable();
            wheel.dedup();
        }

        let switched_on: BTreeSet<QuestId> = switches
            .iter()
            .filter(|switch| switch.is_offered && switch.kind == RegistrationType::Start)
            .map(|switch| switch.quest)
            .collect();
        for (npc, zone, quest) in &starts {
            offers.offered.insert(*quest);
            offers.starts.entry((*npc, *zone)).or_default().push(*quest);
            if quests.get(quest).is_some_and(|q| !q.ends_at_other_npc) {
                offers.ends.insert((*quest, *npc, *zone));
            }
        }
        offers.offered.extend(&offers.wheel_solo);
        offers.offered.extend(&offers.wheel_party);
        // The end of a delivery quest. A quest that is switched on takes its disabled end row with it:
        // the official data disables both rows together.
        for row in registrations {
            let counts =
                row.is_active() || (row.is_every_server && switched_on.contains(&row.quest));
            if let (RegistrationType::End, Some(npc), true) = (row.kind, row.npc, counts)
                && offers.offered.contains(&row.quest)
                && quests.get(&row.quest).is_some_and(|q| q.ends_at_other_npc)
            {
                offers.ends.insert((row.quest, npc, row.zone));
            }
        }
        offers.former_ends = former_ends(quests, never, registrations, switches);
        for switch in switches {
            if let (RegistrationType::End, Some(npc)) = (switch.kind, switch.npc)
                && quests
                    .get(&switch.quest)
                    .is_some_and(|q| q.ends_at_other_npc)
            {
                let end = (switch.quest, npc, switch.zone);
                if !switch.is_offered {
                    offers.ends.remove(&end);
                    offers.former_ends.remove(&end);
                } else if offers.offered.contains(&switch.quest) {
                    offers.ends.insert(end);
                }
            }
        }
        offers.former_ends.retain(|end| !offers.ends.contains(end));
        offers.spread_every_zone();
        offers
    }

    /// Puts the quests an NPC starts in every zone into its entries of single zones.
    fn spread_every_zone(&mut self) {
        let everywhere: Vec<(NpcId, Vec<QuestId>)> = self
            .starts
            .iter()
            .filter(|((_, zone), _)| *zone == ZoneBase::EVERY_ZONE)
            .map(|((npc, _), quests)| (*npc, quests.clone()))
            .collect();
        for (npc, quests) in everywhere {
            for ((_, zone), list) in self
                .starts
                .range_mut((npc, ZoneBase(i32::MIN))..=(npc, ZoneBase(i32::MAX)))
            {
                if *zone != ZoneBase::EVERY_ZONE {
                    list.extend(&quests);
                    list.sort_unstable();
                    list.dedup();
                }
            }
        }
    }

    pub(super) fn starts(&self, npc: NpcId, zone: ZoneId) -> &[QuestId] {
        self.starts
            .get(&(npc, ZoneBase::of(zone)))
            .or_else(|| self.starts.get(&(npc, ZoneBase::EVERY_ZONE)))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn ends(&self, quest: QuestId, npc: NpcId, zone: ZoneId) -> bool {
        [ZoneBase::of(zone), ZoneBase::EVERY_ZONE]
            .into_iter()
            .any(|base| {
                let end = (quest, npc, base);
                self.ends.contains(&end) || self.former_ends.contains(&end)
            })
    }

    /// The NPCs that start `quest`, with their zones.
    pub(super) fn start_places(
        &self,
        quest: QuestId,
    ) -> impl Iterator<Item = (NpcId, ZoneBase)> + '_ {
        self.starts
            .iter()
            .filter(move |(_, quests)| quests.contains(&quest))
            .map(|(place, _)| *place)
    }

    /// The NPCs that end `quest`, with their zones.
    pub(super) fn end_places(
        &self,
        quest: QuestId,
    ) -> impl Iterator<Item = (NpcId, ZoneBase)> + '_ {
        self.ends
            .range((quest, NpcId(i32::MIN), ZoneBase(i32::MIN))..)
            .take_while(move |(id, _, _)| *id == quest)
            .map(|(_, npc, zone)| (*npc, *zone))
    }

    pub(super) fn is_offered(&self, quest: QuestId) -> bool {
        self.offered.contains(&quest)
    }

    pub(super) fn offered_count(&self) -> usize {
        self.offered.len()
    }

    pub(super) fn wheel(&self, party: bool) -> &[QuestId] {
        if party {
            &self.wheel_party
        } else {
            &self.wheel_solo
        }
    }
}

/// Where the quests would end if they were all switched on (K330 (2)): the starting NPC of an ordinary quest,
/// the end row of a delivery, of every row for every server whatever its status, and of every start a switch
/// row takes away. A quest of `never` or without data ends nowhere.
fn former_ends(
    quests: &BTreeMap<QuestId, Quest>,
    never: &BTreeSet<QuestId>,
    registrations: &[QuestRegistration],
    switches: &[QuestSwitch],
) -> BTreeSet<(QuestId, NpcId, ZoneBase)> {
    let rows = registrations
        .iter()
        .filter(|row| row.is_every_server)
        .map(|row| (row.kind, row.npc, row.zone, row.quest));
    let switched_off = switches
        .iter()
        .filter(|switch| !switch.is_offered && switch.kind == RegistrationType::Start)
        .map(|switch| (switch.kind, switch.npc, switch.zone, switch.quest));
    rows.chain(switched_off)
        .filter_map(|(kind, npc, zone, quest)| {
            let delivery = quests.get(&quest)?.ends_at_other_npc;
            let ends_here = match kind {
                RegistrationType::Start => !delivery,
                RegistrationType::End => delivery,
                _ => false,
            };
            (ends_here && !never.contains(&quest)).then_some((quest, npc?, zone))
        })
        .collect()
}

/// The rows that switch something on and do nothing: they name a quest without data or one that is
/// never offered, or the end of a quest that ends where it started.
pub(super) fn useless_switches(
    quests: &BTreeMap<QuestId, Quest>,
    never: &BTreeSet<QuestId>,
    switches: &[QuestSwitch],
) -> Vec<(QuestId, QuestNotice)> {
    switches
        .iter()
        .filter(|switch| switch.is_offered)
        .filter(|switch| {
            never.contains(&switch.quest)
                || quests.get(&switch.quest).is_none_or(|quest| {
                    switch.kind == RegistrationType::End && !quest.ends_at_other_npc
                })
        })
        .map(|switch| (switch.quest, QuestNotice::SwitchWithoutEffect))
        .collect()
}
