//! The quest skills a character has unlocked, of every class and nation it ever had (Phase 5 Task 16,
//! K232). Which of them are open now is derived: the skill quest names one class, and a class belongs to
//! one nation. So a set that is closed by a change comes back with the change back, without a write.
//!
//! **Change of nation.** The rows stay and none fits the new nation: its skills must be opened again.
//! The Skill Recovery Scroll moves the whole set instead ([`Player::skills_from_other_nation`]).
//!
//! **Change of class (our own rule).** The new class has at least as many skills open as the old one had
//! ([`SkillUnlocks::given_to_class`]). What it has already counts, so going back and forth gives nothing
//! more: in one nation no class ever has more skills open than were paid for in all of them together.
//! The scroll keeps that true, because it takes the free rows of every class along with the paid ones.

use std::collections::BTreeMap;

use ro_content::quest::QuestCatalog;
use ro_content::{Content, MagicId, Nation, PlayerClass};
use ro_db::{SkillMove, SkillUnlock, SkillUnlockChange, SkillUnlockSource};
use ro_protocol::rpcs::modular_player_character_c as pawn;

use crate::player::Player;

/// The unlocked skills, with how each was unlocked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillUnlocks(BTreeMap<MagicId, SkillUnlockSource>);

impl SkillUnlocks {
    /// The set of the stored rows.
    pub fn from_stored(rows: &[SkillUnlock]) -> Self {
        Self(rows.iter().map(|r| (MagicId(r.magic), r.source)).collect())
    }

    /// How `magic` was unlocked, whether it is open now or not.
    pub fn source(&self, magic: MagicId) -> Option<SkillUnlockSource> {
        self.0.get(&magic).copied()
    }

    /// The unlocked skills of `class`, by number.
    pub fn of_class<'a>(
        &'a self,
        class: PlayerClass,
        quests: &'a QuestCatalog,
    ) -> impl Iterator<Item = MagicId> + 'a {
        self.0.keys().copied().filter(move |magic| {
            quests
                .skill_quest(*magic)
                .is_some_and(|skill| skill.class == class)
        })
    }

    /// The unlocked skills of `nation`, of every class: what the scroll of a nation change moves.
    pub fn of_nation<'a>(
        &'a self,
        nation: Nation,
        quests: &'a QuestCatalog,
    ) -> impl Iterator<Item = MagicId> + 'a {
        self.0.keys().copied().filter(move |magic| {
            quests
                .skill_quest(*magic)
                .is_some_and(|skill| skill.nation == nation)
        })
    }

    /// The skills a change from the class `from` to `to` gives free at `level`: from the lowest level up,
    /// then by number, until `to` has as many as `from`. Only skills the level is enough for; what cannot
    /// be given now is not owed later (`guessed`).
    pub fn given_to_class(
        &self,
        from: PlayerClass,
        to: PlayerClass,
        level: i32,
        quests: &QuestCatalog,
    ) -> Vec<MagicId> {
        let before = self.of_class(from, quests).count();
        let held = self.of_class(to, quests).count();
        let mut closed: Vec<_> = quests
            .skill_quests()
            .filter(|skill| {
                skill.class == to
                    && skill.minimum_level <= level
                    && !self.0.contains_key(&skill.magic)
            })
            .map(|skill| (skill.minimum_level, skill.magic))
            .collect();
        closed.sort_unstable();
        closed
            .into_iter()
            .take(before.saturating_sub(held))
            .map(|(_, magic)| magic)
            .collect()
    }

    /// Follows a committed change, as the repository carried it out.
    pub(crate) fn apply(&mut self, change: &SkillUnlockChange) {
        match change {
            SkillUnlockChange::Open(unlock) => {
                self.0.insert(MagicId(unlock.magic), unlock.source);
            }
            SkillUnlockChange::Give(skills) => {
                for magic in skills {
                    let free = SkillUnlockSource::ClassChange;
                    self.0.entry(MagicId(*magic)).or_insert(free);
                }
            }
            SkillUnlockChange::Move(moves) => {
                for step in moves {
                    if let Some(source) = self.0.remove(&MagicId(step.from)) {
                        let held = self.0.entry(MagicId(step.to)).or_insert(source);
                        *held = source.min(*held);
                    }
                }
            }
        }
    }
}

impl Player {
    /// Fills [`Player::unlocked_skills`], which the gate of every cast and the client's list read, from
    /// [`Player::skill_unlocks`]: the skills of the present class and nation, by number. After every
    /// change of one of the three (apply phase); whether the list changed.
    pub(crate) fn refresh_unlocked_skills(&mut self, content: &Content) -> bool {
        let nation = self.nation;
        let open: Vec<MagicId> = self
            .skill_unlocks
            .of_class(self.class, &content.quests)
            .filter(|magic| {
                content
                    .quests
                    .skill_quest(*magic)
                    .is_some_and(|skill| skill.nation == Nation::All || skill.nation == nation)
            })
            .collect();
        let changed = open != self.unlocked_skills;
        self.unlocked_skills = open;
        changed
    }

    /// The change a job change to `to` makes to the unlocked skills; `None` when it gives nothing.
    pub(crate) fn skills_for_class(
        &self,
        to: PlayerClass,
        content: &Content,
    ) -> Option<SkillUnlockChange> {
        let given = self
            .skill_unlocks
            .given_to_class(self.class, to, self.level, &content.quests);
        (!given.is_empty())
            .then(|| SkillUnlockChange::Give(given.into_iter().map(|magic| magic.0).collect()))
    }

    /// Every skill unlocked in the other nation with its counterpart of the present one, for the Skill Recovery
    /// Scroll. **All of them, of every class, the free ones too:** a free skill of one class stands for a paid
    /// one of another, so one left behind would be worth its price a second time. `None` when one has no
    /// counterpart (logged; no skill of this build): then nothing may move.
    pub(crate) fn skills_from_other_nation(&self, content: &Content) -> Option<Vec<SkillMove>> {
        let other = match self.nation {
            Nation::Karus => Nation::Elmorad,
            Nation::Elmorad => Nation::Karus,
            _ => return Some(Vec::new()),
        };
        self.skill_unlocks
            .of_nation(other, &content.quests)
            .map(|from| {
                let to = content.quests.skill_of_other_nation(from);
                if to.is_none() {
                    tracing::error!(
                        character_id = self.character.0,
                        magic_id = from.0,
                        "a quest skill without a counterpart in the other nation"
                    );
                }
                Some(SkillMove {
                    from: from.0,
                    to: to?.0,
                })
            })
            .collect()
    }

    /// `ClinetRecvSkillOpen(NewSkillQuest)`: every skill open now; the client replaces its list.
    pub fn opened_skills(&self) -> pawn::ClinetRecvSkillOpenParams {
        pawn::ClinetRecvSkillOpenParams {
            new_skill_quest: Some(self.unlocked_skills.iter().map(|magic| magic.0).collect()),
        }
    }
}
